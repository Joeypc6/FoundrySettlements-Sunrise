//! Animal bodies: death, rot, the cap. Filled by A2.

use crate::engine::state::State;
use mod_api::*;

/// A2.
pub fn register(_r: &mut dyn Registrar) {
}

/// A2.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

/// A2.
pub fn death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) -> Flow {
    Flow::Continue
}

/// A2.
pub fn drops(_host: &mut dyn ServerHost, _event: &mut LivingDropsEvent<'_>) -> Flow {
    Flow::Continue
}

/// A2.
pub fn incoming(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

/// A2.
pub fn ticked(_host: &mut HostSide<'_>, _event: &mut EntityTickPostEvent<'_>) {}

/// A2.
pub fn healed(_event: &mut LivingHealEvent<'_>) -> Flow {
    Flow::Continue
}

/// A2.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// A2.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// A2.
pub fn mark_kill(_host: &mut dyn ServerHost, _animal: EntityRef, _corpse: bool) {
}

/// A2.
pub fn set_rot(_host: &mut dyn ServerHost, _animal: EntityRef, _permille: u32) -> bool {
    false
}

/// A2.
pub fn reset() {}
