//! I5: guard clearing world actions (specs/INFESTATION.md 6).

use crate::core::infest::clear;
use crate::engine::state::State;
use crate::tr;
use mod_api::*;

const CHECK_EVERY: u64 = 20;

/// Rewards an outbreak once its hives and insects are gone.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % CHECK_EVERY != 0 {
        return;
    }
    for ci in 0..state.camps.len() {
        for open in clear::hiveless(&state.camps[ci]) {
            // Unloaded ground hides its insects, so it cannot count as cleared.
            if !level.is_loaded(&*host, open.min) || !level.is_loaded(&*host, open.max) || super::hive::living_insects(&*host, level, open.min, open.max, open.outbreak) > 0 {
                continue;
            }
            if clear::reward(&mut state.camps[ci], open.outbreak, now) {
                state.dirty = true;
                let message = tr!("message.foundry_settlements.infest_cleared", "The infestation is cleared.");
                crate::engine::tell(host, &state.camps[ci], || message.clone());
            }
        }
    }
}

pub fn reset() {}
