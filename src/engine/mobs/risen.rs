use crate::core::animals::AnimalData;
use crate::core::mobs::risen::{self, Rise, RisenPhase};
use crate::core::mobs::traits::{MobTag, event_spawn_allowed};
use crate::core::mobs::{peaceful_due, Note, TAG_RISEN};
use crate::core::{Pos, Slot};
use crate::engine::animals::{self, table};
use crate::engine::mobs::pack;
use crate::engine::state::State;
use crate::engine::{damage, graves};
use crate::tr;
use mod_api::*;
use std::sync::Mutex;

const SLOW_ATTR: &str = "minecraft:movement_speed";
const SLOW_MOD: &str = "foundry_settlements:risen_slow";
const SLOW_BY: f64 = -0.3;
const SLOTS: [EquipmentSlot; 6] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand, EquipmentSlot::OffHand];
/// Mixed into the mob's UUID: the cargo key of a body that had no gear when it rose and gets some back.
const RETURN_KEY: u128 = 0x666f_756e_6472_795f_7269_7365_6e00_0000;
const CHECK_EVERY: u64 = 20;
const DEATH_CAP: usize = 256;

struct Death {
    uuid: u128,
    pos: [f64; 3],
}

static DEATHS: Mutex<Vec<Death>> = Mutex::new(Vec::new());

fn block_of(p: [f64; 3]) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if !state.loaded || host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    settle_deaths(host, level, state);
    rise_queued(host, level, state);
    if state.camps.iter().all(|c| c.risen.is_empty()) {
        return;
    }
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    if !peaceful_due(peaceful, now, CHECK_EVERY) {
        return;
    }
    if peaceful {
        recover_all(host, level, state);
    }
    if now % CHECK_EVERY == 0 {
        show_to_friends(host, level, state, now);
    }
}

fn dress(host: &mut dyn ServerHost, state: &mut State, ci: usize, ri: usize, entity: EntityRef, worn: Vec<(Slot, ItemStack)>) {
    for slot in SLOTS {
        if let Some(living) = host.living(entity) {
            let _ = living.set_equipment(host, slot, None);
        }
    }
    graves::wear(host, entity, worn);
    let key = state.camps[ci].risen[ri].corpse.gear_key;
    if key != 0 && state.cargo.contains_key(&key) {
        let data = AnimalData { pack_key: key, ..AnimalData::default() };
        animals::write(host, entity, &data);
    }
}

fn rise_queued(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    for ci in 0..state.camps.len() {
        for Rise { corpse, kind } in std::mem::take(&mut state.camps[ci].rt.rising) {
            let Some(at) = state.camps[ci].corpses.iter().find(|c| c.id == corpse).map(|c| c.pos) else { continue };
            if !event_spawn_allowed(animals::mob_rule(&*host, kind).as_ref(), state.rules.mobs.get(kind)) {
                continue;
            }
            let Some(mob) = level.spawn_mob(host, kind, [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5], SpawnReason::Event) else { continue };
            let Some(uuid) = mob.uuid(host) else {
                mob.discard(host);
                continue;
            };
            let risen = {
                let mut w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
                state.camps[ci].begin_rise(&mut w, corpse, uuid).is_some()
            };
            if !risen {
                mob.discard(host);
                continue;
            }
            let ri = state.camps[ci].risen.len() - 1;
            let rec = &mut state.camps[ci].risen[ri];
            let key = rec.corpse.gear_key;
            let worn = state.cargo.get_mut(&key).map(|c| risen::take_worn(&mut rec.corpse, &mut c.stacks)).unwrap_or_default();
            if state.cargo.get(&key).is_some_and(|c| c.stacks.is_empty()) {
                state.cargo.remove(&key);
                if rec.corpse.apparel.is_empty() {
                    rec.corpse.gear_key = 0;
                }
            }
            let name = rec.corpse.name.clone();
            let _ = mob.set_custom_name(host, Some(tr!("mob.foundry_settlements.risen_name", "Risen %s", name)));
            if let Some(m) = host.mob(mob) {
                let _ = m.set_persistence_required(host);
            }
            keep_hands(host, mob);
            table::set_mob_tag(host, mob, MobTag::Risen, true);
            if let Some(living) = host.living(mob) {
                if let Ok(id) = Identifier::parse(SLOW_MOD) {
                    living.replace_attribute_modifier(host, SLOW_ATTR, AttributeModifier::new(id, SLOW_BY, AttributeOperation::AddMultipliedTotal), ModifierLifetime::Permanent);
                }
            }
            dress(host, state, ci, ri, mob, worn);
            state.dirty = true;
        }
    }
}

