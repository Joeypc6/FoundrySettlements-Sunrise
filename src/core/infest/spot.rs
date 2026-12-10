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

pub fn temp_weight(temp_c: f32) -> f32 {
    ((temp_c + 17.0) / 9.0).clamp(0.0, 1.0)
}

pub fn check(probe: &CellProbe, rules: &Settings) -> Verdict {
    if probe.sky { Verdict::HasSky }
    else if probe.roof_depth < rules.roof_depth.max(0) as u32 { Verdict::RoofTooThin }
    else if i32::from(probe.block_light) > rules.max_light { Verdict::TooBright }
    else if !probe.temp_c.is_finite() || probe.temp_c <= -17.0 { Verdict::TooCold }
    else if !probe.near_structure { Verdict::NoBuildingNear }
    else if !probe.air_2 || !probe.sturdy_floor { Verdict::NoFloor }
    else if probe.sealed_1x1x2 { Verdict::Sealed }
    else if probe.near_hall { Verdict::NearHall }
    else { Verdict::Eligible }
}

pub fn weight(probe: &CellProbe, rules: &Settings) -> f32 {
    if check(probe, rules) != Verdict::Eligible { return 0.0; }
    (8.0 - f32::from(probe.block_light)).max(0.0) / 8.0 * temp_weight(probe.temp_c)
}

pub fn is_roof_block(id: &str) -> bool {
    let Some(id) = id.strip_prefix("minecraft:") else { return false };
    matches!(id, "stone" | "granite" | "diorite" | "andesite" | "tuff" | "deepslate" | "dirt" | "coarse_dirt" | "rooted_dirt" | "gravel")
        || id.ends_with("_ore")
}
