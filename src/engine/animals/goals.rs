//! Vanilla goals are never removed (spec 9.3), so a target kept from before taming or a rank change is dropped here.

use super::allegiance::{drops_target, snapshot};
use crate::engine::mobs::target::clear_target;
use crate::engine::state::State;
use mod_api::*;

const EVERY: u64 = 10;

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, _state: &mut State, now: u64) {
    if now % EVERY != 0 {
        return;
    }
    let Some(snap) = snapshot() else { return };
    for id in super::tame::tracked_ids() {
        let flags = super::table::get(id);
        let Some(owner) = flags.owner.filter(|_| flags.tamed && !flags.downed && !flags.corpse) else { continue };
        let Some(animal) = host.entity(id).filter(|a| a.level(&*host) == Some(level)) else { continue };
        let Some(target) = host.mob(animal).and_then(|m| m.target(&*host)) else { continue };
        if drops_target(&*host, &snap, owner, id, target.entity()) {
            clear_target(host, animal);
        }
    }
}

/// On release the vanilla goals take over again, so only what Foundry drove is forgotten.
pub fn released(host: &mut dyn ServerHost, animal: EntityRef) {
    super::trained::stand_down(animal.id());
    clear_target(host, animal);
}
