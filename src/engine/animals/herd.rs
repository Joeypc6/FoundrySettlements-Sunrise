//! The colony herd (spec 0.2, 5, 10). H1.

use crate::core::Pos;
use crate::core::animals::{HerdAnimal, Marks, Note, Owner, herd as core_herd, tame as core_tame};
use crate::core::claims::Claim;
use crate::engine::state::{State, try_with_state};
use crate::tr;
use mod_api::*;
use std::sync::Mutex;

const MAX_PENDING_JOINED: usize = 256;
const REFRESH_EVERY: u64 = 40;

static PENDING_JOINED: Mutex<Vec<u128>> = Mutex::new(Vec::new());

fn queue_joined(uuid: u128) {
    let mut q = PENDING_JOINED.lock().unwrap_or_else(|e| e.into_inner());
    if !q.contains(&uuid) {
        if q.len() >= MAX_PENDING_JOINED {
            q.remove(0);
        }
        q.push(uuid);
    }
}

fn drain_joined() -> Vec<u128> {
    let mut q = PENDING_JOINED.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *q)
}

fn entity_pos_i32(host: &dyn Host, entity: EntityRef) -> Pos {
    entity
        .block_position(host)
        .or_else(|| entity.position(host).map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]))
        .unwrap_or([0, 0, 0])
}

fn entity_name(host: &dyn Host, entity: EntityRef, kind: &str) -> String {
    entity
        .name(host)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::core::short(kind).replace('_', " "))
}

fn sync_loaded_colony_animal(host: &mut dyn ServerHost, state: &mut State, entity: EntityRef, uuid: u128) {
    if entity.is_alive(&*host) != Some(true) || super::table::get(entity.id().get()).corpse {
        return;
    }
    let Some(data) = super::read(host, entity) else {
        return;
    };
    if data.corpse.is_some() {
        return;
    }
    let Some(Owner::Colony(cid)) = data.owner else {
        return;
    };
    let Some(camp) = state.camps.iter_mut().find(|c| c.colony_id == cid) else {
        return;
    };
    let kind = crate::engine::kind_of(&*host, entity);
    let name = entity_name(&*host, entity, &kind);
    let pos = entity_pos_i32(&*host, entity);
    if let Some(existing) = core_herd::row_mut(camp, uuid) {
        existing.kind = kind;
        existing.name = name;
        existing.pos = pos;
        existing.marks.tame = false;
        existing.data = data;
    } else {
        core_herd::upsert(camp, HerdAnimal { uuid, kind, name, pos, data, ..Default::default() });
    }
    state.dirty = true;
}

/// `entity_join_level`: queues a colony-owned animal so it re-adds/refreshes itself on the next tick.
/// Never locks the state (spec 0.2, 5.7).
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, _kind: &str) {
    let flags = super::table::get(entity.id().get());
    if flags.corpse {
        return;
    }
    let colony_owned = matches!(flags.owner, Some(Owner::Colony(_)))
        || super::read(host, entity).is_some_and(|d| d.corpse.is_none() && matches!(d.owner, Some(Owner::Colony(_))));
    if !colony_owned {
        return;
    }
    if let Some(uuid) = entity.uuid(host) {
        queue_joined(uuid);
    }
}

/// Re-adds rejoined colony animals and refreshes loaded herd rows (entity wins when loaded).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    for uuid in drain_joined() {
        if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            sync_loaded_colony_animal(host, state, entity, uuid);
        }
    }

    if now % REFRESH_EVERY != 0 {
        return;
    }
    for camp in &mut state.camps {
        let colony_id = camp.colony_id;
        let mut i = 0;
        while i < camp.herd.len() {
            let uuid = camp.herd[i].uuid;
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
                // Unloaded animals remain in the herd and show as Away (spec 5.7).
                i += 1;
                continue;
            };
            if entity.is_alive(&*host) != Some(true) || super::table::get(entity.id().get()).corpse {
                camp.herd.remove(i);
                state.dirty = true;
                continue;
            }
            let kind = crate::engine::kind_of(&*host, entity);
            let name = entity_name(&*host, entity, &kind);
            let pos = entity_pos_i32(&*host, entity);
            let (baby, health) = vitals(host, entity);
            let live_data = super::read(host, entity);
            if live_data.as_ref().is_some_and(|d| d.corpse.is_some()) {
                camp.herd.remove(i);
                state.dirty = true;
                continue;
            }
            if let Some(ref data) = live_data {
                match data.owner {
                    Some(Owner::Player(_)) => {
                        camp.herd.remove(i);
                        state.dirty = true;
                        continue;
                    }
                    Some(Owner::Colony(cid)) if colony_id != 0 && cid != colony_id => {
                        camp.herd.remove(i);
                        state.dirty = true;
                        continue;
                    }
                    _ => {}
                }
            }
            let row = &mut camp.herd[i];
            let mut changed = core_herd::see(row, baby, health);
            if !kind.is_empty() && row.kind != kind {
                row.kind = kind;
                changed = true;
            }
            if row.name != name {
                row.name = name;
                changed = true;
            }
            if row.pos != pos {
                row.pos = pos;
                changed = true;
            }
            if let Some(data) = live_data {
                if data.owner.is_some() && row.marks.tame {
                    row.marks.tame = false;
                    changed = true;
                }
                if row.data != data {
                    row.data = data;
                    changed = true;
                }
            }
            if row.data.owner.is_none() && row.marks == Marks::default() {
                camp.herd.remove(i);
                state.dirty = true;
                continue;
            }
            if changed {
                state.dirty = true;
            }
            i += 1;
        }
    }
}

