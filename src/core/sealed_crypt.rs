//! EV29 (#462): a buried vault found once per world; opening it wakes guards over old loot and maybe a frozen survivor.

use super::camp::Camp;
use super::event_registry::MobDisposition;
use super::event_structures as es;
use super::events::{DOWNED_FOR, EventMarker, Guest, Rescue, Role};
use super::recreation::roll;
use super::traders::{DAY, centre, ground, pick_name};
use super::{BlockView, Pos, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const WALL: &str = "minecraft:stone_bricks";
pub const SEAL: &str = "minecraft:chiseled_stone_bricks";
pub const SIZE: Pos = [5, 4, 5];
/// Natural blocks left between the vault's roof and the ground.
pub const COVER: i32 = 2;
pub const MIN_DISTANCE: u32 = 12;
pub const MAX_DISTANCE: u32 = 32;
pub const GUARD: &str = "minecraft:skeleton";
pub const GUARDS: u32 = 3;
pub const LOOT_TABLE: &str = "minecraft:chests/stronghold_corridor";
pub const MARKER_ID: &str = "event-sealed_crypt";
const MARKER_FOR: u64 = 30 * DAY;

const NATURAL: [&str; 10] = [
    "minecraft:stone",
    "minecraft:deepslate",
    "minecraft:granite",
    "minecraft:diorite",
    "minecraft:andesite",
    "minecraft:tuff",
    "minecraft:dirt",
    "minecraft:grass_block",
    "minecraft:sandstone",
    "minecraft:gravel",
];

/// The vault of the camp that found it; the world's once-only record is `world.json`'s `crypt_found`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedCrypt {
    /// Lowest corner of the vault.
    pub at: Pos,
    pub opened: bool,
    /// A frozen survivor still waits inside.
    pub survivor: bool,
}

/// Whether the world's one crypt is spoken for. Older saves only know it from the camp that has it.
pub fn found(world: bool, camps: &[Camp]) -> bool {
    world || camps.iter().any(|c| c.trade.events.crypt.is_some())
}

/// Every cell of the vault's shell with the block it is built from.
pub fn shell(at: Pos) -> impl Iterator<Item = (Pos, &'static str)> {
    cells(at).filter_map(move |p| {
        let edge = (0..3).any(|i| p[i] == at[i] || p[i] == at[i] + SIZE[i] - 1);
        let seal = p
            == [
                at[0] + SIZE[0] / 2,
                at[1] + SIZE[1] - 1,
                at[2] + SIZE[2] / 2,
            ];
        edge.then_some((p, if seal { SEAL } else { WALL }))
    })
}

fn cells(at: Pos) -> impl Iterator<Item = Pos> {
    (0..SIZE[0]).flat_map(move |x| {
        (0..SIZE[1]).flat_map(move |y| (0..SIZE[2]).map(move |z| [at[0] + x, at[1] + y, at[2] + z]))
    })
}

fn natural(w: &dyn World, p: Pos) -> bool {
    matches!(w.block(p), BlockView::Block { id, .. } if NATURAL.contains(&id.as_str()))
}

impl Camp {
    pub(super) fn bury_sealed_crypt(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.crypt.is_some() || self.rt.crypt_elsewhere {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let protected = es::protected_boxes(self);
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, n);
            let Some(top) = ground(w, col[0], col[2], center[1]) else {
                continue;
            };
            let corner = [top[0], top[1] - COVER - SIZE[1], top[2]];
            let radius = MAX_DISTANCE as i32 + SIZE[0];
            if !es::in_claim(self, corner, SIZE)
                || !es::safe_volume(corner, SIZE, center, radius, &protected, |p| natural(w, p))
            {
                continue;
            }
            for p in cells(corner) {
                w.event_set_block(p, "minecraft:air");
            }
            for (p, id) in shell(corner) {
                w.event_set_block(p, id);
            }
            w.event_crate([corner[0] + 1, corner[1] + 1, corner[2] + 1], LOOT_TABLE);
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            self.trade.events.markers.push(EventMarker {
                id: MARKER_ID.to_owned(),
                pos: [top[0] + SIZE[0] / 2, top[1], top[2] + SIZE[2] / 2],
                dimension: "minecraft:overworld".to_owned(),
                label_key: "marker.foundry_settlements.sealed_crypt".to_owned(),
                label_fallback: "Sealed crypt".to_owned(),
                colour: 0x7F8C8D,
                expires_at: now.saturating_add(MARKER_FOR),
            });
            self.trade.events.crypt = Some(SealedCrypt {
                at: corner,
                opened: false,
                survivor: roll(seed ^ 0xC2) % 2 == 0,
            });
            return true;
        }
        false
    }

    pub(super) fn sealed_crypt_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(crypt) = self.trade.events.crypt.clone() else {
            return;
        };
        let at = crypt.at;
        if !crypt.opened {
            let breached = shell(at).any(|(p, id)| {
                w.block(p) != BlockView::Unloaded && w.block_id(p).as_deref() != Some(id)
            });
            if !breached {
                return;
            }
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            w.spawn_event_mobs(
                GUARD,
                [at[0] + 1, at[1] + 1, at[2] + 2],
                GUARDS,
                MobDisposition::Hostile,
            );
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.sealed_crypt_opened",
                "The crypt's seal is broken. Its sleeping guards wake!"
            ));
            if let Some(c) = self.trade.events.crypt.as_mut() {
                c.opened = true;
            }
        }
        if !crypt.survivor {
            return;
        }
        let seed = self.seed() ^ now;
        let name = pick_name(self, roll(seed ^ 0xC3));
        let inside = [at[0] + 2, at[1] + 1, at[2] + 3];
        // A refused spawn keeps `survivor` set, so the next step tries again.
        let Ok(uuid) = w.guest_spawn(&format!("{name} (frozen survivor)"), centre(inside)) else {
            return;
        };
        let skill = Work::ALL[(roll(seed ^ 0xC4) % Work::ALL.len() as u64) as usize];
        let level = 3 + (roll(seed ^ 0xC5) % 6) as u32;
        let edge = self.edge_spot(w, 0xC6).unwrap_or(self.center);
        let faction = self.factions.pick_friendly(roll(seed ^ 0xFAC), 1);
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.sealed_crypt_survivor",
            "%s was frozen in the crypt and lies helpless. Carry them to a hospital bed.",
            name.clone()
        ));
        self.trade.guests.push(Guest {
            uuid,
            name,
            role: Role::Survivor {
                skill,
                level,
                rescue: Rescue::Down,
                capture: false,
            },
            arrived: now,
            leaves: now + DOWNED_FOR,
            edge,
            faction,
            ..Guest::default()
        });
        if let Some(c) = self.trade.events.crypt.as_mut() {
            c.survivor = false;
        }
    }
}

#[cfg(test)]
#[path = "tests/sealed_crypt_tests.rs"]
mod sealed_crypt_tests;
