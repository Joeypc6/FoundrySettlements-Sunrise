//! EV26/EV27 (#459, #460): an enemy field fortress drops in, fights while powered and stays until every part is out.

use super::camp::Camp;
use super::event_structures::Then;
use super::event_registry::MobDisposition;
use super::events::EventMarker;
use super::factions::FactionKind;
use super::presence::culture_of;
use super::raiders::kind_of;
use super::raids::Role;
use super::recreation::roll;
use super::{BlockView, Pos, Vec3, World, raid_move};
use crate::line;
use serde::{Deserialize, Serialize};

pub const STYLES: [FactionKind; 5] = [
    FactionKind::Pirates,
    FactionKind::Barbarians,
    FactionKind::DesertRaiders,
    FactionKind::Norsemen,
    FactionKind::Illagers,
];
/// Turrets, power core and dormant spawner housings.
pub const PARTS: [&str; 3] = [TURRET, CORE, SPAWNER];
pub const TURRET: &str = "minecraft:dispenser";
pub const CORE: &str = "minecraft:lodestone";
pub const SPAWNER: &str = "minecraft:crying_obsidian";
/// How close a player or colonist wakes the fortress and can be shot.
pub const RANGE: f64 = 24.0;
pub const SHOT_TICKS: u64 = 40;
const ARROW_SPEED: f64 = 1.6;
/// Most targets a turret checks for a clear line, nearest first.
const SIGHT_CHECKS: usize = 8;
pub const WAVE_TICKS: u64 = 1200;
/// Guards each spawner housing can ever send out.
pub const WAVES: u32 = 3;
pub const MIN_DISTANCE: u32 = 20;
pub const MAX_DISTANCE: u32 = 56;
pub const MARKER_ID: &str = "event-field_fortress";

