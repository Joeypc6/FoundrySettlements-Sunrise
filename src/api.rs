//! What other mods may ask about an animal. None of these locks the colony state.

use mod_api::*;

use crate::core::animals::{TAG_CORPSE, TAG_DOWNED, TAG_TAMED};

fn tagged(host: &dyn Host, entity: EntityRef, tag: &str) -> bool {
    entity.tags(host).is_some_and(|t| t.contains(tag))
}

/// Tamed by a colony or a player, vanilla's own taming included; a body is not.
pub fn is_tamed(host: &dyn Host, entity: EntityRef) -> bool {
    if tagged(host, entity, TAG_CORPSE) {
        return false;
    }
    tagged(host, entity, TAG_TAMED) || host.living(entity).and_then(|l| l.is_tamed(host)) == Some(true)
}

/// Knocked out.
pub fn is_downed_animal(host: &dyn Host, entity: EntityRef) -> bool {
    tagged(host, entity, TAG_DOWNED)
}

/// A body.
pub fn is_animal_corpse(host: &dyn Host, entity: EntityRef) -> bool {
    tagged(host, entity, TAG_CORPSE)
}
