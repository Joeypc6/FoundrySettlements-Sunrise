//! I5: guard clearing world actions (specs/INFESTATION.md 6).

use crate::engine::state::State;
use mod_api::*;

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn reset() {}
