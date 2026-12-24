use crate::core::animals::AnimalData;
use crate::core::goodwill::{self, Killer};
use crate::core::mobs::TAG_VISITOR;
use crate::core::mobs::pack as core_pack;
use crate::core::mobs::traits::MobTag;
use crate::core::mobs::ui_pack::PackLive;
use crate::core::screens::Live;
use crate::engine::animals::{self, table};
use crate::engine::state::{self, State};
use mod_api::*;
use std::sync::Mutex;

const PACK_KEY: u128 = 0x666f_756e_6472_795f_7061_636b_0000_0000;
const QUEUE_CAP: usize = 256;
const INVENTORY_SLOTS: u32 = 36;
/// Marks the chest a caravan put on an animal, which is not an item.
const TAG_SADDLEBAGS: &str = "foundry_saddlebags";

struct PendingDrop {
    pack_key: u128,
    at: [f64; 3],
    level: Option<LevelRef>,
}

static DROPS: Mutex<Vec<PendingDrop>> = Mutex::new(Vec::new());
static VISITOR_DEATHS: Mutex<Vec<(u128, Option<Killer>)>> = Mutex::new(Vec::new());

pub fn pack_key_of(uuid: u128) -> u128 {
    let k = uuid ^ PACK_KEY;
    if k == 0 { 1 } else { k }
}

/// The uuid [`pack_key_of`] made `key` from.
pub fn carrier_of(key: u128) -> u128 {
    key ^ PACK_KEY
}

/// A dying carrier's load is queued to fall where it stood; false when it carried nothing.
fn drop_carried(data: &mut AnimalData, at: [f64; 3], level: Option<LevelRef>) -> bool {
    if data.pack_key == 0 {
        return false;
    }
    queue_drop(std::mem::take(&mut data.pack_key), at, level);
    true
}

pub fn queue_drop(pack_key: u128, at: [f64; 3], level: Option<LevelRef>) {
    if pack_key == 0 {
        return;
    }
    let mut q = DROPS.lock().unwrap_or_else(|e| e.into_inner());
    if q.iter().any(|d| d.pack_key == pack_key) {
        return;
    }
    if q.len() >= QUEUE_CAP {
        q.remove(0);
    }
    q.push(PendingDrop { pack_key, at, level });
}

fn queue_visitor_death(uuid: u128, killer: Option<Killer>) {
    let mut q = VISITOR_DEATHS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= QUEUE_CAP {
        q.remove(0);
    }
    q.push((uuid, killer));
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let drops = std::mem::take(&mut *DROPS.lock().unwrap_or_else(|e| e.into_inner()));
    for d in drops {
        drop_pack(host, d.level.unwrap_or(level), state, d.pack_key, d.at);
    }
    let deaths = std::mem::take(&mut *VISITOR_DEATHS.lock().unwrap_or_else(|e| e.into_inner()));
    for (uuid, killer) in deaths {
        if let Some(k) = killer {
            if goodwill::member_killed(&mut state.camps, uuid, k, now) {
                crate::engine::evolution::killed();
                state.dirty = true;
            }
        }
        for camp in &mut state.camps {
            if let Some(car) = camp.trade.caravan.as_mut() {
                let before = car.pack_animals.len();
                car.pack_animals.retain(|&u| u != uuid);
                if car.pack_animals.len() != before {
                    state.dirty = true;
                }
            }
        }
    }
}

fn chest_flag(host: &mut dyn ServerHost, entity: EntityRef, on: bool) -> bool {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("ChestedHorse"), Tag::Byte(i8::from(on)));
    entity.merge_nbt(host, nbt)
}

/// #86: puts a chest on a donkey, mule or llama, or takes off the one we put there.
pub fn set_saddlebags(host: &mut dyn ServerHost, entity: EntityRef, on: bool) -> bool {
    let ours = entity.tags(&*host).is_some_and(|t| t.contains(TAG_SADDLEBAGS));
    if on == ours {
        return true;
    }
    let Some(saved) = entity.nbt(host) else { return false };
    let chested = matches!(saved.get_str("ChestedHorse"), Some(Tag::Byte(1)));
    if on {
        // Its own chest already shows.
        if chested {
            return true;
        }
        if !entity.add_tag(host, TAG_SADDLEBAGS) {
            return false;
        }
        if !chest_flag(host, entity, true) {
            entity.remove_tag(host, TAG_SADDLEBAGS);
            return false;
        }
        return true;
    }
    // Goods a player put in would be lost with the chest: it stays until they are taken out.
    if matches!(saved.get_str("Items"), Some(Tag::List(items)) if !items.is_empty()) {
        return false;
    }
    if chested && !chest_flag(host, entity, false) {
        return false;
    }
    entity.remove_tag(host, TAG_SADDLEBAGS);
    true
}

