//! A harmed or half-tamed animal turns on you. Filled by T1.

use crate::engine::state::State;
use mod_api::*;

/// T1.
pub fn damaged(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {
}

/// T1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

/// T1.
pub fn reset() {}
