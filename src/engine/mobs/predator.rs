use crate::core::Pos;
use crate::core::animals::allegiance::Relations;
use crate::core::animals::data::{AnimalDef, ThiefKind};
use crate::core::animals::hunger::{Hunger, hunger_stage};
use crate::core::animals::{Flags, Owner};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::mobs::pets::distance_squared;
use crate::core::mobs::phantom::is_night_time;
use crate::core::mobs::predator::{self as rules, Prey};
use crate::core::mobs::traits::MobTag;
use crate::core::mobs::{Settings, TAG_HELD, TAG_LOOT, TAG_RAID, TAG_VISITOR};
use crate::core::thoughts::DAY;
use crate::engine::animals::{self, table};
use crate::engine::mobs::enderman;
use crate::engine::mobs::pack::{carrier_of, drop_pack, pack_key_of};
use crate::engine::mobs::target::{clear_target, drive_target};
use crate::engine::state::State;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

const EVERY: u64 = 20;
const HUNT_EVERY: u64 = 100;
/// Blocks past the claim the scans still reach.
const REACH: i32 = 32;
const SEEN_CAP: usize = 256;
const HUNTER_CAP: usize = 8;
const FOX_CAP: usize = 32;
const FLEE: f64 = 24.0;
const FOOD: &str = "minecraft:food";

#[derive(Clone, Copy)]
struct Hunt {
    prey: u32,
    until: u64,
    colony: u32,
    /// The hunter's (tamed, owner) when the hunt began.
    hunter: (bool, Option<Owner>),
}

static HUNTS: Mutex<BTreeMap<u32, Hunt>> = Mutex::new(BTreeMap::new());

fn hunts() -> std::sync::MutexGuard<'static, BTreeMap<u32, Hunt>> {
    HUNTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `hunter` is hunting; hooks read this without the state lock.
pub fn hunting(hunter: u32) -> Option<u32> {
    hunts().get(&hunter).map(|h| h.prey)
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % EVERY != 0 || host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let settings = Settings::of(&state.rules);
    let day_time = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    settle_foxes(host, level, state, peaceful);
    end_hunts(host, state, settings.predators, peaceful, now);
    if settings.predators && now % HUNT_EVERY == 0 && !state.camps.is_empty() {
        let relations = Relations::build(&state.camps);
        for camp in running(state) {
            hunt(host, level, state, camp, &relations, day_time / DAY, peaceful, now);
        }
    }
    if rules::robbing_allowed(settings.fox_theft, peaceful, is_night_time(day_time), animals::hunger::mob_griefing(&*host)) {
        for camp in running(state) {
            rob(host, level, state, camp, day_time / DAY);
        }
    }
}

/// The settlements whose time runs.
fn running(state: &State) -> Vec<usize> {
    (0..state.camps.len()).filter(|&i| !state.camps[i].clock.paused()).collect()
}

struct Seen {
    entity: EntityRef,
    pos: [f64; 3],
    kind: String,
    def: AnimalDef,
    flags: Flags,
}

/// The live tamed flag too: a vanilla taming can be ahead of the flag table.
fn live_flags(host: &dyn Host, entity: EntityRef) -> Flags {
    let mut flags = table::get(entity.id().get());
    flags.tamed |= !flags.corpse && host.living(entity).and_then(|l| l.is_tamed(host)) == Some(true);
    flags
}

fn excluded(host: &dyn Host, entity: EntityRef) -> bool {
    entity.tags(host).is_some_and(|t| [TAG_RAID, TAG_VISITOR, TAG_HELD].iter().any(|x| t.contains(x)))
}

/// The entity as an animal with a data row that may hunt or be hunted.
fn seen(host: &dyn Host, entity: EntityRef) -> Option<Seen> {
    host.living(entity)?;
    let kind = crate::engine::kind_of(host, entity);
    let def = animals::def(host, &kind)?;
    let flags = live_flags(host, entity);
    if flags.downed || flags.corpse || excluded(host, entity) {
        return None;
    }
    Some(Seen { entity, pos: entity.position(host)?, kind, def, flags })
}

/// Animals in and around the claim that `keep` accepts, at most `cap` of those.
fn scan(host: &dyn Host, level: LevelRef, claim: &Claim, cap: usize, keep: impl Fn(&Seen) -> bool) -> Vec<Seen> {
    enderman::nearby(host, level, claim, REACH, cap, |e| seen(host, e).is_some_and(|s| keep(&s)))
        .into_iter()
        .filter_map(|e| seen(host, e))
        .collect()
}