pub fn template(style: FactionKind) -> String {
    format!("foundry_settlements:fortress/{}", style.key())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fortress {
    pub faction: FactionKind,
    /// Parts not yet seen broken.
    pub parts: Vec<Pos>,
    #[serde(default)]
    pub next_shot: u64,
    #[serde(default)]
    pub waves: Vec<(Pos, u32)>,
    #[serde(default)]
    pub next_wave: u64,
    /// The core is gone and the colony has been told.
    #[serde(default)]
    pub dark: bool,
}

impl Fortress {
    fn new(faction: FactionKind, parts: Vec<Pos>) -> Self {
        Self {
            faction,
            parts,
            next_shot: 0,
            waves: Vec::new(),
            next_wave: 0,
            dark: false,
        }
    }

    /// Runs the powered parts: `live` holds the loaded ones, `targets` who is in reach.
    fn operate(
        &mut self,
        live: &[(Pos, String)],
        targets: &[Vec3],
        now: u64,
        mut act: impl FnMut(Action) -> bool,
    ) {
        if targets.is_empty() || !live.iter().any(|(_, id)| id == CORE) {
            return;
        }
        if now >= self.next_shot {
            let (mut tried, mut fired) = (false, false);
            for &(p, ref id) in live {
                if id != TURRET {
                    continue;
                }
                let from = muzzle(p);
                let seen = in_range(from, targets).into_iter().take(SIGHT_CHECKS).find(|&to| act(Action::Sees { from, to }));
                if let Some(to) = seen {
                    tried = true;
                    fired |= act(Action::Shoot { from, velocity: aim(from, to) });
                }
            }
            // A blind turret also waits out the reload, which bounds the sight checks.
            if fired || !tried {
                self.next_shot = now + SHOT_TICKS;
            }
        }
        if now < self.next_wave {
            return;
        }
        for &(p, ref id) in live {
            if id != SPAWNER {
                continue;
            }
            let sent = self.waves.iter().find(|w| w.0 == p).map_or(0, |w| w.1);
            if sent < WAVES && act(Action::Guard([p[0], p[1] + 1, p[2]])) {
                self.waves.retain(|w| w.0 != p);
                self.waves.push((p, sent + 1));
                self.next_wave = now + WAVE_TICKS;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Sees { from: Vec3, to: Vec3 },
    Shoot { from: Vec3, velocity: Vec3 },
    Guard(Pos),
}

fn muzzle(p: Pos) -> Vec3 {
    [p[0] as f64 + 0.5, p[1] as f64 + 1.2, p[2] as f64 + 0.5]
}

fn distance_sq(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// The targets in range of `from`, nearest first.
fn in_range(from: Vec3, targets: &[Vec3]) -> Vec<Vec3> {
    let mut near: Vec<Vec3> = targets.iter().copied().filter(|&t| distance_sq(from, t) <= RANGE * RANGE).collect();
    near.sort_by(|&a, &b| distance_sq(from, a).total_cmp(&distance_sq(from, b)));
    near
}

/// Arrow velocity toward `to`, lifted for the arrow's drop.
fn aim(from: Vec3, to: Vec3) -> Vec3 {
    let distance = distance_sq(from, to).sqrt().max(1.0);
    let ticks = distance / ARROW_SPEED;
    let mut velocity = [0, 1, 2].map(|i| (to[i] - from[i]) / distance * ARROW_SPEED);
    velocity[1] += 0.025 * ticks;
    velocity
}

impl Camp {
    pub(super) fn open_field_fortress(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.fortress.is_some()
            || self.trade.events.structures.iter().any(|p| matches!(p.then, Then::Fortress(_)))
        {
            return false;
        }
        let faction = STYLES[(roll(seed ^ 0xF047) % STYLES.len() as u64) as usize];
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        self.place_event_structure(w, now, center, &template(faction), MIN_DISTANCE, MAX_DISTANCE, seed, Then::Fortress(faction))
    }

    /// Records the parts of the fortress that stands at `spot` and marks it.
    pub(super) fn raise_field_fortress(&mut self, w: &mut dyn World, faction: FactionKind, spot: Pos, size: Pos) -> bool {
        let mut parts = Vec::new();
        for x in spot[0]..spot[0] + size[0] {
            for y in spot[1]..spot[1] + size[1] {
                for z in spot[2]..spot[2] + size[2] {
                    if w.block_id([x, y, z])
                        .is_some_and(|id| PARTS.contains(&id.as_str()))
                    {
                        parts.push([x, y, z]);
                    }
                }
            }
        }
        if parts.is_empty() {
            return false;
        }
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos: [spot[0] + size[0] / 2, spot[1], spot[2] + size[2] / 2],
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.field_fortress".to_owned(),
            label_fallback: "Field fortress".to_owned(),
            colour: 0x7D3C98,
            expires_at: u64::MAX,
        });
        self.trade.events.fortress = Some(Fortress::new(faction, parts));
        true
    }

    pub(super) fn field_fortress_step(&mut self, w: &mut dyn World) {
        let Some(fortress) = self.trade.events.fortress.as_mut() else {
            return;
        };
        fortress.parts.retain(|&p| {
            w.block(p) == BlockView::Unloaded
                || w.block_id(p).is_some_and(|id| PARTS.contains(&id.as_str()))
        });
        if !fortress.dark && !fortress.parts.is_empty() && !has_block(w, &fortress.parts, CORE) {
            fortress.dark = true;
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.field_fortress_unpowered",
                "The field fortress has lost power."
            ));
        }
        if !fortress.parts.is_empty() {
            self.run_fortress(w);
            return;
        }
        self.trade.events.fortress = None;
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.field_fortress_destroyed",
            "The field fortress has been taken apart."
        ));
    }

    fn run_fortress(&mut self, w: &mut dyn World) {
        if w.peaceful() {
            return;
        }
        let Some(fortress) = self.trade.events.fortress.as_ref() else {
            return;
        };
        let live: Vec<(Pos, String)> = fortress
            .parts
            .iter()
            .filter_map(|&p| Some((p, w.block_id(p)?)))
            .collect();
        let Some(&(anchor, _)) = live.first() else {
            return;
        };
        let centre = muzzle(anchor);
        let mut targets = w.turret_targets(anchor, RANGE);
        targets.extend(
            self.colonists
                .iter()
                .filter_map(|c| w.colonist_pos(c.id))
                .map(|p| [p[0], p[1] + 1.0, p[2]])
                .filter(|&p| distance_sq(centre, p) <= RANGE * RANGE),
        );
        let now = self.trade.events.last_tick;
        let Some(fortress) = self.trade.events.fortress.as_mut() else {
            return;
        };
        let faction = fortress.faction;
        let smoke = &self.smoke;
        fortress.operate(&live, &targets, now, |action| match action {
            Action::Sees { from, to } => !super::utility_gear::smoked(smoke, from, to) && raid_move::clear_ray(&*w, from, to),
            Action::Shoot { from, velocity } => w.turret_shoot(from, velocity),
            Action::Guard(at) if faction.culture().is_some() => {
                w.siege_crew(kind_of(culture_of(faction), Role::Melee), at).is_some()
            }
            Action::Guard(at) => {
                w.spawn_event_mobs("minecraft:vindicator", at, 1, MobDisposition::Hostile) > 0
            }
        });
    }
}

