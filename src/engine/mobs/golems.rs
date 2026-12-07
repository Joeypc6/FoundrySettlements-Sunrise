use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

pub fn entity_place(_host: &mut dyn ServerHost, _event: &mut EntityPlaceEvent) {}

pub fn incoming_damage(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
