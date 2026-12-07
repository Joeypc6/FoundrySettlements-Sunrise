//! The colony herd. Filled by H1.

use crate::engine::state::State;
use crate::core::animals::Note;
use crate::core::animals::Marks;
use mod_api::*;

/// H1.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

/// H1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// H1.
pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {
}

/// H1.
pub fn list(_host: &mut dyn ServerHost, _player: PlayerRef) -> Vec<Text> {
    Vec::new()
}

/// H1.
pub fn mark(_host: &mut dyn ServerHost, _animal: EntityRef, _marks: Marks) -> bool {
    false
}
