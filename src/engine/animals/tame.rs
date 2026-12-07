//! Taming, ownership, persistence. Filled by T1.

use crate::core::{ColonistId, Reason};
use crate::engine::world::SunriseWorld;
use crate::engine::state::State;
use crate::core::animals::Note;
use mod_api::*;

/// T1.
pub fn register(_r: &mut dyn Registrar) {
}

/// T1.
pub fn joined(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

/// T1.
pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

/// T1.
pub fn attempt(_w: &mut SunriseWorld<'_, '_>, _c: ColonistId, _animal: EntityRef, _item: &str) -> Result<bool, Reason> {
    Err(Reason::Refused("interactions unsupported".into()))
}

/// T1.
pub fn conversion(_host: &mut dyn ServerHost, _event: &mut LivingConversionPreEvent<'_>) -> Flow {
    Flow::Continue
}

/// T1.
pub fn baby(_host: &mut dyn ServerHost, _event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
    Flow::Continue
}

/// T1.
pub fn vanilla_tamed(_host: &mut dyn ServerHost, _event: &mut EntityTameEvent<'_>) {
}

/// T1.
pub fn despawn(_host: &dyn Host, _event: &mut MobDespawnEvent<'_>) {
}

/// T1.
pub fn force_tame(_host: &mut dyn ServerHost, _animal: EntityRef, _player: PlayerRef) -> bool {
    false
}

/// T1.
pub fn release(_host: &mut dyn ServerHost, _animal: EntityRef) -> bool {
    false
}

/// T1.
pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {
}
