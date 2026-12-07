//! Pens and leads. Filled by H3.

use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use crate::engine::state::State;
use mod_api::*;

/// H3.
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {
}

/// H3.
pub fn leash(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _on: bool) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// H3.
pub fn restrict(_w: &mut SunriseWorld<'_, '_>, _animal: EntityRef, _area: Option<(Pos, i32)>) {
}
