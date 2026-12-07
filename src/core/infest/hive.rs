//! I2: hive clocks, dormancy, spread and jelly production (specs/INFESTATION.md 3).

use super::{Hive, Settings};
use crate::core::Pos;

pub const INSECT_TICKS: u64 = 6_000;
pub const SPREAD_TICKS: u64 = 48_000;
pub const JELLY_MIN_TICKS: u64 = 10_400;
pub const JELLY_MAX_TICKS: u64 = 12_000;
pub const DORMANT_TEMP_C: f32 = -17.0;
pub const HEAT_TARGET_C: f32 = 38.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiveStep {
    pub spawn_insect: bool,
    pub spread: bool,
    pub drop_jelly: u32,
}

pub fn new_hive(now: u64, outbreak: u32) -> Hive {
    Hive { born: now, next_insect: 0, next_spread: 0, next_jelly: 0, outbreak }
}

pub fn is_dormant(_temp_c: f32) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
pub fn step(
    _hive: &mut Hive,
    _now: u64,
    _temp_c: f32,
    _hive_insects: usize,
    _outbreak_insects: usize,
    _total_hives: usize,
    _nearby_jelly: u32,
    _rules: &Settings,
) -> HiveStep {
    HiveStep::default()
}

pub fn spread_clear(_pos: Pos, _others: &[Pos]) -> bool {
    false
}

pub fn age(_hive: &mut Hive, _ticks: u64) {}
