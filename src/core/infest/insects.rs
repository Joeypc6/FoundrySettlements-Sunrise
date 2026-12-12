//! I3: hive-born insect stats, defence radius, heatstroke and tame lock (specs/INFESTATION.md 4).

use crate::core::camp::Camp;
use crate::core::{Pos, Vec3};

pub const DEFENCE_RADIUS: f64 = 10.0;
pub const HEATSTROKE_TEMP_C: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub max_health: f32,
    pub armour: f32,
    pub attack: f32,
}

pub fn stats(_kind: &str) -> Option<Stats> {
    None
}

/// Guard kinds in turn; where no 2x2 floor fits, a smaller insect takes the spider's place.
pub fn pick_kind(wide_2x2: bool, index: usize, allowed: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    let [spider, cave_spider, silverfish] = super::INSECTS;
    let kind = [silverfish, cave_spider, spider][index % 3];
    if !allowed(kind) {
        None
    } else if kind == spider && !wide_2x2 {
        [cave_spider, silverfish].into_iter().find(|k| allowed(k))
    } else {
        Some(kind)
    }
}

pub fn within_defence(_pos: Vec3, _hives: &[Pos]) -> bool {
    false
}

pub fn hive_blocks_tame(_camp: &Camp, _outbreak: Option<u32>) -> bool {
    false
}

pub fn takes_heat_damage(_temp_c: f32) -> bool {
    false
}
