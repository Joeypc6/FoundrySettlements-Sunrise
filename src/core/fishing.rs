//! F57-fisher: MineColonies' fisherman rules (`EntityAIWorkFisherman`): a fishing rod is required, ponds are
//! found within 50 blocks, a cast is rolled every 5 ticks at `3 * (10 + skill / 5)` percent (rising with skill), the catch comes from the
//! vanilla fishing table with luck, and he walks home with 10 fish.

use super::camp::Camp;
use super::mobs::water::{self, WaterCounts};
use super::{BlockView, Counts, Pos, Reason, ToolKind, Work, World, manhattan};

/// A water block must lie within this many blocks of the stand spot (`MIN_DISTANCE_TO_WATER`).
pub const MIN_DISTANCE_TO_WATER: i32 = 3;
/// How far from the hut ponds are looked for (`SEARCH_RANGE`).
pub const SEARCH_RANGE: i32 = 50;
/// Ponds kept in mind at most (`MAX_PONDS`).
pub const MAX_PONDS: usize = 20;
/// Chance per plan to look for a new pond (`CHANCE_NEW_POND = 0.05`), in percent.
pub const CHANCE_NEW_POND_PERCENT: u64 = 5;
/// The nearest pond past this many blocks makes him complain (`SUBOPTIMAL_POND_COMPLAINT_DISTANCE`).
pub const POND_COMPLAINT_DISTANCE: i32 = 12;
/// Standing spots tried per pond (`MAX_ROTATIONS`).
pub const MAX_ROTATIONS: u32 = 6;
/// Ticks between the bite rolls once the line is out (`FISHING_TIMEOUT`).
pub const FISHING_TIMEOUT: u32 = 5;
/// Fish he carries before he walks to the hut (`MAX_FISHES_IN_INV`).
pub const MAX_FISHES_IN_INV: u32 = 10;
/// Profession XP per catch (MineColonies gives an XP orb; flagged: the file's value was not read).
pub const XP_PER_CATCH: u32 = 1;
/// Catches a wooden rod lasts (vanilla durability 64; one wear per catch).
pub const ROD_DURABILITY: u32 = 64;
/// Ticks between pond searches while none is known.
pub const POND_SCAN_EVERY: u64 = 600;
/// Pond spacing: two known ponds are at least this far apart (a big lake gives several).
pub const POND_SPACING: i32 = 4;
/// Most bite rolls before the cast is given up on.
const MAX_CHECKS: u32 = 120;

/// One fishing plan: the pond, where he stands, what he carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoreFish {
    pub pond: Pos,
    pub stand: Pos,
    pub carrying: u8,
}

/// Bites out of this many rolls: the chance is `bite_slots(skill) / BITE_DIE`.
pub const BITE_DIE: u32 = 100;

/// Winning rolls out of [`BITE_DIE`]: `3 * (10 + skill / 5)`, capped at the die. Flagged: the spec's literal
/// `3 / (10 + skill / 5)` falls as the skill rises, against MineColonies' intent that skill shortens the wait; the
/// chance rises with skill here (30% at skill 0, as in the spec; 60% at 50).
pub fn bite_slots(skill: u32) -> u32 {
    (3 * (10 + skill / 5)).min(BITE_DIE)
}

/// The chance of a bite per roll.
pub fn catch_p(skill: u32) -> f32 {
    bite_slots(skill) as f32 / BITE_DIE as f32
}

/// The chance of a bite per roll with nearby water life applied.
pub fn catch_p_with(skill: u32, counts: WaterCounts, enabled: bool) -> f32 {
    (catch_p(skill) * water::bite_multiplier(counts, enabled)).clamp(0.0, 1.0)
}

/// Whether the roll `r` bites for `skill` (the pure form of the check).
pub fn bites(skill: u32, r: u64) -> bool {
    r % u64::from(BITE_DIE) < u64::from(bite_slots(skill))
}

