//! The live flag table (spec 0.2): what hooks read without the state lock. S0.

use crate::core::animals::{Flags, Owner, TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
use mod_api::*;
use std::collections::HashMap;
use std::sync::RwLock;

/// Rows by entity id.
static TABLE: RwLock<Option<HashMap<u32, Flags>>> = RwLock::new(None);

const REREAD_EVERY: u64 = 20;

fn write_tag(host: &mut dyn ServerHost, entity: EntityRef, tag: &str, on: bool) {
    if on {
        let _ = entity.add_tag(host, tag);
    } else {
        let _ = entity.remove_tag(host, tag);
    }
}

fn read_flags(host: &mut dyn ServerHost, entity: EntityRef, fallback_owner: Option<Owner>) -> Flags {
    let (tamed, downed, corpse) = match entity.tags(&*host) {
        Some(tags) => (tags.contains(TAG_TAMED), tags.contains(TAG_DOWNED), tags.contains(TAG_CORPSE)),
        None => (false, false, false),
    };
    let baby = host.living(entity).and_then(|l| l.baby(&*host)) == Some(true);
    let owner = if tamed {
        match super::read(host, entity) {
            Some(data) => data.owner,
            None => fallback_owner,
        }
    } else {
        None
    };
    Flags { tamed, downed, corpse, baby, owner }
}

fn mutate(host: &mut dyn ServerHost, entity: EntityRef, edit: impl FnOnce(&mut Flags)) {
    let id = entity.id();
    let present = TABLE.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|t| t.contains_key(&id));
    let seed = if present { None } else { Some(read_flags(host, entity, None)) };
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let row = map.entry(id).or_insert_with(|| seed.unwrap_or_default());
    edit(row);
}

/// S0.
pub fn get(entity: u32) -> Flags {
    TABLE.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.get(&entity).cloned()).unwrap_or_default()
}

/// S0: fills the row from tags, baby state and attachment on join (never holds the lock across host calls).
pub fn join(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let flags = read_flags(host, entity, None);
    let track = flags != Flags::default() || super::def(&*host, kind).is_some();
    if !track {
        return;
    }
    let mut guard = TABLE.write().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(HashMap::new).insert(entity.id(), flags);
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
    mutate(host, entity, |f| f.corpse = on);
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

/// S0: re-reads tags and baby state every 20 ticks for tracked entities so hand `/tag` edits are picked up.
pub fn tick(host: &mut dyn ServerHost, _level: LevelRef, now: u64) {
    if now % REREAD_EVERY != 0 {
        return;
    }
    let tracked: Vec<(u32, Option<Owner>)> = {
        let guard = TABLE.read().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(map) => map.iter().map(|(&id, f)| (id, f.owner)).collect(),
            None => return,
        }
    };
    if tracked.is_empty() {
        return;
    }
    let mut updates = Vec::with_capacity(tracked.len());
    let mut gone = Vec::new();
    for (id, prev_owner) in tracked {
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if entity.is_alive(&*host) != Some(true) {
            gone.push(id);
            continue;
        }
        updates.push((id, read_flags(host, entity, prev_owner)));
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

/// S0.
pub fn reset() {
    *TABLE.write().unwrap_or_else(|e| e.into_inner()) = None;
}
