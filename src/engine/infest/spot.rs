//! I1: server-side spot probe and `/foundry infest here` (specs/INFESTATION.md 1, 9).

use crate::core::infest::spot::Verdict;
use crate::engine::commands::Answer;
use crate::engine::lang;
use crate::engine::state::State;
use crate::trx;
use mod_api::*;

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn cmd_here(host: &mut dyn ServerHost, _player: PlayerRef) -> Answer {
    let verdict = Verdict::NoBuildingNear.line();
    let _ = host.commands().feedback(trx!("message.foundry_settlements.infest_here", "Spot: %s", lang::text(&verdict)), false);
    Ok(1)
}

pub fn reset() {}
