//! Vanilla goals are never removed (spec 9.3), so a target kept from before taming or a rank change is dropped here.

use super::allegiance::{drops_target, snapshot};
use crate::core::animals::Owner;
use crate::core::animals::allegiance::defender_clears;
use crate::engine::mobs::target::clear_target;
use crate::engine::state::State;
use mod_api::*;

const EVERY: u64 = 10;
const DEFENDER_REACH: f64 = 32.0;

/// A golem already hunting the mob raises no target change at taming, so it is released here once.
pub fn tamed(host: &mut dyn ServerHost, animal: EntityRef, owner: Owner) {
    let Some(snap) = snapshot() else { return };
    let (Some(level), Some(at)) = (animal.level(&*host), animal.position(&*host)) else { return };
    let pos = at.map(|v| v.floor() as i32);
    let mut hunters = Vec::new();
    let _ = level.visit_entities_in(&*host, at.map(|v| v - DEFENDER_REACH), at.map(|v| v + DEFENDER_REACH), &mut |e| {
        if defender_clears(&snap.relations, &crate::engine::kind_of(&*host, e), owner, pos)
            && host.mob(e).and_then(|m| m.target(&*host)).is_some_and(|t| t.entity().id() == animal.id())
        {
            hunters.push(e);
        }
        std::ops::ControlFlow::Continue(())
    });
    for hunter in hunters {
        clear_target(host, hunter);
    }
}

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
    super::trained::stand_down(animal.id().get());
    clear_target(host, animal);
}
