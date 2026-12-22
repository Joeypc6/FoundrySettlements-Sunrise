//! A wolf given to a colony loses its vanilla owner, so vanilla would treat it as wild again (spec 4.3).

use crate::core::animals::{Flags, Owner};
use mod_api::*;

const TAG: &str = "foundry.given_wolf";
const WOLF: &str = "minecraft:wolf";
const MAX_HEALTH: &str = "minecraft:max_health";
const TAME_HEALTH: f32 = 40.0;
const WILD_HEALTH: f32 = 8.0;

fn set_max(host: &mut dyn ServerHost, entity: EntityRef, max: f32, health: Option<f32>) {
    let Some(living) = host.living(entity) else {
        return;
    };
    let _ = living.set_attribute_base(host, MAX_HEALTH, f64::from(max));
    if let Some(health) = health {
        let _ = living.set_health(host, health.min(max));
    }
}

/// The health to carry over the owner reset; `None` unless this is a vanilla-tamed wolf.
pub(super) fn pet_health(host: &mut dyn ServerHost, entity: EntityRef) -> Option<f32> {
    if crate::engine::kind_of(&*host, entity) != WOLF {
        return None;
    }
    let living = host.living(entity)?;
    (living.is_tamed(&*host) == Some(true))
        .then(|| living.health(&*host))
        .flatten()
}

pub(super) fn keep(host: &mut dyn ServerHost, entity: EntityRef, health: f32) {
    let _ = entity.add_tag(host, TAG);
    set_max(host, entity, TAME_HEALTH, Some(health));
}

/// Vanilla re-applies the wild wolf's health on every load.
pub(super) fn joined(host: &mut dyn ServerHost, entity: EntityRef) {
    if entity.tags(&*host).is_some_and(|t| t.contains(TAG)) {
        set_max(host, entity, TAME_HEALTH, None);
    }
}

pub(super) fn released(host: &mut dyn ServerHost, entity: EntityRef) {
    if !entity.tags(&*host).is_some_and(|t| t.contains(TAG)) {
        return;
    }
    let _ = entity.remove_tag(host, TAG);
    let health = host.living(entity).and_then(|l| l.health(&*host));
    set_max(host, entity, WILD_HEALTH, health);
}

fn colony_owned(flags: Flags) -> bool {
    flags.tamed && matches!(flags.owner, Some(Owner::Colony(_)))
}

fn taming_item(kind: &str, item: &str) -> bool {
    match kind {
        WOLF => item == "minecraft:bone",
        "minecraft:cat" => matches!(item, "minecraft:cod" | "minecraft:salmon"),
        "minecraft:parrot" => item.ends_with("_seeds"),
        _ => false,
    }
}

/// A colony pet has no vanilla owner, which must not let a player tame it away again.
pub(super) fn vetoes_retame(flags: Flags, vanilla_tamed: bool, kind: &str, item: &str) -> bool {
    colony_owned(flags) && !vanilla_tamed && taming_item(kind, item)
}

fn prey(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:sheep" | "minecraft:rabbit" | "minecraft:fox" | "minecraft:turtle"
    )
}

/// A colony wolf without a vanilla owner still carries the wild wolf's hunting goal.
pub(super) fn blocks_hunt(
    host: &dyn Host,
    flags: Flags,
    wolf: EntityRef,
    target: EntityRef,
) -> bool {
    colony_owned(flags)
        && crate::engine::kind_of(host, wolf) == WOLF
        && host.living(wolf).and_then(|l| l.is_tamed(host)) != Some(true)
        && prey(&crate::engine::kind_of(host, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(owner: Owner) -> Flags {
        Flags {
            tamed: true,
            owner: Some(owner),
            ..Default::default()
        }
    }

    #[test]
    fn only_colony_pets_without_a_vanilla_owner_refuse_their_taming_item() {
        let colony = flags(Owner::Colony(1));
        assert!(vetoes_retame(colony, false, WOLF, "minecraft:bone"));
        assert!(vetoes_retame(
            colony,
            false,
            "minecraft:cat",
            "minecraft:salmon"
        ));
        assert!(vetoes_retame(
            colony,
            false,
            "minecraft:parrot",
            "minecraft:wheat_seeds"
        ));
        assert!(!vetoes_retame(colony, false, WOLF, "minecraft:beef"));
        assert!(!vetoes_retame(colony, true, WOLF, "minecraft:bone"));
        assert!(!vetoes_retame(
            flags(Owner::Player(7)),
            false,
            WOLF,
            "minecraft:bone"
        ));
        assert!(!vetoes_retame(
            Flags::default(),
            false,
            WOLF,
            "minecraft:bone"
        ));
    }

    #[test]
    fn prey_is_what_a_wild_wolf_hunts() {
        assert!(prey("minecraft:sheep") && prey("minecraft:rabbit"));
        assert!(!prey("minecraft:skeleton") && !prey("minecraft:zombie"));
    }
}
