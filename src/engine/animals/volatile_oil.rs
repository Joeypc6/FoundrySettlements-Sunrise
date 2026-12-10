//! Volatile oil: the item and its blast. Filled by F1.

use crate::core::animals::{Settings, volatile_oil::{self, Fuses, VOLATILE_OIL}};
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, atomic::{AtomicBool, AtomicU64, Ordering}};

static TRACKED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static EXPOSURE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static FUSES: Mutex<Option<Fuses>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(false);
static CONTAINER_SEQ: AtomicU64 = AtomicU64::new(1 << 32);

pub fn burned_stack(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], count: u32) {
    if !ENABLED.load(Ordering::Relaxed) { return; }
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let id = CONTAINER_SEQ.fetch_add(1, Ordering::Relaxed);
    if FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default).ignite(id, at, count, now, &Settings::default()) {
        level.play_sound(host, "minecraft:entity.tnt.primed", at, SoundSource::Blocks, 1.0, 1.0, None);
    }
}

pub fn joined(entity: EntityRef, kind: &str) {
    if kind == "minecraft:item" {
        let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        if !tracked.contains(&entity.id()) { tracked.push(entity.id()); }
    }
}

pub fn left(id: u32) {
    TRACKED.lock().unwrap_or_else(|e| e.into_inner()).retain(|&n| n != id);
}

fn count(host: &dyn Host, entity: EntityRef) -> Option<u32> {
    host.item_entity(entity)?.with_stack(host, |view| {
        let stack = view.project()?;
        (stack.item().id(host) == Some(VOLATILE_OIL)).then_some(stack.count())
    })?
}

/// F1.
pub fn register(_r: &mut dyn Registrar) {
}

/// F1.
pub fn detonate(host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
    if event.dimension != crate::engine::DIMENSION || !ENABLED.load(Ordering::Relaxed) { return; }
    event.entities.retain(|entity| {
        let oil = count(&*host, *entity).is_some_and(|n| (1..=64).contains(&n));
        if oil { EXPOSURE.lock().unwrap_or_else(|e| e.into_inner()).push(entity.id()); }
        !oil
    });
}

/// F1.
pub fn default_components(event: &mut ModifyDefaultComponentsEvent<'_>) {
    if event.item == crate::core::animals::volatile_oil::VOLATILE_OIL {
        event.components.insert("minecraft:cooking_fuel".into(), serde_json::json!({
            "burn_time": crate::core::animals::volatile_oil::burn_ticks(),
            "speed_multiplier": 1.0
        }));
    }
}

/// F1.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let rules = Settings::of(&state.rules);
    ENABLED.store(rules.volatile_oil_explodes, Ordering::Relaxed);
    let exposed: HashSet<_> = std::mem::take(&mut *EXPOSURE.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect();
    let tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for id in tracked.into_iter().chain(exposed.iter().copied()) {
        if !rules.volatile_oil_explodes { break; }
        let Some(entity) = host.entity(id) else { left(id); continue };
        if entity.level(&*host) != Some(level) { continue; }
        let Some(at) = entity.position(&*host) else { continue };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let block = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host));
        let burning = entity.is_on_fire(&*host) == Some(true) || matches!(block, Some("minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava"));
        if !burning && !exposed.contains(&id) { continue; }
        let Some(n) = count(&*host, entity).filter(|n| (1..=64).contains(n)) else { continue };
        let ignited = FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default)
            .consume_and_ignite(u64::from(id), at, n, now, &rules, || entity.discard(host));
        if ignited {
            left(id);
            level.play_sound(host, "minecraft:entity.tnt.primed", at, SoundSource::Blocks, 1.0, 1.0, None);
        }
    }
    let due = FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default).due(now);
    for (at, radius) in due.into_iter().filter(|_| rules.volatile_oil_explodes) {
        let _ = level.explode(host, None, at, radius / 2.0, true, ExplosionInteraction::Mob, ExplosionSettings::default());
    }
}

/// F1.
pub fn reset() {
    TRACKED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    EXPOSURE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *FUSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    ENABLED.store(false, Ordering::Relaxed);
}
