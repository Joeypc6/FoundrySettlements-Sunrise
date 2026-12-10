use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

pub fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    if event.mob.entity().tags(host).is_some_and(|tags| tags.contains(crate::core::mobs::TAG_RISEN)) {
        *event.result = Despawn::Deny;
    }
}

pub fn conversion(host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
    if host.entity(event.entity).and_then(|entity| entity.tags(&*host)).is_some_and(|tags| tags.contains(crate::core::mobs::TAG_RISEN)) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
