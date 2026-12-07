use crate::core::mobs::MobEventKind;
use crate::engine::commands::Answer;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn force_event(_host: &mut dyn ServerHost, _source: &CommandSource, _kind: MobEventKind) -> Answer {
    Ok(0)
}

pub fn status_cmd(_host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    Ok(0)
}

pub fn debug_tick(_host: &mut dyn ServerHost, _source: &CommandSource, _ticks: u64) -> Answer {
    Ok(0)
}

pub fn reset() {}
