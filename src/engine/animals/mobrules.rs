//! Per-mob behaviour and spawn switches (spec 9A). M1.

use crate::core::animals::mobrules::{self as core, Behaviour, MobRule, PROVOKE_RANGE, Provoked, Reason};
use crate::engine::state::State;
use mod_api::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock};

#[derive(Default)]
struct Cache {
    kinds: HashMap<EntityTypeKey, String>,
    data: HashMap<String, Option<MobRule>>,
    tags: HashMap<u32, (bool, bool)>,
    tracked: HashSet<u32>,
}

static SAVED: RwLock<Option<Arc<BTreeMap<String, MobRule>>>> = RwLock::new(None);
static PROVOKED: RwLock<Option<Provoked>> = RwLock::new(None);
static CACHE: RwLock<Option<Cache>> = RwLock::new(None);

fn empty_saved() -> Arc<BTreeMap<String, MobRule>> {
    Arc::new(BTreeMap::new())
}

fn saved_snapshot() -> Arc<BTreeMap<String, MobRule>> {
    SAVED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .cloned()
        .unwrap_or_else(empty_saved)
}

pub(crate) fn publish(mobs: &BTreeMap<String, MobRule>) {
    {
        let read = SAVED.read().unwrap_or_else(|e| e.into_inner());
        if read.as_deref() == Some(mobs) {
            return;
        }
    }
    *SAVED.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(mobs.clone()));
}

pub(crate) fn reason_of(reason: SpawnReason) -> Reason {
    match reason {
        SpawnReason::Natural => Reason::Natural,
        SpawnReason::ChunkGeneration => Reason::ChunkGeneration,
        SpawnReason::Spawner => Reason::Spawner,
        SpawnReason::TrialSpawner => Reason::TrialSpawner,
        SpawnReason::Reinforcement => Reason::Reinforcement,
        SpawnReason::Patrol => Reason::Patrol,
        SpawnReason::Structure => Reason::Structure,
        SpawnReason::Event => Reason::Event,
        SpawnReason::MobSummoned => Reason::MobSummoned,
        SpawnReason::Triggered => Reason::Triggered,
        SpawnReason::Jockey => Reason::Jockey,
        _ => Reason::Other,
    }
}

fn read_tags(host: &dyn Host, entity: EntityRef) -> (bool, bool) {
    entity
        .tags(host)
        .map(|tags| (tags.contains(core::TAG_HOSTILE), tags.contains(core::TAG_NEUTRAL)))
        .unwrap_or((false, false))
}

fn cached_kind(key: EntityTypeKey) -> Option<String> {
    CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|c| c.kinds.get(&key).cloned())
}

fn cached_data(kind: &str) -> Option<MobRule> {
    CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|c| c.data.get(kind).cloned().flatten())
}

fn cached_tags(entity: u32) -> (bool, bool) {
    CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|c| c.tags.get(&entity).copied())
        .unwrap_or((false, false))
}

fn provoked_allows(mob: i32, target: i32, now: u64) -> bool {
    PROVOKED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|p| p.allows(mob, target, now))
}

fn provoked_latest(mob: i32, now: u64) -> Option<i32> {
    PROVOKED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|p| p.latest_attacker(mob, now))
}

fn provoked_hit(mob: i32, attacker: i32, now: u64) {
    PROVOKED
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Provoked::default)
        .hit(mob, attacker, now);
}

fn provoke(mob: i32, attacker: i32) {
    provoked_hit(mob, attacker, crate::engine::damage::now());
}

fn provoked_forget(entity: i32) {
    if let Some(p) = PROVOKED.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.forget(entity);
    }
}

fn clear_target(host: &mut dyn ServerHost, mob: MobRef) {
    let _ = mob.set_target(host, None);
    let _ = mob.set_brain_target(host, None);
}

fn living_attackable(host: &mut dyn ServerHost, id: u32) -> Option<LivingRef> {
    let entity = host.entity(id)?;
    if !entity.is_alive(&*host).unwrap_or(false) {
        return None;
    }
    if let Some(player) = entity.uuid(host).and_then(|u| host.player(u)) {
        if player.is_creative(&*host).unwrap_or(false) || player.is_spectator(&*host).unwrap_or(false) {
            return None;
        }
    }
    host.living(entity)
}

fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if core::is_refused(kind) {
        return;
    }
    let key = entity.kind(&*host);
    let rule = super::mob_rule(&*host, kind);
    let tags = read_tags(&*host, entity);
    let is_mob = host.mob(entity).is_some();
    let id = entity.id().get();

    let mut guard = CACHE.write().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(Cache::default);
    if let Some(k) = key {
        cache.kinds.entry(k).or_insert_with(|| kind.to_owned());
    }
    cache.data.insert(kind.to_owned(), rule);
    if tags.0 || tags.1 {
        cache.tags.insert(id, tags);
    } else {
        cache.tags.remove(&id);
    }
    if is_mob {
        cache.tracked.insert(id);
    }
}

