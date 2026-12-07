//! Per-mob behaviour and spawn switches. Filled by M1.

use crate::engine::state::State;
use mod_api::*;

/// M1.
pub fn register(_r: &mut dyn Registrar) {
}

/// M1.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {
}

/// M1.
pub fn finalize(_host: &dyn Host, _event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    Flow::Continue
}

/// M1.
pub fn placement(_host: &dyn Host, _event: &mut MobSpawnPlacementCheckEvent<'_>) {
}

/// M1.
pub fn potential(_host: &dyn Host, _event: &mut PotentialSpawnsEvent<'_>) -> Flow {
    Flow::Continue
}

/// M1.
pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

/// M1.
pub fn incoming(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

/// M1.
pub fn damaged(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {
}

/// M1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

/// M1.
pub fn reset() {}
