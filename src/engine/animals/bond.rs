//! Bonds between animals and their masters. Filled by B1.

use crate::engine::state::State;
use crate::core::animals::Note;
use mod_api::*;

/// B1.
pub fn register(_r: &mut dyn Registrar) {
}

/// B1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// B1.
pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {
}

/// B1.
pub fn force(_host: &mut dyn ServerHost, _animal: EntityRef, _player: PlayerRef) -> bool {
    false
}
