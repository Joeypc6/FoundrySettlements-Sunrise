use super::phantom::is_night_time;

pub fn can_start(day_time: u64) -> bool {
    is_night_time(day_time)
}

pub fn undead_kind(cold: bool, swamp: bool) -> &'static str {
    if swamp {
        "minecraft:bogged"
    } else if cold {
        "minecraft:stray"
    } else {
        "minecraft:skeleton"
    }
}

pub fn should_discard_undead(day_time: u64, saw_night: bool, day_jumped_back: bool) -> bool {
    !is_night_time(day_time) && (saw_night || day_jumped_back)
}
