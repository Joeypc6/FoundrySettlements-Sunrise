use crate::core::camp::Camp;
use crate::core::World;

pub const SCOUT_TICKS: u64 = 6_000;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn may_pick_illager(_camp: &Camp, _now: u64) -> bool {
    false
}
