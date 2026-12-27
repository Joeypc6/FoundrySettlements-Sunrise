//! The live flag table (spec 0.2): what hooks read without the state lock. S0 + MOBS P0.

use crate::core::animals::mobrules::MobRule;
use crate::core::animals::tame::stays_awake;
use crate::core::animals::{Flags, Owner, TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
use crate::core::mobs::traits::{MobTag, sync_flags};
use mod_api::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

/// Rows by entity id.
static TABLE: RwLock<Option<HashMap<u32, Flags>>> = RwLock::new(None);
static SAVED_RULES: RwLock<Option<BTreeMap<String, MobRule>>> = RwLock::new(None);

const REREAD_EVERY: u64 = 20;

fn write_tag(host: &mut dyn ServerHost, entity: EntityRef, tag: &str, on: bool) {
    if on {
        let _ = entity.add_tag(host, tag);
    } else {
        let _ = entity.remove_tag(host, tag);
    }
}

fn read_tags(host: &dyn Host, entity: EntityRef) -> Vec<String> {
    entity.tags(host).map(|t| t.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default()
}

pub fn publish_rules(rules: &BTreeMap<String, MobRule>) {
    *SAVED_RULES.write().unwrap_or_else(|e| e.into_inner()) = Some(rules.clone());
}

pub fn saved_rule(kind: &str) -> Option<MobRule> {
    SAVED_RULES.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(kind).cloned())
}

fn read_flags(host: &mut dyn ServerHost, entity: EntityRef, kind: &str, prev: Option<Flags>) -> Flags {
    let tags = read_tags(&*host, entity);
    let has_tag = |t: &str| tags.iter().any(|x| x == t);
    let corpse = has_tag(TAG_CORPSE);
    let vanilla_tamed = host.living(entity).and_then(|l| l.is_tamed(&*host)) == Some(true);
    let tamed = !corpse && (has_tag(TAG_TAMED) || vanilla_tamed);
    let downed = has_tag(TAG_DOWNED);
    let baby = host.living(entity).and_then(|l| l.baby(&*host)) == Some(true);
    let fallback_owner = prev.and_then(|p| p.owner);
    let owner = if tamed {
        match super::read(host, entity) {
            Some(data) => data.owner,
            None => fallback_owner,
        }
    } else {
        None
    };
    let base = Flags { tamed, downed, corpse, baby, owner, ..prev.unwrap_or_default() };
    let def = super::def(&*host, kind);
    let data_rule = super::mob_rule(&*host, kind);
    let saved = saved_rule(kind);
    let aggro_fallback = prev.is_some_and(|p| !p.calm);
    sync_flags(base, kind, def.as_ref(), &tags, data_rule.as_ref(), saved.as_ref(), aggro_fallback)
}

fn mutate(host: &mut dyn ServerHost, entity: EntityRef, edit: impl FnOnce(&mut Flags)) {
    let id = entity.id().get();
    let present = TABLE.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|t| t.contains_key(&id));
    let seed = if present {
        None
    } else {
        let kind = crate::engine::kind_of(&*host, entity);
        Some(read_flags(host, entity, &kind, None))
    };
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let row = map.entry(id).or_insert_with(|| seed.unwrap_or_default());
    edit(row);
}

/// S0.
pub fn get(entity: u32) -> Flags {
    TABLE.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.get(&entity).cloned()).unwrap_or_default()
}

/// S0 + P0: fills the row from tags, baby state, attachment and traits on join (never holds the lock across host calls).
pub fn join(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let flags = read_flags(host, entity, kind, None);
    let track = flags != Flags::default() || super::def(&*host, kind).is_some();
    if !track {
        return;
    }
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(HashMap::new).insert(entity.id().get(), flags);
}

/// S0.
pub fn leave(entity: u32) {
    if let Some(t) = TABLE.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.remove(&entity);
    }
}

/// S0: writes the downed tag and table row together.
pub fn set_downed(host: &mut dyn ServerHost, entity: EntityRef, on: bool) {
    write_tag(host, entity, TAG_DOWNED, on);
    mutate(host, entity, |f| f.downed = on);
}

/// S0: writes the corpse tag and table row together.
pub fn set_corpse(host: &mut dyn ServerHost, entity: EntityRef, on: bool) {
    write_tag(host, entity, TAG_CORPSE, on);
    mutate(host, entity, |f| {
        f.corpse = on;
        if on {
            f.tamed = false;
        }
    });
}

