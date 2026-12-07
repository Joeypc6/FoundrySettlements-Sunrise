use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn player_spawn_phantoms(_host: &mut dyn ServerHost, _event: &mut PlayerSpawnPhantomsEvent<'_>) -> Option<PhantomSpawnResult> {
    None
}

pub fn reset() {}
