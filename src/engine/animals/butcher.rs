//! Slaughter and butchering. Filled by A3.

use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;

/// A3.
pub fn slaughter(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// A3.
pub fn butcher(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _body: EntityRef, _table: Pos, _factor: f32) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// A3.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}
