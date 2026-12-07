//! Animal hunger, troughs and feeding spots. Filled by N1.

use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use crate::engine::state::State;
use mod_api::*;

/// N1.
pub fn register(_r: &mut dyn Registrar) {
}

/// N1.
pub fn ticked(_host: &mut HostSide<'_>, _event: &mut EntityTickPostEvent<'_>) {}

/// N1.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// N1.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// N1.
pub fn feed(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _item: &str) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// N1.
pub fn stock(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _at: Pos, _item: &str, _count: u32) -> Result<u32, Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// N1.
pub fn set_food(_host: &mut dyn ServerHost, _animal: EntityRef, _permille: u32) -> bool {
    false
}
