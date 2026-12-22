//! Armour durability for colonists: vanilla mobs never wear their armour, so `living_damage_pre` queues each hit and the level tick wears it.

use std::sync::Mutex;

use mod_api::{EquipmentSlot, LevelRef, Reduction, ServerHost};

const SLOTS: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
const CAP: usize = 256;

#[derive(Clone, Debug, PartialEq)]
struct Hit {
    victim: u32,
    damage_type: String,
    damage: f32,
}

static QUEUE: Mutex<Vec<Hit>> = Mutex::new(Vec::new());

fn queue() -> std::sync::MutexGuard<'static, Vec<Hit>> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The hit before armour: `damage_pre`'s amount with the armour, enchantment and effect cuts added back.
fn before_armour(left: f32, cuts: [f32; 3]) -> f32 {
    left + cuts.iter().sum::<f32>()
}

fn push(hits: &mut Vec<Hit>, hit: Hit) {
    if hit.damage.is_finite() && hit.damage > 0.0 && hits.len() < CAP {
        hits.push(hit);
    }
}

/// Call before any `set_new_damage`: a dodged or softened hit has still struck the armour.
pub fn note(entity: i32, damage_type: &str, container: &mod_api::DamageContainer<'_>) {
    let Ok(victim) = u32::try_from(entity) else { return };
    let cuts = [Reduction::Armor, Reduction::Enchantments, Reduction::MobEffects].map(|r| container.reduction(r));
    push(&mut queue(), Hit { victim, damage_type: damage_type.to_owned(), damage: before_armour(container.new_damage(), cuts) });
}

/// Removes the hits `wear` takes; it answers false for a victim of another level.
fn drain(hits: &mut Vec<Hit>, mut wear: impl FnMut(&Hit) -> bool) {
    hits.retain(|hit| !wear(hit));
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mut hits = std::mem::take(&mut *queue());
    drain(&mut hits, |hit| {
        let Some(entity) = host.entity(hit.victim) else { return true };
        if entity.level(&*host) != Some(level) {
            return false;
        }
        if let Some(living) = host.living(entity) {
            living.hurt_armor(host, &hit.damage_type, hit.damage, &SLOTS);
        }
        true
    });
    queue().append(&mut hits);
}

pub fn reset() {
    queue().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(victim: u32, damage: f32) -> Hit {
        Hit { victim, damage_type: "minecraft:mob_attack".into(), damage }
    }

    #[test]
    fn wear_uses_the_hit_before_armour() {
        assert_eq!(before_armour(2.0, [5.0, 2.0, 1.0]), 10.0);
    }

    #[test]
    fn only_real_hits_queue_up_to_the_cap() {
        let mut hits = Vec::new();
        for damage in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            push(&mut hits, hit(1, damage));
        }
        assert!(hits.is_empty());
        for _ in 0..CAP + 1 {
            push(&mut hits, hit(1, 4.0));
        }
        assert_eq!(hits.len(), CAP);
    }

    #[test]
    fn each_hit_wears_once_and_other_levels_wait() {
        let mut hits = vec![hit(1, 4.0), hit(2, 8.0), hit(1, 6.0)];
        let mut worn = Vec::new();
        drain(&mut hits, |h| {
            let here = h.victim == 1;
            if here {
                worn.push(h.damage);
            }
            here
        });
        assert_eq!(worn, [4.0, 6.0]);
        assert_eq!(hits, [hit(2, 8.0)]);
    }
}
