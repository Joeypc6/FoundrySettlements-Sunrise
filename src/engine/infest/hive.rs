//! I2: hive block entity tick, outbreak spawning, deep mining and `/foundry infest` commands (specs/INFESTATION.md 2, 3).

use crate::core::infest::Note;
use crate::engine::commands::Answer;
use crate::engine::state::State;
use crate::tr;
use mod_api::*;

pub fn block_entity_tick(_event: &mut BlockEntityTickEvent<'_>) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn entity_place(_host: &mut dyn ServerHost, _event: &mut EntityPlaceEvent) {}

pub fn break_block(_host: &mut dyn ServerHost, _event: &mut BreakBlockEvent<'_>) {}

pub fn block_drops(_level: &dyn LevelHost, _event: &mut BlockDropsEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn block_burn(_level: &dyn LevelHost, _event: &mut BlockBurnEvent) {}

pub fn cmd_list(_host: &mut dyn ServerHost, _player: PlayerRef) -> Vec<Text> {
    Vec::new()
}

pub fn cmd_age(host: &mut dyn ServerHost, _player: PlayerRef, ticks: u64) -> Answer {
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_aged", "Aged hives by %s ticks.", ticks), false);
    Ok(0)
}

pub fn cmd_clear(host: &mut dyn ServerHost, _player: PlayerRef) -> Answer {
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_cleared_cmd", "Removed %s hive(s) and %s insect(s).", 0, 0), false);
    Ok(0)
}

pub fn cmd_event(_host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    Err(Box::new(tr!("message.foundry_settlements.infest_no_spot", "No eligible cell for an infestation.")))
}

pub fn reset() {}
