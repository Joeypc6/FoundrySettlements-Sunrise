use super::GUANO;

pub const DROP_CAP: usize = 8;
pub const DROP_INTERVAL: u64 = 24_000;

pub fn is_fertiliser(item: &str) -> bool {
    item == "minecraft:bone_meal" || item == GUANO
}

pub fn may_drop(nearby: usize, enabled: bool) -> bool {
    enabled && nearby < DROP_CAP
}

pub fn due(now: u64, last_drop: u64) -> bool {
    now.saturating_sub(last_drop) >= DROP_INTERVAL
}
