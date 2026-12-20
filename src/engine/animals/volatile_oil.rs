//! Volatile oil: the item and its blast. Filled by F1.

use crate::core::animals::{Settings, volatile_oil::{Fuses, OilItems, Puddles, Source, VOLATILE_OIL, blast_plan, fire_allowed, is_fuel_puddle, may_burn, thrower_uuid}};
use crate::core::permissions::op_bypasses;
use crate::core::claims::Claim;
use crate::core::{filth, fire::{Cause, MIN_SIZE}};
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, atomic::{AtomicBool, AtomicU64, Ordering}};

const CLASSIFY_PER_TICK: usize = 64;
static ITEMS: Mutex<Option<OilItems>> = Mutex::new(None);
static EXPOSURE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static FUSES: Mutex<Option<Fuses>> = Mutex::new(None);
static PUDDLES: Mutex<Option<Puddles>> = Mutex::new(None);
/// The claims a refused blast must spare, held only while that blast runs.
static SHIELD: Mutex<Option<(Vec<Claim>, Source, bool)>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(false);
static CONTAINER_SEQ: AtomicU64 = AtomicU64::new(1 << 32);

pub fn burned_stack(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], count: u32) {
    if !ENABLED.load(Ordering::Relaxed) { return; }
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let id = CONTAINER_SEQ.fetch_add(1, Ordering::Relaxed);
    if FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default).ignite(id, at, count, now, &Settings::default(), Source::Stored(pos)) {
        level.play_sound(host, "minecraft:entity.tnt.primed", at, SoundSource::Blocks, 1.0, 1.0, None);
    }
}

pub fn joined(entity: EntityRef, kind: &str) {
    if kind == "minecraft:item" {
        ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(OilItems::default).joined(entity.id().get());
    }
}

pub fn left(id: u32) {
    ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(OilItems::default).left(id);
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
    if event.dimension != crate::engine::DIMENSION { return; }
    let shield = SHIELD.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((claims, source, bypass)) = shield {
        event.entities.retain(|entity| {
            entity.position(&*host).is_none_or(|p| may_burn(&claims, source, p.map(|v| v.floor() as i32), bypass))
        });
    }
    if !ENABLED.load(Ordering::Relaxed) { return; }
    event.entities.retain(|entity| {
        let oil = count(&*host, *entity).is_some_and(|n| (1..=64).contains(&n));
        if oil { EXPOSURE.lock().unwrap_or_else(|e| e.into_inner()).push(entity.id().get()); }
        !oil
    });
}

/// F1.
pub fn default_components(event: &mut ModifyDefaultComponentsEvent<'_>) {
    if event.item == crate::core::animals::volatile_oil::VOLATILE_OIL {
        event.components.insert("minecraft:cooking_fuel".into(), mod_api::serde_json::json!({
            "burn_time": crate::core::animals::volatile_oil::burn_ticks(),
            "speed_multiplier": 1.0
        }));
    }
}

/// F1.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let rules = Settings::of(&state.rules);
    ENABLED.store(rules.volatile_oil_explodes, Ordering::Relaxed);
    let candidates = ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(OilItems::default).classify_batch(CLASSIFY_PER_TICK);
    for id in candidates {
        let oil = host.entity(id).filter(|entity| entity.level(&*host) == Some(level))
            .and_then(|entity| count(&*host, entity)).is_some_and(|n| (1..=64).contains(&n));
        ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(OilItems::default).classified(id, oil);
    }
    let exposed: HashSet<_> = std::mem::take(&mut *EXPOSURE.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect();
    let tracked = ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(OilItems::default).tracked();
    let candidates: HashSet<_> = tracked.into_iter().chain(exposed.iter().copied()).collect();
    for id in candidates {
        if !rules.volatile_oil_explodes { break; }
        let Some(entity) = host.entity(id) else { left(id); continue };
        if entity.level(&*host) != Some(level) { left(id); continue; }
        let Some(n) = count(&*host, entity).filter(|n| (1..=64).contains(n)) else { left(id); continue };
        let Some(at) = entity.position(&*host) else { continue };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let block = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host));
        let burning = entity.is_on_fire(&*host) == Some(true) || matches!(block, Some("minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava"));
        if !burning && !exposed.contains(&id) { continue; }
        let reserved = FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default).reserve(u64::from(id), n, &rules);
        if !reserved { continue; }
        let source = Source::Thrown(thrower(host, entity));
        let removed = entity.discard(host);
        let ignited = FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default)
            .finish(u64::from(id), at, n, now, &rules, removed, source);
        if ignited {
            left(id);
            level.play_sound(host, "minecraft:entity.tnt.primed", at, SoundSource::Blocks, 1.0, 1.0, None);
        }
    }
    let due = FUSES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Fuses::default).due(now);
    let claims: Vec<Claim> = if due.is_empty() { Vec::new() } else { state.camps.iter().map(Claim::of).collect() };
    let burns = !due.is_empty() && fire_setting(&*host, state.rules.fire_spread);
    for (at, radius, source) in due.into_iter().filter(|_| rules.volatile_oil_explodes) {
        let bypass = matches!(source, Source::Thrown(Some(p)) if bypasses(&*host, p, state.rules.op_bypass_level));
        let plan = blast_plan(&claims, source, at, radius, bypass, burns);
        let interaction = if plan.allowed { ExplosionInteraction::Mob } else { ExplosionInteraction::None };
        let shield = (!plan.allowed).then(|| (claims.clone(), source, bypass));
        let _ = shielded(shield, || level.explode(host, None, at, radius / 2.0, plan.fire, interaction, ExplosionSettings::default()));
        spill(state, plan.puddles.into_iter(), now);
    }
    light_puddles(host, level, state, now);
}

