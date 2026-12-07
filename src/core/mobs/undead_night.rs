pub fn undead_kind(_cold: bool, _swamp: bool) -> &'static str {
    "minecraft:skeleton"
}

pub fn should_discard_at_dawn(_day_time: u64) -> bool {
    false
}