/// A risen one keeps what it rose with: a swap for something on the ground would destroy the colonist's own.
fn keep_hands(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_can_pick_up_loot(host, false);
    }
}

/// One saved before that rule may still pick things up: it loses that as it loads.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, _kind: &str) {
    if entity.tags(&*host).is_some_and(|tags| tags.contains(TAG_RISEN)) {
        keep_hands(host, entity);
    }
}

/// A risen one stays in its own dimension, where its body is looked for when Peaceful gives it back.
pub fn travel(host: &dyn Host, event: &EntityTravelToDimensionEvent<'_>) -> Flow {
    if event.entity.tags(host).is_some_and(|tags| tags.contains(TAG_RISEN)) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    if event.mob.entity().tags(host).is_some_and(|tags| tags.contains(crate::core::mobs::TAG_RISEN)) {
        *event.result = Despawn::Deny;
    }
}

pub fn conversion(host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
    if host.entity(event.entity).and_then(|entity| entity.tags(&*host)).is_some_and(|tags| tags.contains(crate::core::mobs::TAG_RISEN)) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// A risen mob died: queued for the next tick, which gives the body back (the hook never takes the state).
pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    if !entity.tags(&*host).is_some_and(|t| t.contains(TAG_RISEN)) {
        return;
    }
    let (Some(uuid), Some(pos)) = (entity.uuid(host), entity.position(&*host)) else { return };
    let mut q = DEATHS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < DEATH_CAP && !q.iter().any(|d| d.uuid == uuid) {
        q.push(Death { uuid, pos });
    }
}

/// All a risen one still wears and holds falls with them, as it was, whoever the killer is.
pub fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    if !entity.tags(&*host).is_some_and(|t| t.contains(TAG_RISEN)) {
        return;
    }
    let Some(at) = entity.position(&*host) else { return };
    let worn = graves::equipment(host, entity);
    event.drops.extend(worn.into_iter().map(|(_, stack)| ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10)));
}

fn settle_deaths(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let deaths = std::mem::take(&mut *DEATHS.lock().unwrap_or_else(|e| e.into_inner()));
    for Death { uuid, pos } in deaths {
        let Some((ci, ri)) = state.camps.iter().enumerate().find_map(|(c, camp)| camp.risen_index(uuid).map(|r| (c, r))) else { continue };
        let key = state.camps[ci].risen[ri].corpse.gear_key;
        if state.camps[ci].risen_died(uuid, block_of(pos)) {
            pack::drop_pack(host, level, state, key, pos);
            state.dirty = true;
        }
    }
}

/// Peaceful: every loaded risen mob is its body again, with what it wore and held put with the rest.
fn recover_all(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    for ci in 0..state.camps.len() {
        let live: Vec<(u128, EntityRef)> = state.camps[ci].risen.iter().filter_map(|r| level.entity_by_uuid(&*host, EntityUuid(r.entity)).map(|e| (r.entity, e))).collect();
        for (uuid, entity) in live {
            let Some(ri) = state.camps[ci].risen_index(uuid) else { continue };
            let Some(at) = entity.position(&*host) else { continue };
            state.camps[ci].risen[ri].begin_recovery();
            let worn: Vec<(Slot, String, ItemStack)> = graves::equipment(host, entity).into_iter().filter_map(|(slot, s)| s.item().id(&*host).map(|id| (slot, id.to_owned(), s))).collect();
            let rec = &mut state.camps[ci].risen[ri];
            if rec.corpse.gear_key == 0 && !worn.is_empty() {
                rec.corpse.gear_key = uuid ^ RETURN_KEY;
            }
            let key = rec.corpse.gear_key;
            if key != 0 {
                risen::put_back(&mut rec.corpse, &mut state.cargo.entry(key).or_default().stacks, worn);
            }
            entity.discard(host);
            if state.camps[ci].risen_recovered(uuid, block_of(at)) {
                state.dirty = true;
            }
        }
    }
}

fn show_to_friends(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    for camp in &mut state.camps {
        let seen: Vec<(u32, Pos)> = camp
            .risen
            .iter()
            .filter(|r| r.phase == RisenPhase::Active)
            .filter_map(|r| Some((r.corpse.person?, block_of(level.entity_by_uuid(&*host, EntityUuid(r.entity))?.position(&*host)?))))
            .collect();
        for (person, at) in seen {
            camp.risen_seen(person, at, now);
        }
    }
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {
    DEATHS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