/// S0: writes the tamed tag and table row together.
pub fn set_tamed(host: &mut dyn ServerHost, entity: EntityRef, owner: Option<Owner>) {
    let on = owner.is_some();
    write_tag(host, entity, TAG_TAMED, on);
    mutate(host, entity, |f| {
        f.tamed = on;
        f.owner = owner;
    });
}

// Single P0 tag+flag writer for all post-join MOBS/INFESTATION tags.
pub fn set_mob_tag(host: &mut dyn ServerHost, entity: EntityRef, tag: MobTag, on: bool) -> Flags {
    write_tag(host, entity, tag.tag(), on);
    let kind = crate::engine::kind_of(&*host, entity);
    let def = super::def(&*host, &kind);
    let data_rule = super::mob_rule(&*host, &kind);
    let saved = saved_rule(&kind);
    let mut tags = read_tags(&*host, entity);
    if on && !tags.iter().any(|t| t == tag.tag()) {
        tags.push(tag.tag().to_owned());
    } else if !on {
        tags.retain(|t| t != tag.tag());
    }
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let id = entity.id().get();
    let prev = map.get(&id).copied().unwrap_or_default();
    let updated = sync_flags(prev, &kind, def.as_ref(), &tags, data_rule.as_ref(), saved.as_ref(), false);
    map.insert(id, updated);
    updated
}

pub fn set_calm(entity: u32, calm: bool) {
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    let row = guard.get_or_insert_with(HashMap::new).entry(entity).or_default();
    row.calm = calm;
}

pub fn active_target_ids() -> Vec<u32> {
    TABLE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|t| t.iter().filter(|(_, f)| (f.mad || f.hive) && !f.downed && !f.corpse && !f.tamed).map(|(&id, _)| id).collect())
        .unwrap_or_default()
}

/// Living animals that lie knocked out.
pub fn downed_ids() -> Vec<u32> {
    TABLE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|t| t.iter().filter(|(_, f)| f.downed && !f.corpse).map(|(&id, _)| id).collect())
        .unwrap_or_default()
}

/// Living wild hive-born insects, downed ones included.
pub fn hive_ids() -> Vec<u32> {
    TABLE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|t| t.iter().filter(|(_, f)| f.hive && !f.corpse && !f.tamed).map(|(&id, _)| id).collect())
        .unwrap_or_default()
}

/// S0 + P0: re-reads tags and baby state every 20 ticks for tracked entities so hand `/tag` edits are picked up.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    if now % REREAD_EVERY != 0 {
        return;
    }
    let tracked: Vec<(u32, Flags)> = {
        let guard = TABLE.read().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(map) => map.iter().map(|(&id, &f)| (id, f)).collect(),
            None => return,
        }
    };
    if tracked.is_empty() {
        return;
    }
    let players: Vec<[f64; 3]> = {
        let host = &*host;
        host.players()
            .server_players()
            .into_iter()
            .filter(|p| p.level(host) == Some(level) && p.game_mode(host) != Some(GameMode::Spectator))
            .filter_map(|p| p.body(host)?.entity().position(host))
            .collect()
    };
    let mut updates = Vec::with_capacity(tracked.len());
    let mut gone = Vec::new();
    for (id, prev) in tracked {
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if entity.is_alive(&*host) != Some(true) {
            gone.push(id);
            continue;
        }
        let kind = crate::engine::kind_of(&*host, entity);
        let flags = read_flags(host, entity, &kind, Some(prev));
        let near = entity.level(&*host) == Some(level) && entity.position(&*host).is_some_and(|at| stays_awake(flags, at, &players));
        if let Some(mob) = host.mob(entity).filter(|_| near) {
            let _ = mob.set_no_action_time(host, 0);
        }
        updates.push((id, flags));
    }
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = guard.as_mut() {
        for id in gone {
            map.remove(&id);
        }
        for (id, flags) in updates {
            if let Some(slot) = map.get_mut(&id) {
                *slot = flags;
            }
        }
    }
}

/// S0 + P0.
pub fn reset() {
    *TABLE.write().unwrap_or_else(|e| e.into_inner()) = None;
    *SAVED_RULES.write().unwrap_or_else(|e| e.into_inner()) = None;
}
