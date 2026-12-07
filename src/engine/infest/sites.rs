//! I4: spawner chunk scan and infested-stone nest discovery (specs/INFESTATION.md 5).

use crate::core::infest::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn break_block(_host: &mut dyn ServerHost, _event: &mut BreakBlockEvent<'_>) {}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