/// The nearest animal around `hunter` it may take, and whether it is penned colony stock.
fn nearest_animal(
    host: &dyn Host,
    level: LevelRef,
    camp: &Camp,
    hunter: &Seen,
    owner: Option<Owner>,
    relations: &Relations,
) -> Option<(f64, EntityRef, bool)> {
    let reach = rules::HUNT_REACH;
    let mut best: Option<(f64, EntityRef, bool)> = None;
    let _ = level.visit_entities_in(host, hunter.pos.map(|v| v - reach), hunter.pos.map(|v| v + reach), &mut |e| {
        let distance = e.position(host).map(|p| distance_squared(hunter.pos, p)).filter(|&d| d <= reach * reach);
        let other = distance.filter(|&d| e.id() != hunter.entity.id() && best.is_none_or(|b| d < b.0)).and_then(|d| Some((d, seen(host, e)?)));
        if let Some((distance, other)) = other
            && other.kind != hunter.kind
            && e.is_alive(host) == Some(true)
            && e.classification(host) == Some(MobCategory::Creature)
            && animals::listed(host, &other.kind)
        {
            let block = other.pos.map(|v| v.floor() as i32);
            let prey = rules::animal_prey(camp, &other.def, other.flags.tamed, other.flags.owner, block);
            if rules::may_take(&hunter.def, owner, prey, relations) {
                best = Some((distance, e, matches!(prey, Prey::Animal { penned: true, .. })));
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    best
}

/// The prey of a running hunt as it is now.
fn prey_now(host: &dyn Host, camp: &Camp, prey: EntityRef, uuid: u128, peaceful: bool) -> Option<Prey> {
    if prey.is_alive(host) != Some(true) {
        return None;
    }
    if crate::engine::kind_of(host, prey) == crate::engine::COLONIST {
        return (!peaceful).then(|| rules::colonist_prey(camp, uuid)).flatten();
    }
    let other = seen(host, prey)?;
    let block = other.pos.map(|v| v.floor() as i32);
    Some(rules::animal_prey(camp, &other.def, other.flags.tamed, other.flags.owner, block))
}

fn end_hunts(host: &mut dyn ServerHost, state: &State, enabled: bool, peaceful: bool, now: u64) {
    let open: Vec<(u32, Hunt)> = hunts().iter().map(|(&id, &h)| (id, h)).collect();
    if open.is_empty() {
        return;
    }
    let relations = Relations::build(&state.camps);
    for (id, hunt) in open {
        let hunter = host.entity(id);
        let prey = host.entity(hunt.prey).and_then(|p| Some((p, p.uuid(host)?)));
        let holds = hunter.and_then(|h| host.mob(h)).and_then(|m| m.target(&*host)).is_some_and(|t| t.entity().id().get() == hunt.prey);
        let goes_on = enabled
            && holds
            && now < hunt.until
            && hunter.is_some_and(|h| {
                let flags = live_flags(&*host, h);
                let def = animals::def(&*host, &crate::engine::kind_of(&*host, h));
                let camp = state.camps.iter().find(|c| c.colony_id == hunt.colony);
                let now = (flags.tamed, flags.owner.filter(|_| flags.tamed));
                !flags.downed
                    && !flags.corpse
                    && def.zip(camp).is_some_and(|(def, camp)| {
                        let prey = prey.and_then(|(p, uuid)| prey_now(&*host, camp, p, uuid, peaceful));
                        rules::keeps_hunting(&def, hunt.hunter, now, prey, &relations)
                    })
            });
        if goes_on {
            continue;
        }
        hunts().remove(&id);
        if let Some(hunter) = hunter.filter(|_| holds) {
            clear_target(host, hunter);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn hunt(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &mut State,
    camp: usize,
    relations: &Relations,
    day: u64,
    peaceful: bool,
    now: u64,
) {
    let claim = Claim::of(&state.camps[camp]);
    let predators = scan(&*host, level, &claim, SEEN_CAP, |s| {
        let flags = s.flags;
        s.def.predator().is_some()
            && !(flags.baby || flags.mad || flags.hive || (flags.tamed && flags.owner.is_none()))
            && hunting(s.entity.id().get()).is_none()
    });
    let mut hunters = 0;
    let colonists = if peaceful || predators.is_empty() { Vec::new() } else { lonely_colonists(host, level, state, camp) };
    let colony = state.camps[camp].colony_id;
    for hunter in &predators {
        let flags = hunter.flags;
        let mut data = animals::read(host, hunter.entity).unwrap_or_default();
        let owner = flags.owner.filter(|_| flags.tamed);
        if flags.tamed && hunger_stage(&data, &hunter.def, flags.baby) != Hunger::Starving {
            continue;
        }
        if data.hunt_day == day + 1 || host.mob(hunter.entity).is_none_or(|m| m.target(&*host).is_some()) {
            continue;
        }
        let mut best = nearest_animal(&*host, level, &state.camps[camp], hunter, owner, relations);
        if rules::may_take(&hunter.def, owner, Prey::Colonist { colony }, relations)
            && let Some(k) = rules::nearest(hunter.pos, rules::HUNT_REACH, colonists.iter().map(|c| c.1))
        {
            let distance = distance_squared(hunter.pos, colonists[k].1);
            if best.is_none_or(|b| distance < b.0) {
                best = Some((distance, colonists[k].0, false));
            }
        }
        let Some((_, target, penned)) = best else { continue };
        data.hunt_day = day + 1;
        let entity = hunter.entity;
        hunters += 1;
        let Some(uuid) = entity.uuid(host) else { continue };
        let hunt = Hunt { prey: target.id().get(), until: now + rules::HUNT_TICKS, colony, hunter: (flags.tamed, owner) };
        if animals::write(host, entity, &data) && rules::hunt_roll(uuid, day) && start(host, entity, target, hunt) && penned {
            state.camps[camp].rt.jail.notes.push(rules::warning(&hunter.kind));
            state.dirty = true;
        }
        if hunters >= HUNTER_CAP {
            break;
        }
    }
}

fn start(host: &mut dyn ServerHost, hunter: EntityRef, prey: EntityRef, hunt: Hunt) -> bool {
    let Some(living) = host.living(prey) else { return false };
    // Set first: the target filters ask `hunting` while the target is being set.
    hunts().insert(hunter.id().get(), hunt);
    drive_target(host, hunter, living);
    let holds = host.mob(hunter).and_then(|m| m.target(&*host)).is_some_and(|t| t.entity().id() == prey.id());
    if !holds {
        hunts().remove(&hunter.id().get());
    }
    holds
}

fn lonely_colonists(host: &dyn ServerHost, level: LevelRef, state: &State, camp: usize) -> Vec<(EntityRef, [f64; 3])> {
    let camp = &state.camps[camp];
    if camp.rt.downed.is_empty() {
        return Vec::new();
    }
    let all: Vec<_> = camp
        .colonists
        .iter()
        .filter_map(|c| {
            let e = level.entity_by_uuid(host, EntityUuid(c.uuid))?;
            Some((c.id, c.uuid, e, e.position(host)?))
        })
        .collect();
    all.iter()
        .filter(|&&(_, uuid, ..)| rules::colonist_prey(camp, uuid).is_some())
        .filter(|&&(id, ..)| {
            let at = all.iter().find(|o| o.0 == id).map(|o| o.3).unwrap_or_default();
            rules::alone(at, all.iter().filter(|o| o.0 != id).map(|o| o.3))
        })
        .map(|&(_, _, e, pos)| (e, pos))
        .collect()
}

/// Sends wild foxes to the claim's stockpiles and lets the ones there take one food item.
fn rob(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, camp: usize, night: u64) {
    if !rules::may_steal(0, state.camps[camp].fox_thefts.tonight(night)) {
        return;
    }
    let claim = Claim::of(&state.camps[camp]);
    let stockpiles = rules::own_stockpiles(&state.camps[camp].rt.stockpiles, &claim);
    if stockpiles.is_empty() {
        return;
    }
    for fox in scan(&*host, level, &claim, FOX_CAP, |s| s.def.thief() == Some(ThiefKind::Food)) {
        let today = u8::from(animals::read(host, fox.entity).unwrap_or_default().theft_night == night + 1);
        if fox.flags.tamed || fox.flags.baby || fox.flags.loot || !rules::may_steal(today, state.camps[camp].fox_thefts.tonight(night)) {
            continue;
        }
        if mouth(&*host, fox.entity).is_some() {
            continue;
        }
        let Some(at) = rules::fox_target(fox.pos, &stockpiles, |p| enderman::offers(host, level, p, food_only)) else { continue };
        if distance_squared(fox.pos, rules::centre(at)) > rules::TAKE_REACH * rules::TAKE_REACH {
            if let Some(mob) = host.mob(fox.entity) {
                let _ = mob.move_to(host, rules::centre(at), 1.2);
            }
            continue;
        }
        steal(host, level, state, camp, &claim, fox.entity, fox.pos, at, night);
    }
}

fn food_only(item: &str, gear: bool, food: bool, _held: u32) -> u32 {
    rules::fox_amount(item, gear, food)
}

#[allow(clippy::too_many_arguments)]
fn steal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &mut State,
    camp: usize,
    claim: &Claim,
    fox: EntityRef,
    pos: [f64; 3],
    at: Pos,
    night: u64,
) {
    let mut data = animals::read(host, fox).unwrap_or_default();
    if data.pack_key != 0 {
        return;
    }
    let Some(uuid) = fox.uuid(host) else { return };
    let Some((stack, ..)) = enderman::take(host, level, at, food_only) else { return };
    let before = data.clone();
    let key = pack_key_of(uuid);
    data.pack_key = key;
    data.theft_night = night + 1;
    // Nothing is carried by a mob that cannot remember it: the drop hangs on this data.
    if !animals::write(host, fox, &data) || !show(host, fox, &stack) {
        let _ = animals::write(host, fox, &before);
        give_back(host, level, at, stack);
        return;
    }
    state.cargo.entry(key).or_default().stacks.push(stack);
    state.camps[camp].fox_thefts.record(night);
    state.dirty = true;
    table::set_mob_tag(host, fox, MobTag::Loot, true);
    if let Some(mob) = host.mob(fox) {
        let _ = mob.set_can_pick_up_loot(host, false);
        let heart = claim.heart();
        let (dx, dz) = (pos[0] - f64::from(heart[0]), pos[2] - f64::from(heart[2]));
        let len = dx.hypot(dz).max(1.0);
        let _ = mob.move_to(host, [pos[0] + dx / len * FLEE, pos[1], pos[2] + dz / len * FLEE], 1.4);
    }
}

/// Puts a copy without its food value in the mouth so the fox cannot eat it. That alone does not stop a swap
/// (Java swaps a non-food for food, Sunrise's `fox_food` goes by item id): `set_can_pick_up_loot(false)` does.
fn show(host: &mut dyn ServerHost, fox: EntityRef, stack: &ItemStack) -> bool {
    let Some(food) = ComponentId::new(FOOD) else { return false };
    let Some(copy) = ItemResource::of(stack).without_component(&*host, &food).to_stack(1) else { return false };
    host.living(fox).is_some_and(|l| l.set_hand_item(host, Hand::Main, Some(copy)) == Ok(true))
}

fn mouth(host: &dyn ServerHost, fox: EntityRef) -> Option<ItemStack> {
    host.living(fox)?
        .with_equipment(host, EquipmentSlot::MainHand, |v| v.project())
        .flatten()
        .filter(|s| s.count() > 0)
}

/// Removes the shown copy; the real stack is in the cargo.
fn clear_mouth(host: &mut dyn ServerHost, fox: EntityRef) {
    let Some(food) = ComponentId::new(FOOD) else { return };
    let shown = mouth(&*host, fox).is_some_and(|s| ItemResource::of(&s).value(&*host, &food).is_none());
    if shown {
        if let Some(living) = host.living(fox) {
            let _ = living.set_hand_item(host, Hand::Main, None);
        }
    }
}

fn give_back(host: &mut dyn ServerHost, level: LevelRef, at: Pos, mut stack: ItemStack) {
    if let Some(cap) = level.capability(host, &ITEMS, at, None) {
        let (res, want) = (ItemResource::of(&stack), stack.count());
        let put = host.transaction(|h, tx| cap.insert(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
        if put >= want || stack.set_count(want - put).is_err() {
            return;
        }
    }
    let _ = level.spawn_item(host, f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.0, f64::from(at[2]) + 0.5, stack, 10);
}

fn is_robber(host: &dyn Host, entity: EntityRef) -> bool {
    let thief = animals::def(host, &crate::engine::kind_of(host, entity)).and_then(|d| d.thief());
    thief == Some(ThiefKind::Food) && entity.tags(host).is_some_and(|t| t.contains(TAG_LOOT))
}

/// Peaceful, taming and knock-out make a loaded fox let go of what it took.
fn settle_foxes(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, peaceful: bool) {
    let keys: Vec<u128> = state.cargo.keys().copied().collect();
    for key in keys {
        let Some(fox) = level.entity_by_uuid(&*host, EntityUuid(carrier_of(key))) else { continue };
        let flags = table::get(fox.id().get());
        if !rules::lets_go(peaceful, flags.tamed, flags.downed) || !is_robber(&*host, fox) {
            continue;
        }
        let mut data = animals::read(host, fox).unwrap_or_default();
        if data.pack_key != key {
            continue;
        }
        clear_mouth(host, fox);
        let at = fox.position(&*host).unwrap_or_default();
        drop_pack(host, level, state, key, at);
        data.pack_key = 0;
        let _ = animals::write(host, fox, &data);
        table::set_mob_tag(host, fox, MobTag::Loot, false);
        if let Some(mob) = host.mob(fox) {
            let _ = mob.set_can_pick_up_loot(host, true);
        }
    }
}

/// The shown copy must be gone before vanilla drops the mouth item; `pack::living_death` drops the real stack.
pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    hunts().remove(&entity.id().get());
    if is_robber(&*host, entity) {
        clear_mouth(host, entity);
        table::set_mob_tag(host, entity, MobTag::Loot, false);
    }
}

/// Probe for `reentry_tests`: what the hooks read takes no state lock.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = hunting(id);
}

pub fn reset() {
    hunts().clear();
}
