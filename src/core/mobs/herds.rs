use super::events::{EventMobAction, horiz_dist_sq, mix};
use crate::core::Pos;
use crate::core::thoughts::DAY;

pub const MIGRATION_DURATION: u64 = 2 * DAY;
pub const MIGRATION_MIN: u32 = 5;
pub const MIGRATION_MAX: u32 = 12;

pub fn migration_candidates(mountain: bool, dry: bool, cold: bool) -> Vec<&'static str> {
    if mountain {
        vec!["minecraft:goat", "minecraft:llama", "minecraft:sheep"]
    } else if dry {
        vec!["minecraft:rabbit", "minecraft:llama", "minecraft:sheep"]
    } else if cold {
        vec!["minecraft:rabbit", "minecraft:goat", "minecraft:sheep"]
    } else {
        vec!["minecraft:cow", "minecraft:sheep", "minecraft:llama", "minecraft:rabbit", "minecraft:goat"]
    }
}

pub fn migration_count(seed: u64) -> u32 {
    MIGRATION_MIN + (mix(seed) % u64::from(MIGRATION_MAX - MIGRATION_MIN + 1)) as u32
}

pub fn far_edge(center: Pos, start: Pos, claim_radius_chunks: i32) -> Pos {
    let dx = f64::from(center[0] - start[0]);
    let dz = f64::from(center[2] - start[2]);
    let len = (dx * dx + dz * dz).sqrt();
    let dist = f64::from(claim_radius_chunks.max(2) * 16 + 16);
    if len < 1.0 {
        return [center[0] + dist as i32, center[1], center[2]];
    }
    [center[0] + (dx / len * dist).round() as i32, center[1], center[2] + (dz / len * dist).round() as i32]
}

pub fn migrant_action(now: u64, until: u64, at: Pos, dest: Pos, tamed: bool, penned: bool) -> EventMobAction {
    if tamed || penned {
        EventMobAction::Keep
    } else if now >= until || horiz_dist_sq(at, dest) <= 64 {
        EventMobAction::Discard
    } else {
        EventMobAction::Walk(dest)
    }
}
