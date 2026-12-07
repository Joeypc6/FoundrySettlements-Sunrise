//! Taking products from animals. Filled by H2.

use crate::core::{ColonistId, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;

/// H2.
pub fn gather(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _product: u8, _item: &str) -> Result<(), Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// H2.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// H2.
pub fn force_product(_host: &mut dyn ServerHost, _animal: EntityRef) -> bool {
    false
}
