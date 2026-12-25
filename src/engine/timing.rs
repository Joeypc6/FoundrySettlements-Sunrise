//! SCALE1 (#864) adapter: which settlements stand still, and the nights the players sleep away.
//!
//! The hooks read [`STILL`], published from the level tick, and never the camps' state.

use super::state::State;
use crate::core::timing;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};

/// Ticks between two looks at who is online.
pub const EVERY: u64 = 20;

/// What belongs to settlements whose time stands still.
#[derive(Debug, Default, PartialEq)]
struct Still {
    colonists: HashSet<i32>,
    colonies: HashSet<u32>,
    /// All the ticks each settlement stood still, the running ones too (`SettlementClock::frozen`).
    frozen: HashMap<u32, u64>,
}

static STILL: RwLock<Option<Arc<Still>>> = RwLock::new(None);
/// The time of day and the game time at the last tick.
static CLOCKS: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn still() -> Option<Arc<Still>> {
    STILL.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether `entity` is a colonist nobody may hurt now: its settlement runs no body that could answer.
pub fn shielded(entity: i32) -> bool {
    still().is_some_and(|s| s.colonists.contains(&entity))
}

/// Whether the settlement with this `colony_id` stands still.
pub fn colony_paused(id: u32) -> bool {
    still().is_some_and(|s| s.colonies.contains(&id))
}

/// Whether the camps have been looked at since the server started.
pub fn known() -> bool {
    still().is_some()
}

/// How long the settlement with this `colony_id` has stood still in all; `None` while that is not known.
pub fn frozen(id: u32) -> Option<u64> {
    still().and_then(|s| s.frozen.get(&id).copied())
}

fn publish(host: &dyn ServerHost, level: LevelRef, state: &State) {
    let paused = || state.camps.iter().filter(|c| c.clock.paused());
    let next = Still {
        colonists: paused().flat_map(|c| &c.colonists).filter_map(|c| level.entity_by_uuid(host, EntityUuid(c.uuid))).map(|e| e.id().get() as i32).collect(),
        colonies: paused().map(|c| c.colony_id).collect(),
        frozen: state.camps.iter().map(|c| (c.colony_id, c.clock.frozen)).collect(),
    };
    *STILL.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(next));
}

/// Runs before everything else that ticks the camps.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, time: u64) {
    let day = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    let was = CLOCKS.lock().unwrap_or_else(|e| e.into_inner()).replace((day, time));
    if time % EVERY == 0 || was.is_none() {
        let online: Vec<u128> = host.players().server_players().into_iter().map(|p| p.uuid()).collect();
        state.dirty |= timing::settle(&mut state.camps, &state.rules, &online, time);
        publish(&*host, level, state);
    }
    let skipped = was.map_or(0, |was| timing::night_skip(was, (day, time)));
    if skipped > 0 {
        state.camps.iter_mut().for_each(|camp| camp.skip_night(skipped, time, day));
        state.dirty = true;
    }
}

/// Forgets the world on server stop.
pub fn reset() {
    *STILL.write().unwrap_or_else(|e| e.into_inner()) = None;
    *CLOCKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Test helper: the snapshot one still settlement leaves.
#[cfg(test)]
pub(crate) fn test_still(colonist: i32, colony: u32, frozen: u64) {
    *STILL.write().unwrap_or_else(|e| e.into_inner()) =
        Some(Arc::new(Still { colonists: [colonist].into(), colonies: [colony].into(), frozen: [(colony, frozen)].into() }));
}
