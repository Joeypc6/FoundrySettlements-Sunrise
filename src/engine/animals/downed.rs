//! Knock-out: the blow, the lying box, waking. Filled by A1.

use crate::engine::state::State;
use mod_api::*;

/// A1.
pub fn register(_r: &mut dyn Registrar) {
}

/// A1.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

/// A1.
pub fn incoming(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

/// A1.
pub fn death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) -> Flow {
    Flow::Continue
}

/// A1.
pub fn damaged(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {
}

/// A1.
pub fn ticked(_host: &mut HostSide<'_>, _event: &mut EntityTickPostEvent<'_>) {
}

/// A1.
pub fn healed(_event: &mut LivingHealEvent<'_>) -> Flow {
    Flow::Continue
}

/// A1.
pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

/// A1.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// A1.
pub fn size(_host: &dyn Host, _event: &mut EntitySizeEvent<'_>) {
}

/// A1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// A1.
pub fn knock_out(_host: &mut dyn ServerHost, _animal: EntityRef) -> bool {
    false
}

/// A1.
pub fn wake(_host: &mut dyn ServerHost, _animal: EntityRef) -> bool {
    false
}

/// A1.
pub fn reset() {}
