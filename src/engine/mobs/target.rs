use crate::core::animals::mobrules::Behaviour;
use crate::core::mobs::traits::{entity_behaviour, should_drive_target, valid_driver_target};
use crate::engine::animals::{self, table};
use crate::engine::state::State;
use mod_api::*;

const DRIVER_EVERY: u64 = 10;
const SEARCH_RADIUS: f64 = 24.0;

// Brain species (hoglin, piglin, brute) ignore set_target and need set_brain_target.
pub fn drive_target(host: &mut dyn ServerHost, entity: EntityRef, target: LivingRef) -> bool {
    let Some(mob) = host.mob(entity) else {
        return false;
    };
    let set = mob.set_target(host, Some(target)) || mob.set_brain_target(host, Some(target));
    if set {
        let _ = mob.set_aggressive(host, true);
    }
    set
}

pub fn clear_target(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
        let _ = mob.set_aggressive(host, false);
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % DRIVER_EVERY != 0 {
        return;
    }
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    for id in table::active_target_ids() {
        let Some(entity) = host.entity(id) else {
            continue;
        };
        if entity.is_alive(&*host) != Some(true) || entity.level(&*host) != Some(level) {
            continue;
        }
        let flags = table::get(id);
        // Hive insects have their own 10-tick defence driver in engine::infest::insects.
        if flags.hive && !flags.mad {
            continue;
        }
        let kind = crate::engine::kind_of(&*host, entity);
        let tags: Vec<String> = entity.tags(&*host).map(|t| t.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default();
        let data_rule = animals::mob_rule(&*host, &kind);
        let saved_rule = state.rules.mobs.get(&kind);
        let behav = entity_behaviour(data_rule.as_ref(), saved_rule, &tags);
        if peaceful || !should_drive_target(flags, behav) {
            if behav == Behaviour::Harmless || peaceful {
                clear_target(host, entity);
            }
            continue;
        }
        let Some(pos) = entity.position(&*host) else {
            continue;
        };
        let min = [pos[0] - SEARCH_RADIUS, pos[1] - 8.0, pos[2] - SEARCH_RADIUS];
        let max = [pos[0] + SEARCH_RADIUS, pos[1] + 8.0, pos[2] + SEARCH_RADIUS];
        let mut best: Option<(f64, EntityRef)> = None;
        let _ = level.visit_entities_in(&*host, min, max, &mut |other| {
            if other.id().get() != id && other.is_alive(&*host) == Some(true) && host.living(other).is_some() {
                let other_kind = crate::engine::kind_of(&*host, other);
                let other_flags = table::get(other.id().get());
                if valid_driver_target(flags, &kind, other_flags, &other_kind) {
                    if let Some(op) = other.position(&*host) {
                        let d2 = (op[0] - pos[0]).powi(2) + (op[1] - pos[1]).powi(2) + (op[2] - pos[2]).powi(2);
                        if d2 <= SEARCH_RADIUS * SEARCH_RADIUS && best.is_none_or(|(b, _)| d2 < b) {
                            best = Some((d2, other));
                        }
                    }
                }
            }
            std::ops::ControlFlow::Continue(())
        });
        if let Some((_, target_entity)) = best {
            if let Some(target) = host.living(target_entity) {
                drive_target(host, entity, target);
                if flags.mad
                    && host.living(entity).and_then(|l| l.attribute_value(&*host, "minecraft:attack_damage")).is_none()
                    && !crate::engine::animals::revenge::is_active(id)
                {
                    crate::engine::animals::revenge::trigger(host, entity, target_entity, now);
                }
            }
        }
    }
}
