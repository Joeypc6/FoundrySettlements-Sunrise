use super::GUANO;

pub const DROP_CAP: usize = 8;

pub fn is_fertiliser(item: &str) -> bool {
    item == "minecraft:bone_meal" || item == GUANO
}

pub fn may_drop(_nearby: usize, _enabled: bool) -> bool {
    false
}
