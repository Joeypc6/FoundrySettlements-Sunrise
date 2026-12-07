use crate::core::camp::Camp;
use crate::core::World;

pub const MAX_PHANTOMS: usize = 4;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn is_sleepless(_last_slept: u64, _now: u64, _after_days: i32) -> bool {
    false
}

pub fn may_spawn(_sleepless: bool, _night: bool, _open_sky: bool, _warded: bool, _alive: usize) -> bool {
    false
}
