use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn left(_entity: u32) {}

pub fn finalize_spawn(_host: &dyn Host, _event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn damage_post(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {}

pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