/// Whether the roll `r` bites for `skill` with nearby water life applied.
pub fn bites_with(skill: u32, counts: WaterCounts, enabled: bool, r: u64) -> bool {
    if !enabled {
        return bites(skill, r);
    }
    let slots = (catch_p_with(skill, counts, enabled) * 10_000.0).round() as u64;
    r % 10_000 < slots
}

/// Whether the roll `r` turns the catch into an ink sac or glow ink sac.
pub fn is_ink_catch(counts: WaterCounts, enabled: bool, r: u64) -> bool {
    let p = water::ink_chance(counts, enabled);
    p > 0.0 && (r % 10_000) < (p * 10_000.0).round() as u64
}

/// A cheap well-mixed value from a seed (splitmix64).
pub fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Bite rolls (one per [`FISHING_TIMEOUT`] ticks) until one hits, from `seed`.
pub fn checks_until_bite(skill: u32, seed: u64) -> u32 {
    (1..=MAX_CHECKS).find(|n| bites(skill, mix(seed.wrapping_add(u64::from(*n))))).unwrap_or(MAX_CHECKS)
}

/// Bite rolls until one hits, with nearby water life applied.
pub fn checks_until_bite_with(skill: u32, counts: WaterCounts, enabled: bool, seed: u64) -> u32 {
    (1..=MAX_CHECKS).find(|n| bites_with(skill, counts, enabled, mix(seed.wrapping_add(u64::from(*n))))).unwrap_or(MAX_CHECKS)
}

/// The cast's dwell: the base cast time, then a roll every 5 ticks until it hits; skill makes it shorter.
pub fn cast_ticks(base: u32, skill: u32, seed: u64) -> u32 {
    base + FISHING_TIMEOUT * checks_until_bite(skill, seed)
}

/// The cast's dwell with nearby water life applied.
pub fn cast_ticks_with(base: u32, skill: u32, counts: WaterCounts, enabled: bool, seed: u64) -> u32 {
    base + FISHING_TIMEOUT * checks_until_bite_with(skill, counts, enabled, seed)
}

/// Whether a pond `dist` blocks from the hut is far enough to complain about.
pub fn is_far(dist: i32) -> bool {
    dist > POND_COMPLAINT_DISTANCE
}

/// The table a catch rolls (`data/foundry_settlements/loot_table/gameplay/fishing.json`): vanilla's fish,
/// junk and treasure tables at vanilla's weights and qualities, without `gameplay/fishing`'s open-water test,
/// which asks for a fishing hook a colonist never throws.
pub const LOOT_TABLE: &str = "foundry_settlements:gameplay/fishing";

/// What a fisher carries that counts toward [`MAX_FISHES_IN_INV`]: everything but his rod.
pub fn carried(cargo: &Counts) -> u32 {
    cargo.iter().filter(|(k, _)| !ToolKind::Rod.matches(k)).map(|(_, n)| *n).sum()
}

/// A water block with air above it: a surface a line can be cast onto.
pub fn is_surface(w: &dyn World, p: Pos) -> bool {
    w.block_id(p).as_deref() == Some("minecraft:water") && w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air
}

fn standable(w: &dyn World, p: Pos) -> bool {
    w.block(p) == BlockView::Air
        && w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air
        && matches!(w.block([p[0], p[1] - 1, p[2]]), BlockView::Block { .. })
        && !super::hazard(w.block([p[0], p[1] - 1, p[2]]).id().unwrap_or(""))
        && w.block_id([p[0], p[1] - 1, p[2]]).as_deref() != Some("minecraft:water")
}

/// The nearest standable block within [`MIN_DISTANCE_TO_WATER`] of `water`, closest to `prefer` among
/// those (at most [`MAX_ROTATIONS`] candidates are weighed past the nearest ring).
pub fn stand_near(w: &dyn World, water: Pos, prefer: Pos) -> Option<Pos> {
    let mut best: Option<(i32, i32, Pos)> = None;
    for dy in [0, 1, -1] {
        for dx in -MIN_DISTANCE_TO_WATER..=MIN_DISTANCE_TO_WATER {
            for dz in -MIN_DISTANCE_TO_WATER..=MIN_DISTANCE_TO_WATER {
                let p = [water[0] + dx, water[1] + dy, water[2] + dz];
                let ring = dx.abs().max(dz.abs());
                if ring == 0 || !standable(w, p) {
                    continue;
                }
                let key = (ring, manhattan(p, prefer) as i32);
                if best.is_none_or(|(r, d, _)| key < (r, d)) {
                    best = Some((key.0, key.1, p));
                }
            }
        }
    }
    best.map(|(_, _, p)| p)
}

