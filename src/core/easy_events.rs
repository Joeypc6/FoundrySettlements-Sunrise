//! World effects and letters of the easy random events (#173).

use super::camp::Camp;
use super::claims::Claim;
use super::event_log::{self, Outcome};
use super::garments::Quality;
use super::power::PowerNode;
use super::recreation::roll;
use super::thoughts::{DAY, DEFAULT_MULT};
use super::traders;
use super::{BlockView, Line, Pos, World};
use crate::line;
use std::collections::BTreeSet;

pub(crate) const BLIGHT_SEARCH: i32 = 32;
pub(crate) const BLIGHT_MAX: usize = 48;

const NATURAL: [&str; 17] = [
    "grass_block",
    "dirt",
    "coarse_dirt",
    "rooted_dirt",
    "podzol",
    "mud",
    "stone",
    "deepslate",
    "granite",
    "diorite",
    "andesite",
    "gravel",
    "sand",
    "red_sand",
    "sandstone",
    "short_grass",
    "snow_block",
];

fn is_natural(id: &str) -> bool {
    id.strip_prefix("minecraft:")
        .is_some_and(|name| NATURAL.contains(&name))
}

fn offset(p: Pos, dx: i32, dy: i32, dz: i32) -> Pos {
    [p[0] + dx, p[1] + dy, p[2] + dz]
}

/// The first air cell above solid ground in the column of `at`, within a few blocks of its height.
fn ground(w: &dyn World, at: Pos) -> Option<Pos> {
    (-6..=6).rev().map(|dy| offset(at, 0, dy, 0)).find(|&p| {
        matches!(w.block(p), BlockView::Air)
            && matches!(w.block(offset(p, 0, -1, 0)), BlockView::Block { .. })
    })
}

/// Sets a fire beside one exposed cable, buffer or machine within `radius` of `at`.
pub(crate) fn short_circuit(w: &mut dyn World, at: Pos, radius: u32, seed: u64) -> bool {
    let r = radius.min(32) as i32;
    let mut sparks = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            for dy in -6..=6 {
                let p = offset(at, dx, dy, dz);
                let BlockView::Block { id, .. } = w.block(p) else {
                    continue;
                };
                if PowerNode::from_block(&id, None)
                    .is_none_or(|n| matches!(n, PowerNode::BurntCable))
                {
                    continue;
                }
                let free = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                    .into_iter()
                    .map(|[x, y, z]| offset(p, x, y, z))
                    .find(|&n| matches!(w.block(n), BlockView::Air));
                sparks.extend(free);
            }
        }
    }
    if sparks.is_empty() {
        return false;
    }
    let spot = sparks[(roll(seed) % sparks.len() as u64) as usize];
    w.event_set_block(spot, "minecraft:fire")
}

/// The crops a blight starting at `first` reaches: each infected crop infects those within `radius`.
pub(crate) fn blight_spread(crops: &BTreeSet<Pos>, first: Pos, radius: i32) -> Vec<Pos> {
    let mut infected = vec![first];
    let mut seen = BTreeSet::from([first]);
    let mut k = 0;
    while k < infected.len() {
        let from = infected[k];
        k += 1;
        for &p in crops {
            let near = (p[0] - from[0]).abs() <= radius
                && (p[2] - from[2]).abs() <= radius
                && (p[1] - from[1]).abs() <= 1;
            if near && infected.len() < BLIGHT_MAX && seen.insert(p) {
                infected.push(p);
            }
        }
    }
    infected
}

/// Kills the crops of one field near `at`; false when no crop is there.
pub(crate) fn crop_blight(w: &mut dyn World, at: Pos, radius: u32, seed: u64) -> bool {
    let mut crops = BTreeSet::new();
    for dx in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
        for dz in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
            for dy in -6..=6 {
                let p = offset(at, dx, dy, dz);
                if matches!(w.block(p), BlockView::Block { ref id, .. } if super::crops::def(id).is_some())
                {
                    crops.insert(p);
                }
            }
        }
    }
    if crops.is_empty() {
        return false;
    }
    let Some(&first) = crops.iter().nth((roll(seed) % crops.len() as u64) as usize) else {
        return false;
    };
    let mut killed = false;
    for p in blight_spread(&crops, first, radius as i32) {
        killed |= w.event_set_block(p, "minecraft:air");
    }
    killed
}

