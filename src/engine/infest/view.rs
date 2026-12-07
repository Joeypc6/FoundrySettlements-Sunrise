//! I7: infestation screen data enrichment and frontier marker sync (specs/INFESTATION.md 2, 8).

use crate::core::camp::Camp;
use crate::core::screens::Live;
use crate::engine::state::State;
use mod_api::*;

pub fn populate(_host: &dyn ServerHost, _camp: &Camp, _live: &mut Live) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn reset() {}
