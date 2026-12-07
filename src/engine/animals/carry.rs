//! Carrying an animal. Filled by A3.

use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;

/// A3.
pub fn carry(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _to: Option<Pos>) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// A3.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}
