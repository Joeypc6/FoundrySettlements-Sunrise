//! HAZARDS3: runs the sealed ruin vaults for the overworld's players, with or without a settlement.

use super::state::State;
use super::{lang, world};
use crate::core::Pos;
use crate::core::ruin_vaults::EVERY;
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

pub(super) fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, time: u64, night: bool) {
    // Until `world.json` is read, nobody knows which vaults stand.
    if time % EVERY != 0 || !state.world_loaded {
        return;
    }
    let players: Vec<(u128, Pos)> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(&*host) == Some(level) && p.game_mode(&*host) != Some(GameMode::Spectator))
        .filter_map(|p| Some((p.uuid(), p.body(&*host)?.entity().position(&*host)?.map(|v| v.floor() as i32))))
        .collect();
    if players.is_empty() {
        return;
    }
    let mut w = world::SunriseWorld {
        traversal: Default::default(),
        host: RefCell::new(&mut *host),
        level,
        entities: HashMap::new(),
        cargo: &mut state.cargo,
        known: RefCell::new(&mut state.creatures),
        uuids: HashMap::new(),
        hands: None,
        time,
        night,
        power: None,
    };
    let pass = state.vaults.step(&mut state.camps, &mut w, &players, state.rules.ruin_vaults);
    drop(w);
    state.dirty |= pass.changed;
    for (player, note) in pass.notes {
        if let Some(p) = host.player(player) {
            let _ = p.tell(host, lang::text(&note));
        }
    }
}