pub fn finalize(host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    if core::is_refused(event.kind) {
        return Flow::Continue;
    }
    let data = super::mob_rule(host, event.kind);
    let saved = saved_snapshot();
    if core::spawn_blocked(data.as_ref(), saved.get(event.kind), reason_of(event.reason)) {
        event.spawn_cancelled = true;
    }
    Flow::Continue
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if core::is_refused(event.kind) {
        return;
    }
    let data = super::mob_rule(host, event.kind);
    let saved = saved_snapshot();
    if core::spawn_blocked(data.as_ref(), saved.get(event.kind), reason_of(event.reason)) {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn potential(host: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) -> Flow {
    let saved = saved_snapshot();
    event.entries.retain(|entry| {
        core::is_refused(&entry.entity)
            || !core::spawn_blocked(super::mob_rule(host, &entry.entity).as_ref(), saved.get(&entry.entity), Reason::Natural)
    });
    Flow::Continue
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let Some(target) = *event.new_target else {
        return Flow::Continue;
    };
    let mob_entity = event.mob.entity();
    let mob_id = mob_entity.id().get();
    if super::table::get(mob_id).tamed {
        return Flow::Continue;
    }
    let Some(key) = mob_entity.kind(host) else {
        return Flow::Continue;
    };
    let Some(kind_name) = key.id(host) else {
        return Flow::Continue;
    };
    let kind = kind_name.as_str();
    if core::is_refused(kind) {
        return Flow::Continue;
    }
    let data = super::mob_rule(host, kind);
    let tags = read_tags(host, mob_entity);
    {
        let mut guard = CACHE.write().unwrap_or_else(|e| e.into_inner());
        let cache = guard.get_or_insert_with(Cache::default);
        cache.kinds.entry(key).or_insert_with(|| kind.to_owned());
        cache.data.insert(kind.to_owned(), data.clone());
        if tags.0 || tags.1 {
            cache.tags.insert(mob_id, tags);
        } else {
            cache.tags.remove(&mob_id);
        }
        cache.tracked.insert(mob_id);
    }
    let saved = saved_snapshot();
    let eff = core::entity_behaviour(core::behaviour(data.as_ref(), saved.get(kind)), tags.0, tags.1);
    match eff {
        Behaviour::Vanilla => Flow::Continue,
        Behaviour::Harmless => {
            *event.new_target = None;
            Flow::Continue
        }
        Behaviour::Neutral => {
            let now = crate::engine::damage::now();
            if !provoked_allows(mob_id as i32, target.entity().id().get() as i32, now) {
                *event.new_target = None;
            }
            Flow::Continue
        }
    }
}

pub fn incoming(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let saved = saved_snapshot();
    if let Some(causing) = level.causing() {
        if let Some(attacker_kind) = causing.kind().and_then(cached_kind) {
            if !core::is_refused(&attacker_kind) {
                let attacker_data = cached_data(&attacker_kind);
                if core::blocks_damage(core::behaviour(attacker_data.as_ref(), saved.get(&attacker_kind))) {
                    return Flow::Cancel;
                }
            }
        }
    }

    if event.entity > 0 && event.source.causing > 0 && event.entity != event.source.causing && !core::is_refused(event.kind) {
        let flags = super::table::get(event.entity as u32);
        if flags.tamed || flags.downed || flags.corpse {
            provoked_forget(event.entity);
        } else if let Some(causing) = level.causing() {
            let same_key = causing
                .kind()
                .zip(level.victim().and_then(|v| v.kind()))
                .is_some_and(|(a, b)| a == b);
            let same_str = causing
                .kind()
                .and_then(cached_kind)
                .is_some_and(|k| core::same_kind_ignored(event.kind, &k));
            if !same_key && !same_str {
                let victim_data = cached_data(event.kind);
                let (tag_hostile, tag_neutral) = cached_tags(event.entity as u32);
                let eff = core::entity_behaviour(core::behaviour(victim_data.as_ref(), saved.get(event.kind)), tag_hostile, tag_neutral);
                if eff == Behaviour::Neutral {
                    provoke(event.entity, event.source.causing);
                }
            }
        }
    }
    Flow::Continue
}

pub fn damaged(_level: &mut dyn HitHost, _event: &mut LivingDamagePostEvent<'_>) {}

fn refresh_data_cache(host: &dyn Host) {
    let keys: Vec<String> = CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.data.keys().cloned().collect())
        .unwrap_or_default();
    if keys.is_empty() {
        return;
    }
    let refreshed: Vec<(String, Option<MobRule>)> = keys.into_iter().map(|k| {
        let rule = super::mob_rule(host, &k);
        (k, rule)
    }).collect();
    if let Some(cache) = CACHE.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        for (k, rule) in refreshed {
            cache.data.insert(k, rule);
        }
    }
}

fn tick_driver(host: &mut dyn ServerHost, now: u64) {
    let saved = saved_snapshot();
    let pairs: Vec<(i32, i32)> = PROVOKED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|p| p.0.iter().flat_map(|(&m, list)| list.iter().map(move |&(a, _)| (m, a))).collect())
        .unwrap_or_default();

    let max_sq = PROVOKE_RANGE * PROVOKE_RANGE;
    let mut keep_pairs: HashSet<(i32, i32)> = HashSet::new();
    for (mob_id, attacker_id) in pairs {
        let Some(m_u32) = u32::try_from(mob_id).ok() else { continue };
        let Some(a_u32) = u32::try_from(attacker_id).ok() else { continue };
        let flags = super::table::get(m_u32);
        if flags.tamed || flags.downed || flags.corpse {
            continue;
        }
        let Some(mob_ent) = host.entity(m_u32) else { continue };
        let Some(att_ent) = host.entity(a_u32) else { continue };
        if !mob_ent.is_alive(&*host).unwrap_or(false) || !att_ent.is_alive(&*host).unwrap_or(false) {
            continue;
        }
        let (Some(mp), Some(ap)) = (mob_ent.position(&*host), att_ent.position(&*host)) else { continue };
        if dist_sq(mp, ap) <= max_sq {
            keep_pairs.insert((mob_id, attacker_id));
        }
    }

    let expired: HashSet<i32> = PROVOKED
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .map(|p| p.expire(now, |m, a| keep_pairs.contains(&(m, a))).into_iter().collect())
        .unwrap_or_default();

    let tracked: Vec<u32> = CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.tracked.iter().copied().collect())
        .unwrap_or_default();

    let mut gone: Vec<u32> = Vec::new();
    let mut tag_updates: Vec<(u32, (bool, bool))> = Vec::new();

    for id in tracked {
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if !entity.is_alive(&*host).unwrap_or(false) {
            gone.push(id);
            continue;
        }
        let Some(mob) = host.mob(entity) else {
            gone.push(id);
            continue;
        };
        let Some(kind_name) = entity.kind(&*host).and_then(|k| k.id(&*host)) else {
            continue;
        };
        let kind = kind_name.as_str();
        if core::is_refused(kind) {
            gone.push(id);
            continue;
        }
        let tags = read_tags(&*host, entity);
        tag_updates.push((id, tags));
        let data = super::mob_rule(&*host, kind);
        let eff = core::entity_behaviour(core::behaviour(data.as_ref(), saved.get(kind)), tags.0, tags.1);
        let flags = super::table::get(id);
        match eff {
            Behaviour::Vanilla => {}
            Behaviour::Harmless => {
                if mob.target(&*host).is_some() || expired.contains(&(id as i32)) {
                    clear_target(host, mob);
                }
            }
            Behaviour::Neutral => {
                if flags.tamed || flags.downed || flags.corpse {
                    provoked_forget(id as i32);
                    continue;
                }
                match mob.target(&*host) {
                    Some(target) => {
                        if !provoked_allows(id as i32, target.entity().id().get() as i32, now) {
                            clear_target(host, mob);
                        }
                    }
                    None => {
                        if expired.contains(&(id as i32)) {
                            clear_target(host, mob);
                        }
                        if let Some(attacker_id) = provoked_latest(id as i32, now) {
                            if let Ok(a_u32) = u32::try_from(attacker_id) {
                                if let Some(attacker_living) = living_attackable(host, a_u32) {
                                    if !mob.set_target(host, Some(attacker_living)) {
                                        let _ = mob.set_brain_target(host, Some(attacker_living));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if !gone.is_empty() || !tag_updates.is_empty() {
        if let Some(cache) = CACHE.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
            for (id, tags) in tag_updates {
                if tags.0 || tags.1 {
                    cache.tags.insert(id, tags);
                } else {
                    cache.tags.remove(&id);
                }
            }
            for &id in &gone {
                cache.tracked.remove(&id);
                cache.tags.remove(&id);
            }
        }
        for id in gone {
            provoked_forget(id as i32);
        }
    }
}

pub fn level_tick(host: &mut dyn ServerHost, _level: LevelRef, state: &mut State, now: u64) {
    publish(&state.rules.mobs);
    if now % 100 == 0 {
        refresh_data_cache(&*host);
    }
    if now % 10 == 0 {
        tick_driver(host, now);
    }
}

pub fn reset() {
    *SAVED.write().unwrap_or_else(|e| e.into_inner()) = None;
    *PROVOKED.write().unwrap_or_else(|e| e.into_inner()) = None;
    *CACHE.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::damage::set_now;

    #[test]
    fn a_hit_provokes_from_the_worlds_clock_in_an_old_world_too() {
        let _guard = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_now(50_000);
        provoke(91_001, 91_002);
        assert!(provoked_allows(91_001, 91_002, 50_000));
        // Another world opened with a younger clock.
        provoked_forget(91_001);
        set_now(20);
        assert!(!provoked_allows(91_001, 91_002, 20));
        provoke(91_001, 91_002);
        assert!(provoked_allows(91_001, 91_002, 21));
        provoked_forget(91_001);
        set_now(0);
    }
}
