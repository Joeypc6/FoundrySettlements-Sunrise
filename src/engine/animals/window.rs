//! The animal's own window. Filled by U2.

use crate::engine::state::State;
use crate::core::animals::Note;
use mod_api::*;

/// U2.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// U2.
pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {
}
