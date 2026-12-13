use super::super::camp::Camp;
use super::super::damage::{self, Cause, Props, Seen};
use super::super::thoughts::DAY;
use super::super::Pos;

pub const THEFT_CAP: u32 = 8;
pub const LOOT_TICKS: u64 = 3 * DAY;
/// Blueprint name of the one-block repair orders for taken terrain; they are not buildings.
pub const TERRAIN: &str = "colony_land";
/// The one damage-record key of all taken terrain, under the world so no building can have it.
pub const TERRAIN_KEY: Pos = [0, -4096, 0];

/// Whether an Enderman's block pick-up must be refused.
pub fn blocks_pickup(kind: &str, claimed: bool, from_air: bool, to_air: bool, protected: bool, repairable: bool) -> bool {
    takes(kind, claimed, from_air, to_air) && (protected || !repairable)
}

/// Whether this block change is an Enderman taking a block of a claim.
pub fn takes(kind: &str, claimed: bool, from_air: bool, to_air: bool) -> bool {
    kind == "minecraft:enderman" && claimed && !from_air && to_air
}

/// Hut blocks, containers, graves, beds and doors are never taken.
pub fn is_protected_block(block: &str, container: bool) -> bool {
    container || block.starts_with("foundry_settlements:") || block.ends_with("_bed") || block.ends_with("_door")
}

/// Whether the record can bring `block` back.
pub fn is_repairable(block: &str, props: &[(String, String)]) -> bool {
    damage::ghostable(block, props) && damage::item_for(block).is_some()
}

/// `gear` is a tool or a piece of armour.
pub fn may_steal_item(item: &str, gear: bool) -> bool {
    !gear && item != "minecraft:air" && !item.starts_with("foundry_settlements:")
}

pub fn theft_amount(held: u32) -> u32 {
    held.min(THEFT_CAP)
}

/// The once-a-night roll of one Enderman.
pub fn theft_roll(uuid: u128, night: u64, percent: i32) -> bool {
    let mut x = (uuid as u64) ^ ((uuid >> 64) as u64) ^ night.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    ((x % 100) as i32) < percent
}

impl Camp {
    /// Records a block taken from the claim so repair puts it back.
    pub fn record_taken(&mut self, pos: Pos, block: String, props: Props, now: u64) -> bool {
        let building = self.footprint(pos).unwrap_or(TERRAIN_KEY);
        self.record_removed_with(building, vec![Seen { pos, block, props, turned: false }], Cause::Mob, now)
    }
}
