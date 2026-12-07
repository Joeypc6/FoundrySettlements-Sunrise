//! FACTIONS-EVO 4: where the world's faction state lives under the world folder. Today only `world.json`
//! (`core/world_file.rs`); the region files come with the sites (S1, S2).

use super::state::State;
use crate::core::world_file::{self, Loaded, VERSION, WorldFile};
use mod_api::*;
use std::path::PathBuf;

fn dir(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join("foundry_settlements"))
}

/// Loads `world.json` once; false while it can't be read (nothing is written until it can).
pub fn load(host: &dyn ServerHost, state: &mut State) -> bool {
    if state.world_loaded {
        return true;
    }
    let Some(dir) = dir(host) else { return false };
    match world_file::read(&dir) {
        Ok(Loaded::Found(file)) => {
            state.evolution = file.evolution;
            state.faction_clock = file.faction_clock;
            state.roster = file.roster;
        }
        // An older world: the evolution the level attachment held carries over.
        Ok(Loaded::Missing) => {}
        Ok(Loaded::Bad(bad)) => log::error!("Foundry Settlements: world.json could not be read and was kept as {}", bad.display()),
        Err(e) => {
            log::warn!("Foundry Settlements: world.json can't be opened yet: {e}");
            return false;
        }
    }
    state.world_loaded = true;
    true
}

/// Writes `world.json` when it changed.
pub fn save(host: &dyn ServerHost, state: &mut State) {
    if !state.world_loaded {
        return;
    }
    let Some(dir) = dir(host) else { return };
    let file = WorldFile { version: VERSION, evolution: state.evolution.clone(), faction_clock: state.faction_clock, roster: state.roster.clone() };
    let text = file.encode();
    if text == state.world_written {
        return;
    }
    match world_file::write(&dir, &text) {
        Ok(()) => state.world_written = text,
        Err(e) => log::error!("Foundry Settlements: writing world.json failed: {e}"),
    }
}
