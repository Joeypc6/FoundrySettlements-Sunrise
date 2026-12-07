use crate::engine::commands::Answer;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn debug_patrol(_host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    Ok(0)
}

pub fn debug_raid(_host: &mut dyn ServerHost, _source: &CommandSource, _culture: Option<&str>) -> Answer {
    Ok(0)
}

pub fn reset() {}