fn ore(seed: u64) -> &'static str {
    match roll(seed) % 100 {
        0..45 => "minecraft:iron_ore",
        45..80 => "minecraft:copper_ore",
        80..97 => "minecraft:gold_ore",
        _ => "minecraft:diamond_ore",
    }
}

impl Camp {
    /// Loaded ground just past the claim's edge, far enough that the whole crater lies outside it.
    pub(crate) fn meteor_spot(&self, w: &dyn World, radius: u32, seed: u64) -> Option<Pos> {
        let claim = Claim::of(self);
        let heart = claim.heart();
        let (cx, cz) = (heart[0].div_euclid(16), heart[2].div_euclid(16));
        let margin = radius as i32 + 1;
        let low = |c: i32| (c - claim.radius) * 16 - margin;
        let high = |c: i32| (c + claim.radius) * 16 + 15 + margin;
        (0..16u64).find_map(|k| {
            let pick = roll(seed ^ k.wrapping_mul(0x51));
            let along = ((pick >> 8) % 33) as i32 - 16;
            let (x, z) = match (pick % 4 + k) % 4 {
                0 => (low(cx), heart[2] + along),
                1 => (high(cx), heart[2] + along),
                2 => (heart[0] + along, low(cz)),
                _ => (heart[0] + along, high(cz)),
            };
            traders::ground(w, x, z, self.center[1])
        })
    }

    /// Carves a bowl of natural ground around `at` and lines it with ore; claimed ground and built blocks are spared.
    pub(crate) fn meteor_strike(
        &mut self,
        w: &mut dyn World,
        at: Pos,
        radius: u32,
        seed: u64,
    ) -> bool {
        let r = radius.min(8) as i32;
        let claim = Claim::of(self);
        let mut ores = 0;
        for dx in -r..=r {
            for dz in -r..=r {
                let out = dx * dx + dz * dz;
                if out > r * r {
                    continue;
                }
                let Some(top) = ground(w, offset(at, dx, 0, dz)) else {
                    continue;
                };
                if claim.holds(top) {
                    continue;
                }
                let depth = 1 + (r * r - out) * (r - 1) / (r * r);
                let mut floor = 1;
                while floor <= depth
                    && matches!(w.block(offset(top, 0, -floor, 0)), BlockView::Block { ref id, .. } if is_natural(id))
                {
                    w.event_set_block(offset(top, 0, -floor, 0), "minecraft:air");
                    floor += 1;
                }
                let under = offset(top, 0, -floor, 0);
                if floor > 1
                    && matches!(w.block(under), BlockView::Block { ref id, .. } if is_natural(id))
                {
                    let cell = (dx as u64) << 32 ^ (dz as u64 & 0xFFFF_FFFF);
                    ores += usize::from(w.event_set_block(under, ore(seed ^ cell)));
                }
            }
        }
        ores > 0
    }

    /// Drops `count` loot crates on the ground around `at`.
    pub(crate) fn drop_crates(
        &mut self,
        w: &mut dyn World,
        at: Pos,
        loot_table: &str,
        count: u32,
    ) -> bool {
        let mut placed = 0;
        for k in 0..count as i32 {
            let Some(spot) = ground(w, offset(at, (k % 3) * 2, 0, (k / 3) * 2)) else {
                continue;
            };
            placed += u32::from(w.event_crate(spot, loot_table));
        }
        placed > 0
    }

    /// The masterwork letter and pride of colonist `i`, when what they made is Excellent or better.
    pub(crate) fn masterwork_made(&mut self, i: usize, quality: Quality, now: u64) {
        if !self.event_settings().enabled || quality < Quality::Excellent {
            return;
        }
        let Some(def) = self.event_registry().get("masterwork").cloned() else {
            return;
        };
        let name = self.colonists[i].name.clone();
        let letter: Line = match quality {
            Quality::Legendary => line!(
                "message.foundry_settlements.made_legendary",
                "%s crafted a legendary piece!",
                name
            ),
            Quality::Masterwork => line!(
                "message.foundry_settlements.made_masterwork",
                "%s crafted a masterwork piece!",
                name
            ),
            _ => line!(
                "message.foundry_settlements.made_excellent",
                "%s crafted an excellent piece!",
                name
            ),
        };
        self.colonists[i].thoughts.add_raw(
            "crafted_masterwork",
            4,
            3 * DAY,
            1,
            DEFAULT_MULT,
            now,
            None,
        );
        event_log::record(
            &mut self.trade.events.log,
            event_log::Entry::of(&def, now, Outcome::Done),
        );
        self.rt.jail.notes.push(letter);
    }
}