/// A loaded animal's age and current/maximum health.
pub(crate) fn vitals(host: &mut dyn ServerHost, entity: EntityRef) -> (Option<bool>, Option<(f32, f32)>) {
    let Some(living) = host.living(entity) else { return (None, None) };
    (living.baby(&*host), living.health(&*host).zip(living.max_health(&*host)))
}

/// Applies deferred animal notes to `Camp::herd`.
pub fn note(host: &mut dyn ServerHost, state: &mut State, note: &Note) {
    match *note {
        Note::Died { uuid, .. } => {
            for camp in &mut state.camps {
                if core_herd::forget(camp, uuid) {
                    state.dirty = true;
                }
            }
        }
        Note::Tamed { uuid, .. } | Note::Born { child: uuid, .. } => {
            if let Some(level) = host.level(crate::engine::DIMENSION) {
                if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
                    sync_loaded_colony_animal(host, state, entity, uuid);
                }
            }
        }
        Note::Left { .. } | Note::Hurt { .. } | Note::Clicked { .. } => {}
    }
}

fn format_herd_row(row: &HerdAnimal, loaded: bool) -> String {
    let mut tags = Vec::new();
    if row.data.owner.is_some() {
        tags.push("tamed");
    } else {
        tags.push("wild");
    }
    if !loaded {
        tags.push("away");
    }
    if row.marks.tame {
        tags.push("mark:tame");
    }
    if row.marks.slaughter {
        tags.push("mark:slaughter");
    }
    if row.marks.release {
        tags.push("mark:release");
    }
    let pen = row.pen.map(|zone| format!("pen:{zone}"));
    tags.extend(pen.as_deref());
    format!(
        "{} ({}) [{}] at {} {} {}",
        row.name,
        crate::core::short(&row.kind),
        tags.join(", "),
        row.pos[0],
        row.pos[1],
        row.pos[2]
    )
}

/// `/foundry animals`: lists the colony's herd rows for the camp the player is in (or owns).
pub fn list(host: &mut dyn ServerHost, player: PlayerRef) -> Vec<Text> {
    let pos = player.body(&*host).map_or([0, 0, 0], |body| entity_pos_i32(&*host, body.entity()));
    let player_uuid = player.uuid();
    let rows: Vec<HerdAnimal> = try_with_state(|state| {
        if let Some(camp) = state.camps.iter().find(|c| Claim::of(c).holds(pos)) {
            return camp.herd.clone();
        }
        if let Some(camp) = state.camps.iter().find(|c| c.owner == player_uuid) {
            return camp.herd.clone();
        }
        state.camps.iter().flat_map(|c| c.herd.iter().cloned()).collect()
    })
    .unwrap_or_default();

    if rows.is_empty() {
        return vec![tr!("message.foundry_settlements.animal_herd_empty", "No animals in the herd.")];
    }

    let level = host.level(crate::engine::DIMENSION);
    rows.iter()
        .map(|row| {
            let loaded = level.is_some_and(|l| l.entity_by_uuid(&*host, EntityUuid(row.uuid)).is_some());
            Text::literal(format_herd_row(row, loaded))
        })
        .collect()
}

/// `/foundry animal mark <tame|slaughter|none>`: sets or clears marks on the nearest tameable animal.
pub fn mark(host: &mut dyn ServerHost, animal: EntityRef, marks: Marks) -> bool {
    let Some(uuid) = animal.uuid(host) else {
        return false;
    };
    let kind = crate::engine::kind_of(&*host, animal);
    if core_tame::forbidden_kind(&kind) {
        return false;
    }
    let Some(def) = super::def(&*host, &kind) else {
        return false;
    };
    let flags = super::table::get(animal.id().get());
    if flags.corpse {
        return false;
    }
    let data = super::read(host, animal).unwrap_or_default();
    if data.corpse.is_some() {
        return false;
    }
    if marks.tame && (flags.tamed || data.owner.is_some() || !def.tameable()) {
        return false;
    }
    if marks.slaughter && !core_herd::may_slaughter(&data, Some(&def)) {
        return false;
    }
    let pos = entity_pos_i32(&*host, animal);
    let name = entity_name(&*host, animal, &kind);

    try_with_state(|state| {
        if marks.slaughter && state.camps.iter().any(|c| c.animal_on_caravan(uuid)) {
            return false;
        }
        let camp = match data.owner {
            Some(Owner::Colony(cid)) => state.camps.iter_mut().find(|c| c.colony_id == cid),
            Some(Owner::Player(_)) => None,
            None => {
                let idx = state
                    .camps
                    .iter()
                    .position(|c| Claim::of(c).holds(pos))
                    .or_else(|| state.camps.iter().position(|c| core_herd::row(c, uuid).is_some()))
                    .or_else(|| (!state.camps.is_empty()).then_some(0));
                idx.and_then(|i| state.camps.get_mut(i))
            }
        };
        let Some(camp) = camp else {
            return false;
        };
        match core_herd::mark(camp, uuid, marks) {
            core_herd::Marked::Set => {
                state.dirty = true;
                return true;
            }
            core_herd::Marked::Refused => return false,
            core_herd::Marked::NoRow if marks == Marks::default() => return true,
            core_herd::Marked::NoRow => {}
        }
        core_herd::upsert(camp, HerdAnimal { uuid, kind, name, pos, marks, data, ..Default::default() });
        state.dirty = true;
        true
    })
    .unwrap_or(false)
}

#[cfg(test)]
pub(crate) fn probe(uuid: u128) {
    queue_joined(uuid);
    let drained = drain_joined();
    assert!(drained.contains(&uuid));
}