/// #86: the chest a caravan put on an animal gives no item when it dies.
pub fn strip_saddlebags(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    if !entity.tags(&*host).is_some_and(|t| t.contains(TAG_SADDLEBAGS)) {
        return;
    }
    let Some(chest) = Identifier::parse("minecraft:chest").ok().and_then(|id| host.item_key(&id)) else { return };
    let Some(at) = event.drops.iter().position(|d| d.stack.item() == chest) else { return };
    let count = event.drops[at].stack.count();
    if count <= 1 {
        event.drops.remove(at);
    } else {
        let _ = event.drops[at].stack.set_count(count - 1);
    }
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    if let Some(mut data) = animals::read(host, entity) {
        let at = entity.position(&*host).unwrap_or_default();
        if drop_carried(&mut data, at, entity.level(&*host)) {
            let _ = animals::write(host, entity, &data);
        }
    }
    let visitor = entity.tags(&*host).is_some_and(|t| t.contains(TAG_VISITOR));
    if visitor {
        if let Some(uuid) = entity.uuid(host) {
            let attacker_id = if event.source.causing > 0 {
                Some(event.source.causing as u32)
            } else if event.source.direct > 0 {
                Some(event.source.direct as u32)
            } else {
                None
            };
            let killer = attacker_id
                .and_then(|id| host.entity(id))
                .and_then(|e| crate::engine::killer_of(host, e));
            queue_visitor_death(uuid, killer);
        }
    }
}

pub fn drop_pack(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, pack_key: u128, at: [f64; 3]) {
    if pack_key == 0 {
        return;
    }
    let Some(cargo) = state.cargo.remove(&pack_key) else { return };
    for stack in cargo.stacks {
        let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10);
    }
    state.dirty = true;
}

fn find_entity(host: &dyn ServerHost, player: Option<PlayerRef>, uuid: u128) -> Option<EntityRef> {
    if let Some(level) = player.and_then(|p| p.level(host)) {
        if let Some(e) = level.entity_by_uuid(host, EntityUuid(uuid)) {
            return Some(e);
        }
    }
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.entity_by_uuid(host, EntityUuid(uuid)))
}

fn slots_of(host: &dyn Host, entity: EntityRef, breed: u8) -> (String, u8) {
    let kind = entity.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
    let slots = animals::def(host, &kind)
        .map(|def| core_pack::effective_pack_slots(&def, breed))
        .unwrap_or(0);
    (kind, slots)
}

