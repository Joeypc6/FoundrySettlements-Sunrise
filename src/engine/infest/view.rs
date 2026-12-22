//! I7: infestation screen data enrichment and frontier marker sync (specs/INFESTATION.md 2, 8).

use crate::core::camp::Camp;
use crate::core::screens::Live;
use crate::engine::state::State;
use mod_api::*;

pub fn populate(host: &dyn ServerHost, camp: &Camp, live: &mut Live) {
    let Some(level) = host.level(crate::engine::DIMENSION) else {
        return;
    };
    live.infest = camp
        .infest_sites
        .iter()
        .filter(|s| level.is_loaded(host, s.pos))
        .map(|s| (s.id, super::hive::insects_at(host, level, s.kind, s.pos)))
        .collect();
}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn reset() {}
