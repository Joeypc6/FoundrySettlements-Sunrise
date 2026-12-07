//! Volatile oil: the item and its blast. Filled by F1.

use crate::engine::state::State;
use mod_api::*;

/// F1.
pub fn register(_r: &mut dyn Registrar) {
}

/// F1.
pub fn detonate(_host: &mut dyn ServerHost, _event: &mut ExplosionDetonateEvent<'_>) {
}

/// F1.
pub fn default_components(_event: &mut ModifyDefaultComponentsEvent<'_>) {
}

/// F1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

/// F1.
pub fn reset() {}
