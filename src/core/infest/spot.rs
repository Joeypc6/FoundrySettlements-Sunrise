//! I1: overhead-mountain spot eligibility and cell weighting (specs/INFESTATION.md 1).

use super::Settings;
use crate::core::Line;
use crate::line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Eligible,
    HasSky,
    RoofTooThin,
    TooBright,
    TooCold,
    NoBuildingNear,
    NoFloor,
    Sealed,
    NearHall,
}

impl Verdict {
    pub fn line(self) -> Line {
        match self {
            Verdict::Eligible => line!("message.foundry_settlements.infest_spot_eligible", "eligible"),
            Verdict::HasSky => line!("message.foundry_settlements.infest_spot_sky", "has sky"),
            Verdict::RoofTooThin => line!("message.foundry_settlements.infest_spot_roof", "roof too thin"),
            Verdict::TooBright => line!("message.foundry_settlements.infest_spot_bright", "too bright"),
            Verdict::TooCold => line!("message.foundry_settlements.infest_spot_cold", "too cold"),
            Verdict::NoBuildingNear => line!("message.foundry_settlements.infest_spot_no_building", "no building near"),
            Verdict::NoFloor => line!("message.foundry_settlements.infest_spot_no_floor", "no sturdy floor"),
            Verdict::Sealed => line!("message.foundry_settlements.infest_spot_sealed", "cell is sealed"),
            Verdict::NearHall => line!("message.foundry_settlements.infest_spot_near_hall", "too close to town hall"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CellProbe {
    pub air_2: bool,
    pub sturdy_floor: bool,
    pub wide_2x2: bool,
    pub sky: bool,
    pub roof_depth: u32,
    pub block_light: u8,
    pub temp_c: f32,
    pub near_structure: bool,
    pub sealed_1x1x2: bool,
    pub near_hall: bool,
}

pub fn temp_weight(_temp_c: f32) -> f32 {
    0.0
}

pub fn check(_probe: &CellProbe, _rules: &Settings) -> Verdict {
    Verdict::NoBuildingNear
}

pub fn weight(_probe: &CellProbe, _rules: &Settings) -> f32 {
    0.0
}

pub fn is_roof_block(_id: &str) -> bool {
    false
}
