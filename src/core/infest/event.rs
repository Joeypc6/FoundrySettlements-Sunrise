//! I2: infestation event scheduling and deep-mining rolls (specs/INFESTATION.md 2).

use super::Settings;
use crate::core::World;
use crate::core::camp::Camp;

pub fn hive_count(_raid_level: u32) -> usize {
    0
}

pub fn can_start(_camp: &Camp, _day: u64, _peaceful: bool, _raid_active: bool, _rules: &Settings) -> bool {
    false
}

pub fn mining_triggered(_y: i32, _now: u64, _last_mining: u64, _rules: &Settings, _roll: u32) -> bool {
    false
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}
