use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

pub fn mob_despawn(_host: &dyn Host, _event: &mut MobDespawnEvent<'_>) {}

pub fn conversion(_host: &mut dyn ServerHost, _event: &mut LivingConversionPreEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
