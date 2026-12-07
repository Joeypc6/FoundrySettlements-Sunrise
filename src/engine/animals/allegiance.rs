//! Which side a creature is on. Filled by R1.

use crate::core::camp::Camp;
use mod_api::*;

/// R1.
pub fn publish(_camps: &[Camp]) {
}

/// R1.
pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

/// R1.
pub fn incoming(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

/// R1.
pub fn reset() {}
