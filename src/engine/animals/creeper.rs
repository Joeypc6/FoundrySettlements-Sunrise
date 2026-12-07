//! The creeper rework. Filled by K1.

use crate::engine::state::State;
use mod_api::*;

/// K1.
pub fn register(_r: &mut dyn Registrar) {
}

/// K1.
pub fn death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) -> Flow {
    Flow::Continue
}

/// K1.
pub fn incoming(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

/// K1.
pub fn griefing(_host: &dyn Host, _event: &mut EntityMobGriefingEvent) {
}

/// K1.
pub fn explosion_start(_host: &mut dyn ServerHost, _event: &mut ExplosionStartEvent<'_>) -> Flow {
    Flow::Continue
}

/// K1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

/// K1.
pub fn reset() {}
