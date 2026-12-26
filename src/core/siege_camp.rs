//! EV24/EV25: a hostile faction's fortified camp shells the colony until its supplies break or its morale does.

use super::camp::Camp;
use super::damage::Cause;
use super::event_structures::Then;
use super::events::EventMarker;
use super::presence::culture_of;
use super::raiders::kind_of;
use super::raids::Role;
use super::recreation::roll;
use super::traders::DAY;
use super::{BlockView, Pos, World, filth, raid_move};
use crate::line;
use serde::{Deserialize, Serialize};

pub const TEMPLATE: &str = "foundry_settlements:faction_pieces/camps/siege_camp";
pub const SUPPLY: &str = "minecraft:barrel";
pub const MIN_DISTANCE: u32 = 40;
pub const MAX_DISTANCE: u32 = 64;
pub const MARKER_ID: &str = "event-siege_camp";
/// Ticks between mortar shells.
pub const SHELL_EVERY: u64 = 600;
pub const MORALE: u32 = 100;
const BARREL_MORALE: u32 = 20;
const CREW_MORALE: u32 = 15;
const CHIEF_MORALE: u32 = 40;
const BLAST: [Pos; 5] = [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];

/// Offsets into the template (`tools/make_siege_camp.py`): the four turret decks, then the yard.
pub const CREW: [(Role, Pos); 8] = [
    (Role::Archer, [1, 4, 1]),
    (Role::Archer, [11, 4, 1]),
    (Role::Archer, [1, 4, 11]),
    (Role::Archer, [11, 4, 11]),
    (Role::Chief, [6, 0, 6]),
    (Role::Melee, [3, 0, 6]),
    (Role::Melee, [9, 0, 6]),
    (Role::Melee, [6, 0, 10]),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiegeCamp {
    pub faction: u8,
    pub origin: Pos,
    pub size: Pos,
    /// Supply barrels not yet seen broken.
    pub supplies: Vec<Pos>,
    #[serde(default = "full_morale")]
    pub morale: u32,
    #[serde(default)]
    pub crew: Vec<Defender>,
    /// Tick of the next shell; 0 until the first step.
    #[serde(default)]
    pub next_shell: u64,
    #[serde(default)]
    pub shells: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Defender {
    pub uuid: u128,
    pub chief: bool,
}

impl Defender {
    fn morale(&self) -> u32 {
        if self.chief { CHIEF_MORALE } else { CREW_MORALE }
    }
}

fn full_morale() -> u32 {
    MORALE
}

impl SiegeCamp {
    pub fn centre(&self) -> Pos {
        [
            self.origin[0] + self.size[0] / 2,
            self.origin[1],
            self.origin[2] + self.size[2] / 2,
        ]
    }
}

/// The hostile factions that fight with a raider culture.
fn besiegers(camp: &Camp) -> Vec<u8> {
    camp.factions
        .hostile_ids()
        .into_iter()
        .filter(|&id| {
            camp.factions
                .get(id)
                .is_some_and(|f| f.kind.culture().is_some())
        })
        .collect()
}

pub(super) fn eligible(camp: &Camp) -> bool {
    camp.trade.events.siege.is_none()
        && !camp.trade.events.structures.iter().any(|p| matches!(p.then, Then::SiegeCamp(_)))
        && camp.has_room(super::scheduler::Cap::Sieges, camp.sieges())
        && !besiegers(camp).is_empty()
}

impl Camp {
    /// Sieges at the settlement now: camps standing or being placed, and raids that lay one.
    pub fn sieges(&self) -> usize {
        usize::from(self.trade.events.siege.is_some())
            + self.trade.events.structures.iter().filter(|p| matches!(p.then, Then::SiegeCamp(_))).count()
            + usize::from(self.raids.active.as_ref().is_some_and(|r| r.siege.is_some()))
    }

    pub(super) fn open_siege_camp(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if !eligible(self) {
            return false;
        }
        let pool = besiegers(self);
        let faction = pool[(roll(seed) % pool.len() as u64) as usize];
        if self.factions.get(faction).is_none() {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        self.place_event_structure(w, now, center, TEMPLATE, MIN_DISTANCE, MAX_DISTANCE, seed, Then::SiegeCamp(faction))
    }

    /// Crews and records the siege camp that stands at `spot`.
    pub(super) fn raise_siege_camp(&mut self, w: &mut dyn World, now: u64, faction: u8, spot: Pos, size: Pos) -> bool {
        let Some(culture) = self.factions.get(faction).map(|f| culture_of(f.kind)) else {
            return false;
        };
        let mut supplies = Vec::new();
        for x in spot[0]..spot[0] + size[0] {
            for y in spot[1]..spot[1] + size[1] {
                for z in spot[2]..spot[2] + size[2] {
                    if w.block_id([x, y, z]).as_deref() == Some(SUPPLY) {
                        supplies.push([x, y, z]);
                    }
                }
            }
        }
        if supplies.is_empty() {
            return false;
        }
        let mut crew = Vec::new();
        for (role, off) in CREW {
            let at = [spot[0] + off[0], spot[1] + off[1], spot[2] + off[2]];
            if let Some(uuid) = w.siege_crew(kind_of(culture, role), at) {
                if role == Role::Archer {
                    w.siege_post(uuid);
                }
                crew.push(Defender { uuid, chief: role == Role::Chief });
            }
        }
        let siege = SiegeCamp {
            faction,
            origin: spot,
            size,
            supplies,
            morale: MORALE,
            crew,
            next_shell: now.saturating_add(SHELL_EVERY),
            shells: 0,
        };
        self.mark_siege(&siege, now);
        self.trade.events.siege = Some(siege);
        true
    }

    fn mark_siege(&mut self, siege: &SiegeCamp, now: u64) {
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos: siege.centre(),
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.siege_camp".to_owned(),
            label_fallback: "Siege camp".to_owned(),
            colour: 0x8E1B1B,
            expires_at: now.saturating_add(DAY),
        });
    }

    pub(super) fn siege_camp_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(mut siege) = self.trade.events.siege.take() else {
            return;
        };
        let barrels = siege.supplies.len();
        siege.supplies.retain(|&p| {
            w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(SUPPLY)
        });
        let lost = (barrels - siege.supplies.len()) as u32 * BARREL_MORALE;
        siege.morale = siege.morale.saturating_sub(lost + crew_losses(&mut siege, w));
        if siege.supplies.is_empty() {
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.siege_camp_destroyed",
                "The siege camp's supplies are destroyed. The siege is over!"
            ));
            return;
        }
        if siege.morale == 0 {
            for d in &siege.crew {
                w.raider_remove(d.uuid);
            }
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.siege_camp_routed",
                "The besiegers have lost heart and abandoned their camp. The siege is over!"
            ));
            return;
        }
        if siege.next_shell == 0 {
            siege.next_shell = now.saturating_add(SHELL_EVERY);
        } else if now >= siege.next_shell {
            siege.next_shell = now.saturating_add(SHELL_EVERY);
            let targets = self.shell_targets(w);
            if self.mortar_shell(w, &targets, siege.shells, now) {
                if siege.shells == 0 {
                    self.rt.jail.notes.push(line!(
                        "message.foundry_settlements.siege_mortars",
                        "The siege camp's mortars are shelling the colony!"
                    ));
                }
                siege.shells = siege.shells.saturating_add(1);
            }
        }
        self.mark_siege(&siege, now);
        self.trade.events.siege = Some(siege);
    }

    /// A crew member's death costs morale at once; false when `uuid` is none of the camp's.
    pub(super) fn siege_defender_died(&mut self, uuid: u128) -> bool {
        let Some(siege) = self.trade.events.siege.as_mut() else {
            return false;
        };
        let Some(i) = siege.crew.iter().position(|d| d.uuid == uuid) else {
            return false;
        };
        let lost = siege.crew.remove(i).morale();
        siege.morale = siege.morale.saturating_sub(lost);
        true
    }

    /// The loaded building blocks a shell may land on, never on a neighbour's land.
    pub(super) fn shell_targets(&self, w: &dyn World) -> Vec<Pos> {
        let own = self.hall.unwrap_or(self.center);
        self.footprint_cells().into_iter().map(|(p, _)| p).filter(|&p| !w.foreign_claim(p, own) && !raid_move::spared(self, w, p)).collect()
    }

    /// Lands one shell on one of `targets`; the lost blocks are recorded for repair. False without a target.
    pub(super) fn mortar_shell(&mut self, w: &mut dyn World, targets: &[Pos], shell: u32, now: u64) -> bool {
        if targets.is_empty() {
            return false;
        }
        let hit = targets[(roll(now ^ u64::from(shell)) % targets.len() as u64) as usize];
        w.mortar_burst(hit);
        self.blast_buildings(w, hit, BLAST.into_iter());
        true
    }

    /// Breaks the colony's buildings at `cells` around `hit`; the lost blocks are recorded for repair.
    pub(super) fn blast_buildings(&mut self, w: &mut dyn World, hit: Pos, cells: impl Iterator<Item = Pos>) {
        let own = self.hall.unwrap_or(self.center);
        for off in cells {
            let p = [hit[0] + off[0], hit[1] + off[1], hit[2] + off[2]];
            if self.footprint(p).is_none() || w.foreign_claim(p, own) || raid_move::spared(self, w, p) {
                continue;
            }
            self.damage(w, p, Cause::Explosion);
            if w.raider_break(p, true) {
                self.add_filth(w, p, filth::Kind::Rubble, raid_move::BREAK_RUBBLE);
            }
        }
    }
}

/// Morale lost to defenders seen dead; one that is unloaded or missing is still alive.
fn crew_losses(siege: &mut SiegeCamp, w: &dyn World) -> u32 {
    let mut lost = 0;
    siege.crew.retain(|d| {
        let dead = w.raider_health(d.uuid).is_some_and(|(health, _)| health <= 0.0);
        if dead {
            lost += d.morale();
        }
        !dead
    });
    lost
}
