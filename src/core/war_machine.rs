//! EV22/EV23 (#455, #456): a war machine wreck lands nearby, saps mood while it stands, wakes with guards and drops rare parts.

use super::camp::{Camp, standable};
use super::event_structures as es;
use super::event_registry::MobDisposition;
use super::events::EventMarker;
use super::traders::DAY;
use super::{BlockView, Pos, World, thoughts};
use crate::line;
use serde::{Deserialize, Serialize};

pub const MIN_DISTANCE: u32 = 16;
pub const MAX_DISTANCE: u32 = 48;
pub const MARKER_ID: &str = "event-war_machine";
pub const SIZE: Pos = [3, 2, 3];
pub const GUARD: &str = "minecraft:vindicator";
pub const GUARDS: u32 = 3;
pub const AURA_RADIUS: i32 = 100;
/// Ticks between tries while some guards still have nowhere to stand.
pub const GUARD_RETRY: u64 = 200;
const GUARD_SEARCH: i32 = 4;
/// Offsets from the wreck's low corner and the block placed there.
pub const PARTS: [(Pos, &str); 8] = [
    ([1, 0, 1], "minecraft:blast_furnace"),
    ([0, 0, 1], "minecraft:weathered_cut_copper"),
    ([2, 0, 1], "minecraft:weathered_cut_copper"),
    ([1, 0, 0], "minecraft:exposed_cut_copper"),
    ([1, 0, 2], "minecraft:exposed_cut_copper"),
    ([1, 1, 1], "minecraft:waxed_oxidized_cut_copper"),
    ([0, 1, 1], "minecraft:iron_bars"),
    ([2, 1, 1], "minecraft:iron_bars"),
];
pub const RARE_PARTS: [(&str, u32); 2] = [
    ("foundry_settlements:plasteel", 4),
    ("foundry_settlements:steel", 12),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Dormant,
    Awake,
}

/// A destroyed wreck is dropped from the save, so it has no phase.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarMachine {
    pub at: Pos,
    pub phase: Phase,
    /// Indices into `PARTS` not yet seen broken.
    pub intact: Vec<usize>,
    /// Guards the woken wreck still has to send.
    #[serde(default)]
    pub guards_left: u32,
    #[serde(default)]
    pub guards_retry_at: u64,
}

impl WarMachine {
    pub fn part_pos(&self, part: usize) -> Pos {
        let (o, _) = PARTS[part];
        [self.at[0] + o[0], self.at[1] + o[1], self.at[2] + o[2]]
    }

    pub fn centre(&self) -> Pos {
        self.part_pos(0)
    }
}

impl Camp {
    pub(super) fn land_war_machine(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.war_machine.is_some() {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let protected = es::protected_boxes(self);
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, n);
            let Some(spot) = super::traders::ground(w, col[0], col[2], center[1]) else {
                continue;
            };
            if !es::in_claim(self, spot, SIZE)
                || !es::safe_volume(
                    spot,
                    SIZE,
                    center,
                    MAX_DISTANCE as i32 + SIZE[0],
                    &protected,
                    |_| true,
                )
                || !w.event_volume_empty(spot, SIZE)
            {
                continue;
            }
            let machine = WarMachine {
                at: spot,
                phase: Phase::Dormant,
                intact: (0..PARTS.len()).collect(),
                guards_left: 0,
                guards_retry_at: 0,
            };
            for (i, (_, id)) in PARTS.iter().enumerate() {
                if !w.event_set_block(machine.part_pos(i), id) {
                    for j in 0..i {
                        w.event_set_block(machine.part_pos(j), "minecraft:air");
                    }
                    return false;
                }
            }
            self.trade.events.war_machine = Some(machine);
            self.mark_war_machine(now);
            return true;
        }
        false
    }

    fn mark_war_machine(&mut self, now: u64) {
        let Some(pos) = self
            .trade
            .events
            .war_machine
            .as_ref()
            .map(WarMachine::centre)
        else {
            return;
        };
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos,
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.war_machine".to_owned(),
            label_fallback: "War machine wreck".to_owned(),
            colour: 0x7F8C8D,
            expires_at: now.saturating_add(DAY),
        });
    }

    pub(super) fn war_machine_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(machine) = self.trade.events.war_machine.as_mut() else {
            return;
        };
        let at = machine.at;
        machine.intact.retain(|&i| {
            let Some(&(o, id)) = PARTS.get(i) else {
                return false;
            };
            let p = [at[0] + o[0], at[1] + o[1], at[2] + o[2]];
            w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(id)
        });
        let destroyed = machine.intact.is_empty();
        if machine.phase == Phase::Dormant && machine.intact.len() < PARTS.len() {
            machine.phase = Phase::Awake;
            machine.guards_left = GUARDS;
            if !destroyed {
                self.rt.jail.notes.push(line!(
                    "message.foundry_settlements.war_machine_woke",
                    "The war machine wreck has woken! Break it apart for its rare parts."
                ));
            }
        }
        let centre = machine.centre();
        self.send_war_machine_guards(w, now);
        if !destroyed {
            self.mark_war_machine(now);
            self.war_machine_aura(w, centre, now);
            return;
        }
        self.trade.events.war_machine = None;
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        for (item, count) in RARE_PARTS {
            w.spawn_event_items(centre, None, Some(item), count, false);
        }
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.war_machine_destroyed",
            "The war machine is destroyed! Rare parts lie in its wreckage."
        ));
    }

    fn send_war_machine_guards(&mut self, w: &mut dyn World, now: u64) {
        let Some(machine) = self.trade.events.war_machine.as_mut() else {
            return;
        };
        if machine.guards_left == 0 || now < machine.guards_retry_at {
            return;
        }
        for spot in guard_spots(&*w, machine.at, machine.guards_left as usize) {
            let came = w.spawn_event_mobs(GUARD, spot, 1, MobDisposition::Hostile);
            machine.guards_left = machine.guards_left.saturating_sub(came);
        }
        machine.guards_retry_at = now.saturating_add(GUARD_RETRY);
    }

    fn war_machine_aura(&mut self, w: &dyn World, centre: Pos, now: u64) {
        let range = f64::from(AURA_RADIUS);
        for c in self.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
            let near = w.colonist_pos(c.id).is_some_and(|p| {
                let (dx, dz) = (p[0] - f64::from(centre[0]), p[2] - f64::from(centre[2]));
                dx * dx + dz * dz <= range * range
            });
            if near {
                c.thoughts.add(&thoughts::WAR_MACHINE_DREAD, now, &c.traits);
            }
        }
    }
}

/// Up to `want` places to stand in the rings around the wreck, one to a column.
fn guard_spots(w: &dyn World, at: Pos, want: usize) -> Vec<Pos> {
    let mut spots = Vec::new();
    for ring in 1..=GUARD_SEARCH {
        let (x_end, z_end) = (SIZE[0] - 1 + ring, SIZE[2] - 1 + ring);
        for dx in -ring..=x_end {
            for dz in -ring..=z_end {
                if spots.len() == want {
                    return spots;
                }
                if dx != -ring && dx != x_end && dz != -ring && dz != z_end {
                    continue;
                }
                spots.extend(
                    [0, -1, 1, -2, 2]
                        .into_iter()
                        .map(|dy| [at[0] + dx, at[1] + dy, at[2] + dz])
                        .find(|&p| standable(w, p)),
                );
            }
        }
    }
    spots
}
