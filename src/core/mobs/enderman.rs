pub const THEFT_CAP: u32 = 8;

pub fn blocks_claim_pickup(kind: &str, claimed: bool, from_air: bool, to_air: bool) -> bool {
    kind == "minecraft:enderman" && claimed && !from_air && to_air
}

pub fn is_protected_block(_block_id: &str) -> bool {
    false
}

pub fn may_steal_item(_item_id: &str) -> bool {
    false
}