/// Runs a blast while `shield`'s protected claims keep the entities standing in them.
pub(super) fn shielded<R>(shield: Option<(Vec<Claim>, Source, bool)>, blast: impl FnOnce() -> R) -> R {
    *SHIELD.lock().unwrap_or_else(|e| e.into_inner()) = shield;
    let out = blast();
    *SHIELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
    out
}

/// The op bypass with the colony's level passed in: the tick already holds the state.
pub(super) fn bypasses(host: &dyn ServerHost, player: u128, op_level: i32) -> bool {
    let Some(p) = host.player(player) else { return false };
    op_bypasses(i32::from(p.permission_level(host).unwrap_or(0)), op_level, p.game_mode(host) == Some(GameMode::Creative))
}

fn thrower(host: &mut dyn ServerHost, item: EntityRef) -> Option<u128> {
    match item.nbt(host)?.get(&JavaString::from("Thrower")) {
        Some(Tag::IntArray(ints)) => thrower_uuid(ints),
        _ => None,
    }
}

pub(super) fn fire_setting(host: &dyn ServerHost, fire_spread: bool) -> bool {
    let griefing = host.game_rule("minecraft:mob_griefing");
    fire_rules(griefing, host.game_rule("minecraft:fire_spread_radius_around_player"), fire_spread)
}

/// The two world rules as the game answered them; an unreadable one is vanilla's default.
fn fire_rules<E>(griefing: Result<GameRuleValue, E>, radius: Result<GameRuleValue, E>, fire_spread: bool) -> bool {
    let radius = match radius {
        Ok(GameRuleValue::Int(n)) => n,
        _ => -1,
    };
    fire_allowed(!matches!(griefing, Ok(GameRuleValue::Bool(false))), radius, fire_spread)
}

/// The blast's fuel, on colony land only: that is where Foundry's filth and fire live.
fn spill(state: &mut State, cells: impl Iterator<Item = [i32; 3]>, now: u64) {
    let mut puddles = PUDDLES.lock().unwrap_or_else(|e| e.into_inner());
    for cell in cells {
        if state.camps.iter_mut().any(|camp| camp.defer_filth(cell, filth::Kind::Fuel, 1)) {
            puddles.get_or_insert_with(Puddles::default).add(cell, now);
            state.dirty = true;
        }
    }
}

fn light_puddles(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let Some(mut puddles) = PUDDLES.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    puddles.step(now, |cell| {
        let found = level.block_state(&*host, cell).and_then(|s| {
            let id = s.block().id(&*host)?;
            crate::engine::filth::read(&*host, s, id)
        });
        is_fuel_puddle(found) && crate::engine::fire::ignite_in_colony(host, level, state, cell, MIN_SIZE, Cause::Spark)
    });
    *PUDDLES.lock().unwrap_or_else(|e| e.into_inner()) = Some(puddles);
}

/// F1.
pub fn reset() {
    *PUDDLES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SHIELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ITEMS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    EXPOSURE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *FUSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    ENABLED.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::FakeHost;

    #[test]
    fn each_world_rule_is_read_from_the_games_answer() {
        let rules = |griefing: bool, radius: i32, spread: bool| {
            fire_rules::<()>(Ok(GameRuleValue::Bool(griefing)), Ok(GameRuleValue::Int(radius)), spread)
        };
        assert!(rules(true, 128, true) && rules(true, -1, true));
        assert!(!rules(false, 128, true));
        assert!(!rules(true, 0, true));
        assert!(!rules(true, 128, false));
        assert!(fire_rules(Err(()), Err(()), true));
    }

    #[test]
    fn only_a_creative_operator_at_the_colony_level_bypasses_while_the_state_is_held() {
        let mut host = FakeHost::new();
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let player = host.players.join(7, 1, level);
        player.permission_level = 2;
        player.set_game_mode(GameMode::Creative);
        crate::engine::state::with_state(|_| {
            assert!(bypasses(&host, 7, 2));
            assert!(!bypasses(&host, 7, 3));
            assert!(!bypasses(&host, 8, 2));
        });
        host.players.get_mut(7).unwrap().set_game_mode(GameMode::Survival);
        assert!(!bypasses(&host, 7, 2));
    }
}
