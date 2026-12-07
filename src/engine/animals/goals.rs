//! Guarding animals: targets given with `set_target`, no registered goals. Filled by R2.

use crate::engine::state::State;
use mod_api::*;

/// R2.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}
