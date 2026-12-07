use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn left(_entity: u32) {}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn change_block_pre(_host: &mut dyn ServerHost, _event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn change_block(_host: &mut dyn ServerHost, _event: &mut EntityChangeBlockEvent<'_>) {}

pub fn teleport(_context: &dyn LoopContext, _event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
