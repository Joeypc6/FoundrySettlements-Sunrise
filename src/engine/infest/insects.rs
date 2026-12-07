//! I3: hive-born insect attributes, 10-tick targeting driver, heatstroke and silverfish burrow block (specs/INFESTATION.md 4).

use crate::engine::state::State;
use mod_api::*;

pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn change_block_pre(_host: &mut dyn ServerHost, _event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn reset() {}
