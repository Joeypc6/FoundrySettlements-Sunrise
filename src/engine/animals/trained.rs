//! What trained animals do: follow, stay, attack, haul. Filled by H6.

use crate::engine::state::State;
use mod_api::*;

/// H6.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// H6.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}
