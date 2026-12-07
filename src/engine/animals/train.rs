//! Training. Filled by H5.

use crate::core::{ColonistId, Reason};
use crate::engine::world::SunriseWorld;
use crate::core::animals::Trainable;
use mod_api::*;

/// H5.
pub fn attempt(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _item: &str, _trainable: Trainable) -> Result<bool, Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// H5.
pub fn force(_host: &mut dyn ServerHost, _animal: EntityRef, _trainable: Trainable) -> bool {
    false
}