/// New ponds around `home` that are not near a known one, nearest first (water surfaces with a
/// standing spot within reach), at most `want`.
pub fn find_ponds(w: &dyn World, home: Pos, range: i32, known: &[Pos], want: usize) -> Vec<Pos> {
    let mut found: Vec<Pos> = Vec::new();
    'scan: for r in 0..=range {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                for dy in [0, -1, 1, -2, 2] {
                    let water = [home[0] + dx, home[1] + dy, home[2] + dz];
                    if !is_surface(w, water) {
                        continue;
                    }
                    if known.iter().chain(found.iter()).any(|k| manhattan(*k, water) < POND_SPACING as u32) {
                        continue;
                    }
                    if stand_near(w, water, home).is_none() {
                        continue;
                    }
                    found.push(water);
                    if found.len() >= want {
                        break 'scan;
                    }
                }
            }
        }
    }
    found
}

impl Camp {
    /// The cast lands: roll the table with luck = the primary skill (+1 with a dolphin), or an ink sac with squids, and wear the rod's stack one.
    pub(crate) fn do_fish(&mut self, i: usize, w: &mut dyn World, water: Pos) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        let rod = self.ready_tool(id, w, ToolKind::Rod)?;
        let counts = w.water_life_near(water);
        let enabled = self.rt.rules.fisher_water_life;
        let ink_roll = mix(w.time() ^ (u64::from(id.0) << 24) ^ ((water[0] as u64) << 40) ^ (water[2] as u64));
        if is_ink_catch(counts, enabled, ink_roll) {
            let _ = w.fish_ink(id, water)?;
        } else {
            let luck = self.colonists[i].skill(Work::Fish) as f32 + water::luck_bonus(counts, enabled);
            let _ = w.fish(id, water, luck, &rod)?;
        }
        // The rod's own stack wears (vanilla durability, saved with it); a broken rod is gone and the
        // next job fetches another from stock.
        if w.wear_tool(id, &rod, super::research_effects::tool_wear(self, 1, w.time())) == Ok(true) {
            self.rt.filth.sources.broken.push(id);
        }
        Ok(true)
    }

    /// Ponds he knows: dropped when no longer water, a new one found on the first plan and then with
    /// [`CHANCE_NEW_POND_PERCENT`] (and whenever none is known), never more than [`MAX_PONDS`].
    pub(crate) fn refresh_ponds(&mut self, w: &dyn World, home: Pos) {
        let now = w.time();
        self.rt.ponds.retain(|p| is_surface(w, *p));
        let chance = mix(now ^ (u64::from(home[0] as u32) << 21) ^ u64::from(home[2] as u32)) % 100 < CHANCE_NEW_POND_PERCENT;
        let due = self.rt.ponds.is_empty() || chance;
        if due && self.rt.ponds.len() < MAX_PONDS && now >= self.rt.pond_scan_at {
            self.rt.pond_scan_at = now + POND_SCAN_EVERY;
            let known = self.rt.ponds.clone();
            let new = find_ponds(w, home, SEARCH_RANGE, &known, MAX_PONDS - known.len());
            self.rt.ponds.extend(new);
        }
    }

    /// Whether the colonist `i` has a rod on him (in cargo or hand).
    pub(crate) fn has_rod(&self, w: &dyn World, i: usize) -> bool {
        let id = self.colonists[i].id;
        w.cargo(id).keys().any(|k| ToolKind::Rod.matches(k)) || w.equipment(id).get(&super::Slot::MainHand).is_some_and(|h| ToolKind::Rod.matches(h))
    }
}
