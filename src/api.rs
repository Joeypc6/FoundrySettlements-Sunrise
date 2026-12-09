//! What other mods may ask about an animal or creature. None of these locks the colony state.

use mod_api::*;

use crate::core::animals::{TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
pub use crate::core::health::Stage;

/// Max hit points of one body part of an entity type (`"minecraft:cow"`, `"head"`).
pub fn part_hp(host: &dyn Host, entity: &str, part: &str, stage: Stage) -> Option<f32> {
    crate::engine::health::part_hp(host, entity, part, stage)
}

/// Body size of an entity type, a human being 1.
pub fn body_size(host: &dyn Host, entity: &str, stage: Stage) -> Option<f32> {
    crate::engine::health::body_size(host, entity, stage)
}

/// Corpse hit points of an entity type, derived from its body plan and health scale.
pub fn corpse_hp(host: &dyn Host, entity: &str, stage: Stage) -> Option<f32> {
    crate::engine::health::corpse_hp(host, entity, stage)
}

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
