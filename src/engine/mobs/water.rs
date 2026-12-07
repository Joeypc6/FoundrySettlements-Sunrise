use crate::core::mobs::water::WaterCounts;
use crate::engine::commands::Answer;
use mod_api::*;

pub fn count_near(_host: &dyn Host, _level: LevelRef, _pos: [i32; 3]) -> WaterCounts {
    WaterCounts::default()
}

pub fn debug_fish(_host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    Ok(0)
}
