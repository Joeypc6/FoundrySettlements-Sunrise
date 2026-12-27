use crate::core::animals::Settings;
use crate::core::animals::tame::{self as core_tame, RevengeStep};
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Copy)]
struct RevengeState {
    target: u32,
    until: u64,
    next_step: u64,
}

static PENDING_HITS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static ACTIVE: Mutex<Option<HashMap<u32, RevengeState>>> = Mutex::new(None);

pub(crate) fn note_hit(victim: u32, attacker: u32) {
    let mut q = PENDING_HITS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 256 {
        q.push((victim, attacker));
    }
}

pub(crate) fn is_active(animal_id: u32) -> bool {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains_key(&animal_id))
}

pub(crate) fn trigger(host: &mut dyn ServerHost, animal: EntityRef, target: EntityRef, now: u64) {
    let state = RevengeState {
        target: target.id().get(),
        until: now.saturating_add(core_tame::REVENGE_TICKS),
        next_step: now.saturating_add(core_tame::REVENGE_STEP_TICKS),
    };
    {
        let mut guard = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_or_insert_with(HashMap::new).insert(animal.id().get(), state);
    }
    if let (Some(mob), Some(lt)) = (host.mob(animal), host.living(target)) {
        let aimed = mob.set_target(host, Some(lt)) || mob.set_brain_target(host, Some(lt));
        let _ = mob.set_aggressive(host, true);
        let moving = target.position(&*host).map(|tp| mob.move_to(host, tp, 1.25));
        log::info!("foundry: revenge of {} from tick {now}: aimed {aimed}, moving {moving:?}", animal.id().get());
    } else {
        log::info!("foundry: revenge of {} from tick {now}: no mob or no living target", animal.id().get());
    }
}

pub(super) fn clear(animal_id: u32) {
    if let Some(map) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        map.remove(&animal_id);
    }
}

fn end_revenge(host: &mut dyn ServerHost, animal: Option<EntityRef>) {
    if let Some(a) = animal {
        if let Some(mob) = host.mob(a) {
            let _ = mob.set_target(host, None);
            let _ = mob.set_brain_target(host, None);
            let _ = mob.set_aggressive(host, false);
        }
    }
}

pub fn damaged(_level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    if event.entity <= 0 || event.source.causing <= 0 || event.entity == event.source.causing {
        return;
    }
    if event.container.new_damage() <= 0.0 {
        return;
    }
    let victim = event.entity as u32;
    let flags = super::table::get(victim);
    if flags.tamed || flags.downed || flags.corpse {
        return;
    }
    note_hit(victim, event.source.causing as u32);
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    super::tame::level_tick(host, level, state, now);

    let settings = Settings::of(&state.rules);
    let hits = std::mem::take(&mut *PENDING_HITS.lock().unwrap_or_else(|e| e.into_inner()));
    if !settings.animals {
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }

    for (victim_id, attacker_id) in hits {
        let (Some(victim), Some(attacker)) = (host.entity(victim_id), host.entity(attacker_id)) else {
            continue;
        };
        if victim.is_alive(&*host) != Some(true) || attacker.is_alive(&*host) != Some(true) {
            continue;
        }
        let by_colonist = attacker
            .kind(&*host)
            .and_then(|k| k.id(&*host))
            .is_some_and(|k| k.as_str() == crate::engine::COLONIST);
        if !by_colonist {
            continue;
        }
        let flags = super::tame::live_flags(&*host, victim);
        if flags.tamed || flags.downed || flags.corpse {
            continue;
        }
        let Some(kind) = victim.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else {
            continue;
        };
        let Some(def) = super::def(&*host, &kind) else { continue };
        let rev_p = core_tame::revenge_harm_chance(&def, &settings);
        let roll = super::tame::next_roll(now ^ u64::from(victim_id) ^ (u64::from(attacker_id) << 16));
        if core_tame::roll_succeeds(rev_p, roll) {
            trigger(host, victim, attacker, now);
        }
    }

    let due: Vec<(u32, RevengeState)> = {
        let guard = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .map(|m| m.iter().filter(|(_, s)| now >= s.next_step).map(|(&id, &s)| (id, s)).collect())
            .unwrap_or_default()
    };
    if due.is_empty() {
        return;
    }

    let mut remove = Vec::new();
    let mut update = Vec::new();
    for (animal_id, mut st) in due {
        let animal = host.entity(animal_id);
        let target = host.entity(st.target);
        let (Some(animal), Some(target)) = (animal, target) else {
            log::info!("foundry: revenge of {animal_id} ends at tick {now}: the animal or its target is gone");
            end_revenge(host, animal);
            remove.push(animal_id);
            continue;
        };
        if animal.is_alive(&*host) != Some(true) || target.is_alive(&*host) != Some(true) {
            end_revenge(host, Some(animal));
            remove.push(animal_id);
            continue;
        }
        let flags = super::tame::live_flags(&*host, animal);
        if flags.tamed || flags.corpse {
            log::info!("foundry: revenge of {animal_id} ends at tick {now}: tamed {}, a body {}", flags.tamed, flags.corpse);
            end_revenge(host, Some(animal));
            remove.push(animal_id);
            continue;
        }
        let (Some(ap), Some(tp)) = (animal.position(&*host), target.position(&*host)) else {
            end_revenge(host, Some(animal));
            remove.push(animal_id);
            continue;
        };
        let d2 = (ap[0] - tp[0]).powi(2) + (ap[1] - tp[1]).powi(2) + (ap[2] - tp[2]).powi(2);
        let in_reach = host.living(animal).and_then(|l| l.in_melee_range(&*host, target)).unwrap_or(d2 <= 6.25);
        match core_tame::revenge_step(now, st.until, d2, in_reach, flags.downed) {
            RevengeStep::End => {
                log::info!("foundry: revenge of {animal_id} ends at tick {now}: until {}, distance² {d2:.1}, downed {}", st.until, flags.downed);
                end_revenge(host, Some(animal));
                remove.push(animal_id);
            }
            RevengeStep::Chase => {
                if let Some(mob) = host.mob(animal) {
                    if let Some(lt) = host.living(target) {
                        let _ = mob.set_target(host, Some(lt)) || mob.set_brain_target(host, Some(lt));
                    }
                    let _ = mob.move_to(host, tp, 1.25);
                }
                st.next_step = now.saturating_add(core_tame::REVENGE_STEP_TICKS);
                update.push((animal_id, st));
            }
            RevengeStep::Attack => {
                if let Some(mob) = host.mob(animal) {
                    let _ = mob.look_at(host, tp);
                    let _ = mob.move_to(host, tp, 1.25);
                    if let Some(lt) = host.living(target) {
                        let _ = mob.set_target(host, Some(lt)) || mob.set_brain_target(host, Some(lt));
                    }
                }
                let atk = host.living(animal).and_then(|l| l.attribute_value(&*host, "minecraft:attack_damage"));
                let dmg = core_tame::revenge_damage(atk);
                let _ = target.hurt(host, "minecraft:mob_attack", dmg, Some(animal), Some(animal));
                st.next_step = now.saturating_add(core_tame::REVENGE_STEP_TICKS);
                update.push((animal_id, st));
            }
        }
    }

    if !remove.is_empty() || !update.is_empty() {
        if let Some(map) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            for id in remove {
                map.remove(&id);
            }
            for (id, st) in update {
                if map.contains_key(&id) {
                    map.insert(id, st);
                }
            }
        }
    }
}

pub fn reset() {
    PENDING_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    super::tame::reset();
}
