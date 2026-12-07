use crate::core::camp::Camp;
use crate::core::World;

pub const KIN_REVENGE_RADIUS: f64 = 16.0;
pub const OVERWORLD_HOGLIN_CAP: usize = 4;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn overworld_hoglin_allowed(_dimension: &str, _enabled: bool, _nearby: usize) -> bool {
    false
}

pub fn passing_sniffer_done(_arrived: u64, _now: u64, _tamed: bool) -> bool {
    false
}