fn has_block(w: &dyn World, parts: &[Pos], id: &str) -> bool {
    parts
        .iter()
        .any(|&p| w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEAR: Vec3 = [4.0, 65.0, 6.0];

    fn fortress() -> (Fortress, Vec<(Pos, String)>) {
        let live: Vec<(Pos, String)> = PARTS
            .iter()
            .enumerate()
            .map(|(i, id)| ([i as i32, 64, 0], (*id).to_owned()))
            .collect();
        let parts = live.iter().map(|l| l.0).collect();
        (Fortress::new(FactionKind::Pirates, parts), live)
    }

    fn run(f: &mut Fortress, live: &[(Pos, String)], now: u64) -> (usize, usize) {
        let (mut shots, mut guards) = (0, 0);
        f.operate(live, &[NEAR], now, |action| {
            match action {
                Action::Sees { .. } => {}
                Action::Shoot { .. } => shots += 1,
                Action::Guard(_) => guards += 1,
            }
            true
        });
        (shots, guards)
    }

    #[test]
    fn turrets_reload_and_spawners_send_limited_waves() {
        let (mut f, live) = fortress();
        assert_eq!(run(&mut f, &live, 0), (1, 1));
        assert_eq!(run(&mut f, &live, SHOT_TICKS - 1), (0, 0));
        assert_eq!(run(&mut f, &live, SHOT_TICKS), (1, 0));
        for n in 1..u64::from(WAVES) {
            assert_eq!(run(&mut f, &live, n * WAVE_TICKS).1, 1);
        }
        assert_eq!(run(&mut f, &live, u64::from(WAVES) * WAVE_TICKS).1, 0);
    }

    #[test]
    fn a_broken_core_cuts_the_power_and_a_broken_part_stops_working() {
        let (mut f, mut live) = fortress();
        live.retain(|l| l.1 != CORE);
        assert_eq!(run(&mut f, &live, 0), (0, 0));
        let (mut f, mut live) = fortress();
        live.retain(|l| l.1 != SPAWNER);
        assert_eq!(run(&mut f, &live, 0), (1, 0));
    }

    #[test]
    fn targets_are_taken_nearest_first_and_the_arrow_is_lifted() {
        let from = [0.0, 64.0, 0.0];
        let near = in_range(from, &[[0.0, 64.0, 20.0], [10.0, 64.0, 0.0], [RANGE + 1.0, 64.0, 0.0]]);
        assert_eq!(near, [[10.0, 64.0, 0.0], [0.0, 64.0, 20.0]]);
        let v = aim(from, near[0]);
        assert!(v[0] > 0.0 && v[1] > 0.0 && v[2] == 0.0);
    }

    #[test]
    fn a_turret_shoots_the_nearest_target_it_can_see_and_waits_when_it_sees_none() {
        let (mut f, live) = fortress();
        let hidden = [1.0, 65.0, 3.0];
        let open = [1.0, 65.0, 9.0];
        let mut at = Vec::new();
        let mut checks = 0;
        f.operate(&live, &[open, hidden], 0, |action| {
            if let Action::Sees { to, .. } = action {
                return to == open;
            }
            if let Action::Shoot { velocity, .. } = action {
                at.push(velocity);
            }
            true
        });
        assert_eq!(at, [aim(muzzle(live[0].0), open)]);
        f.next_shot = 0;
        f.operate(&live, &[open], 100, |action| {
            checks += usize::from(matches!(action, Action::Sees { .. }));
            !matches!(action, Action::Sees { .. } | Action::Shoot { .. })
        });
        assert_eq!((checks, f.next_shot), (1, 100 + SHOT_TICKS));
    }

    #[test]
    fn saves_from_before_working_parts_load() {
        let (f, _) = fortress();
        let mut saved = serde_json::to_value(&f).unwrap();
        let fields = saved.as_object_mut().unwrap();
        fields.retain(|k, _| k == "faction" || k == "parts");
        let old: Fortress = serde_json::from_value(saved).unwrap();
        assert!(old.waves.is_empty() && old.next_shot == 0 && old.next_wave == 0 && !old.dark);
    }
}
