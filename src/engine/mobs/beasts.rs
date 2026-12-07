use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

pub fn finalize_spawn(_host: &dyn Host, _event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn mob_despawn(_host: &dyn Host, _event: &mut MobDespawnEvent<'_>) {}

pub fn baby_entity_spawn(_host: &mut dyn ServerHost, _event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn damage_post(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {}

pub fn living_drops(_host: &mut dyn ServerHost, _event: &mut LivingDropsEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn mob_griefing(_host: &dyn Host, _event: &mut EntityMobGriefingEvent) {}

pub fn reset() {}