pub fn populate_live(host: &mut dyn ServerHost, state: &State, player: Option<PlayerRef>, uuid: u128, live: &mut Live) {
    let Some(entity) = find_entity(&*host, player, uuid) else { return };
    let data = animals::read(host, entity).unwrap_or_default();
    let (kind, slots) = slots_of(&*host, entity, data.breed);
    if slots == 0 {
        return;
    }
    let name = entity
        .name(&*host)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::core::short(&kind).replace('_', " "));
    let stacks = if data.pack_key == 0 {
        Vec::new()
    } else {
        state
            .cargo
            .get(&data.pack_key)
            .map(|c| {
                c.stacks
                    .iter()
                    .filter_map(|s| Some((s.item().id(&*host)?.to_owned(), s.count())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let inventory = player
        .and_then(|p| {
            p.with_inventory(&*host, |view| {
                (0..INVENTORY_SLOTS)
                    .filter_map(|slot| {
                        let stack = view.get(slot).and_then(|v| v.project()).filter(|s| s.count() > 0)?;
                        Some((slot, stack.item().id(&*host)?.to_owned(), stack.count()))
                    })
                    .collect()
            })
        })
        .unwrap_or_default();
    live.pack = Some(PackLive { uuid, name, slots, stacks, inventory });
}

/// Moves the stack in `slot` onto the animal, if it still holds `item` and there is room.
pub fn handle_load(host: &mut dyn ServerHost, player: PlayerRef, animal_uuid: u128, slot: u32, item: &str) -> bool {
    if slot >= INVENTORY_SLOTS {
        return false;
    }
    let Some(entity) = find_entity(&*host, Some(player), animal_uuid) else { return false };
    let mut data = animals::read(host, entity).unwrap_or_default();
    let (_, slots) = slots_of(&*host, entity, data.breed);
    let Some(stack) = player.with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project())).flatten() else {
        return false;
    };
    if stack.count() == 0 || stack.item().id(&*host) != Some(item) {
        return false;
    }
    let key = if data.pack_key != 0 { data.pack_key } else { pack_key_of(animal_uuid) };
    let used = state::with_state(|s| s.cargo.get(&key).map_or(0, |c| c.stacks.len()));
    if used >= usize::from(slots) {
        return false;
    }
    if data.pack_key == 0 {
        data.pack_key = key;
        if !animals::write(host, entity, &data) {
            return false;
        }
    }
    if player.set_inventory_slot(host, slot, None).is_err() {
        return false;
    }
    state::with_state(|s| {
        s.cargo.entry(key).or_default().stacks.push(stack);
        s.dirty = true;
    });
    true
}

pub fn handle_unload(host: &mut dyn ServerHost, player: PlayerRef, animal_uuid: u128, slot: usize) -> bool {
    let Some(entity) = find_entity(&*host, Some(player), animal_uuid) else { return false };
    let data = animals::read(host, entity).unwrap_or_default();
    if data.pack_key == 0 {
        return false;
    }
    let stack = state::with_state(|s| {
        let entry = s.cargo.get_mut(&data.pack_key)?;
        if slot >= entry.stacks.len() {
            return None;
        }
        let taken = entry.stacks.remove(slot);
        if entry.stacks.is_empty() {
            s.cargo.remove(&data.pack_key);
        }
        s.dirty = true;
        Some(taken)
    });
    let Some(stack) = stack else { return false };
    let h: &dyn Host = &*host;
    let empty_slot = player
        .with_inventory(h, |view| (0..INVENTORY_SLOTS).find(|s| view.get(*s).is_none()))
        .flatten();
    if let Some(inv_slot) = empty_slot {
        if player.set_inventory_slot(host, inv_slot, Some(stack.clone())).is_ok() {
            return true;
        }
    }
    if let (Some(level), Some(at)) = (player.level(&*host), player.body(&*host).and_then(|b| b.entity().position(&*host))) {
        let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 0);
    }
    true
}

pub fn spawn_caravan_animal(host: &mut dyn ServerHost, level: LevelRef, kind: &str, at: [f64; 3], leader: u128) -> Result<u128, ()> {
    let Some(entity) = level.spawn_mob(host, kind, at, SpawnReason::Event) else {
        return Err(());
    };
    let Some(uuid) = entity.uuid(host) else {
        let _ = entity.discard(host);
        return Err(());
    };
    table::set_mob_tag(host, entity, MobTag::Visitor, true);
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
    }
    if let Some(holder) = level.entity_by_uuid(&*host, EntityUuid(leader)) {
        let _ = entity.leash_to(host, holder);
    }
    Ok(uuid)
}

#[cfg(test)]
pub(crate) fn probe(pack_key: u128) {
    queue_drop(pack_key, [0.0; 3], None);
    let _ = DROPS.lock().unwrap_or_else(|e| e.into_inner()).pop();
    queue_visitor_death(pack_key, None);
    let _ = VISITOR_DEATHS.lock().unwrap_or_else(|e| e.into_inner()).pop();
}

pub fn reset() {
    DROPS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    VISITOR_DEATHS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_key_is_nonzero_and_deterministic() {
        assert_ne!(pack_key_of(0), 0);
        assert_ne!(pack_key_of(PACK_KEY), 0);
        assert_eq!(pack_key_of(42), pack_key_of(42));
    }

    #[test]
    fn a_dying_carrier_queues_its_load_once() {
        let _q = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let mut data = AnimalData { pack_key: pack_key_of(77), ..Default::default() };
        assert_eq!(carrier_of(data.pack_key), 77);
        assert!(drop_carried(&mut data, [1.0, 2.0, 3.0], None));
        assert_eq!(data.pack_key, 0);
        assert!(!drop_carried(&mut data, [1.0, 2.0, 3.0], None));
        let queued = DROPS.lock().unwrap().iter().map(|d| (d.pack_key, d.at)).collect::<Vec<_>>();
        assert_eq!(queued, vec![(pack_key_of(77), [1.0, 2.0, 3.0])]);
        reset();
    }

    #[test]
    fn queued_drops_deduplicate_and_reset() {
        let _q = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        queue_drop(0, [1.0, 2.0, 3.0], None);
        assert!(DROPS.lock().unwrap().is_empty());
        queue_drop(99, [1.0, 2.0, 3.0], None);
        queue_drop(99, [4.0, 5.0, 6.0], None);
        assert_eq!(DROPS.lock().unwrap().len(), 1);
        reset();
        assert!(DROPS.lock().unwrap().is_empty());
    }
}
