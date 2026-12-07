use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn drop_pack(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _pack_key: u128, _at: [f64; 3]) {}

pub fn reset() {}
