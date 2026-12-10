//! VILLAGES V5: a colonist who dies of a zombie's wounds is infected and stands up as a named zombie villager; killing
//! it gives the colonist's ordinary death, curing it (golden apple or the doctor) gives them back as a `Role::Cured`
//! guest the camp hires free (specs/VILLAGES.md 5). The hooks never take the state: they read and queue in `BOOK`, and
//! `tick` (the state free) does the work.

use super::state::{self, PendingDeath, State};
use super::{graves, villages};
use crate::core::camp::Camp;
use crate::core::goodwill::Killer;
use crate::core::infected::{self, Stage};
use crate::core::village_rules::VILLAGER;
use crate::core::{Slot, Vec3};
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};

const ZOMBIE: &str = "minecraft:zombie_villager";
const DIMENSIONS: [&str; 3] = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"];
/// Ticks between two tries to stand a `Turning` colonist up as a zombie (a failed spawn is retried).
const SPAWN_EVERY: u64 = 10;
/// Ticks a conversion note or a vanilla cure waits for its partner before it is given up.
const WAIT_TICKS: u32 = 40;
/// Most notes, deaths and cures kept at once.
const CAP: usize = 256;

/// A converted villager's birth (`finalize_spawn`), waiting for its join.
struct Note {
    dimension: String,
    pos: Vec3,
    age: u32,
}

/// A vanilla cure: the villager that stands where a zombie villager was.
struct Cure {
    villager: u128,
    dimension: String,
    pos: Vec3,
    age: u32,
}

/// A recorded zombie or `Cured` guest that died, for the next tick.
struct Dead {
    uuid: u128,
    dimension: String,
    pos: Option<Vec3>,
    cause: String,
    killer: Option<Killer>,
}

struct Book {
    notes: Vec<Note>,
    cures: Vec<Cure>,
    deaths: Vec<Dead>,
    /// The zombies and `Cured` guests the camps hold records of, published by the tick for the death hook.
    known: BTreeSet<u128>,
}

static BOOK: Mutex<Book> = Mutex::new(Book { notes: Vec::new(), cures: Vec::new(), deaths: Vec::new(), known: BTreeSet::new() });

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

fn near(a: Vec3, b: Vec3) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() <= 4.0
}

fn push_capped<T>(list: &mut Vec<T>, item: T) {
    if list.len() >= CAP {
        list.remove(0);
    }
    list.push(item);
}

/// The dimension `level` is, among the vanilla three.
pub fn dimension_of(host: &dyn ServerHost, level: LevelRef) -> Option<String> {
    DIMENSIONS.iter().find(|d| host.level(d) == Some(level)).map(|d| (*d).to_owned())
}

/// `finalize_spawn`: a villager born of a conversion is noted until its join.
pub fn finalize_spawn(dimension: &str, kind: &str, reason: SpawnReason, pos: [f64; 3]) {
    if kind == VILLAGER && matches!(reason, SpawnReason::Conversion) {
        push_capped(&mut book().notes, Note { dimension: dimension.to_owned(), pos, age: 0 });
    }
}

/// `entity_join_level`: the villager that joins where a conversion was noted is a cure.
pub fn joined(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>) {
    if event.kind != VILLAGER || event.loaded_from_disk {
        return;
    }
    if let Some(uuid) = event.subject.uuid(host) {
        note_join(uuid, event.dimension, event.pos);
    }
}

pub(super) fn note_join(villager: u128, dimension: &str, pos: Vec3) {
    let mut book = book();
    let Some(i) = book.notes.iter().position(|n| n.dimension == dimension && near(n.pos, pos)) else { return };
    book.notes.remove(i);
    push_capped(&mut book.cures, Cure { villager, dimension: dimension.to_owned(), pos, age: 0 });
}

/// `living_death`: a recorded zombie or `Cured` guest dying is queued for the tick and the ordinary death is skipped.
pub fn living_death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) -> bool {
    if event.kind != ZOMBIE && event.kind != super::COLONIST {
        return false;
    }
    let Some(entity) = host.entity(event.entity) else { return false };
    let Some(uuid) = entity.uuid(host) else { return false };
    if !book().known.contains(&uuid) {
        return false;
    }
    let dimension = entity.level(&*host).and_then(|l| dimension_of(&*host, l)).unwrap_or_else(|| super::DIMENSION.to_owned());
    let killer = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32)).flatten();
    let cause = killer.map(|k| super::kind_of(&*host, k)).unwrap_or_else(|| event.source.damage_type.to_owned());
    let killer = killer.and_then(|k| super::killer_of(host, k));
    note_death(Dead { uuid, dimension, pos: entity.position(&*host), cause, killer });
    true
}

fn note_death(dead: Dead) {
    push_capped(&mut book().deaths, dead);
}

/// The server stopped: the next world starts with no notes, deaths or known zombies.
pub fn reset() {
    let mut book = book();
    book.notes.clear();
    book.cures.clear();
    book.deaths.clear();
    book.known.clear();
}

/// What `scan` found to do with the state free.
#[derive(Default)]
struct Plan {
    spawn: Vec<(u128, String, Vec3)>,
    discard: Vec<u128>,
    wear: Vec<(EntityRef, Vec<(Slot, ItemStack)>)>,
    cure: Vec<Cured>,
}

struct Cured {
    zombie: u128,
    villager: Option<Cure>,
    pos: Vec3,
}

/// Runs on every level before `villages::drain`: settles the deaths, closes the records peaceful ended, follows the
/// zombies, stands up the `Turning` ones, and cures the zombies a vanilla cure took.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(dimension) = dimension_of(&*host, level) else { return };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    let Some(plan) = state::try_with_state(|state| scan(host, state, level, &dimension, now, peaceful)) else { return };
    let mut spawned = Vec::new();
    for (colonist, name, pos) in plan.spawn {
        let Some(zombie) = level.spawn_mob(host, ZOMBIE, pos, SpawnReason::Event) else { continue };
        let Some(uuid) = zombie.uuid(host) else {
            zombie.discard(host);
            continue;
        };
        let _ = zombie.set_custom_name(host, Some(Text::literal(name)));
        if let Some(mob) = host.mob(zombie) {
            let _ = mob.set_persistence_required(host);
        }
        spawned.push((colonist, uuid));
    }
    for uuid in plan.discard {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            e.discard(host);
        }
    }
    for (entity, gear) in plan.wear {
        graves::wear(host, entity, gear);
    }
    if !spawned.is_empty() {
        settle_spawned(host, level, spawned);
    }
    for cure in plan.cure {
        let (zombie, pos) = (cure.zombie, cure.pos);
        if cure_one(host, level, zombie, cure.villager.as_ref().map(|c| c.villager), pos) {
            continue;
        }
        if let Some(mut c) = cure.villager {
            c.age += 1;
            if c.age < WAIT_TICKS {
                push_capped(&mut book().cures, c);
            } else {
                villages::queue(c.villager, &c.dimension, VILLAGER, c.pos, false);
            }
        }
    }
}

/// Records the zombies just spawned; one that has no `Turning` record any more (or a state that is busy) is removed again.
fn settle_spawned(host: &mut dyn ServerHost, level: LevelRef, spawned: Vec<(u128, u128)>) {
    let stale = state::try_with_state(|state| {
        let mut stale = Vec::new();
        for (colonist, zombie) in spawned.iter().copied() {
            if state.camps.iter_mut().any(|c| infected::zombie_spawned(c, colonist, zombie)) {
                state.dirty = true;
            } else {
                stale.push(zombie);
            }
        }
        publish_known(state);
        stale
    })
    .unwrap_or_else(|| {
        log::warn!("Foundry Settlements: the state was busy as infected zombies stood up; they are removed and retried");
        spawned.iter().map(|(_, z)| *z).collect()
    });
    for uuid in stale {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            e.discard(host);
        }
    }
}

fn publish_known(state: &State) {
    book().known = state.camps.iter().flat_map(|c| c.infected.iter()).filter_map(|r| if let Stage::Zombie(u) | Stage::Cured(u) = r.stage { Some(u) } else { None }).collect();
}

fn scan(host: &mut dyn ServerHost, state: &mut State, level: LevelRef, dimension: &str, now: u64, peaceful: bool) -> Plan {
    let mut plan = Plan::default();
    if !state.loaded {
        return plan;
    }
    publish_known(state);
    let deaths: Vec<Dead> = {
        let mut book = book();
        for n in book.notes.iter_mut().filter(|n| n.dimension == dimension) {
            n.age += 1;
        }
        book.notes.retain(|n| n.age < WAIT_TICKS);
        let (mine, rest) = std::mem::take(&mut book.deaths).into_iter().partition(|d| d.dimension == dimension);
        book.deaths = rest;
        mine
    };
    for dead in deaths {
        settle_death(host, state, level, now, dead);
    }
    if peaceful {
        close_all(host, state, level, dimension, now, &mut plan);
    }
    for camp in &mut state.camps {
        for rec in camp.infected.iter_mut().filter(|r| r.dimension == dimension) {
            match rec.stage {
                Stage::Turning if now % SPAWN_EVERY == 0 => plan.spawn.push((rec.colonist.uuid, rec.colonist.name.clone(), rec.pos)),
                Stage::Zombie(z) => {
                    if let Some(p) = level.entity_by_uuid(&*host, EntityUuid(z)).and_then(|e| e.position(&*host)) {
                        rec.pos = p;
                    }
                }
                _ => {}
            }
        }
    }
    match_cures(host, state, level, dimension, &mut plan);
    give_gear_back(host, state, level, &mut plan);
    plan
}

/// The zombie of the `Zombie` record a vanilla cure at `pos` belongs to: that zombie is gone and its record's position
/// is within 2 blocks.
fn cured_zombie(camps: &[Camp], dimension: &str, pos: Vec3, gone: impl Fn(u128) -> bool) -> Option<u128> {
    camps.iter().flat_map(|c| c.infected.iter()).find_map(|r| match r.stage {
        Stage::Zombie(z) if r.dimension == dimension && near(r.pos, pos) && gone(z) => Some(z),
        _ => None,
    })
}

fn match_cures(host: &mut dyn ServerHost, state: &State, level: LevelRef, dimension: &str, plan: &mut Plan) {
    let waiting: Vec<Cure> = {
        let mut book = book();
        let (mine, rest) = std::mem::take(&mut book.cures).into_iter().partition(|c| c.dimension == dimension);
        book.cures = rest;
        mine
    };
    for mut cure in waiting {
        let zombie = cured_zombie(&state.camps, dimension, cure.pos, |z| level.entity_by_uuid(&*host, EntityUuid(z)).is_none());
        match zombie {
            Some(zombie) => {
                // Out of V1's queue before the drain turns the cured villager into a settler.
                villages::forget(cure.villager);
                let pos = cure.pos;
                plan.cure.push(Cured { zombie, villager: Some(cure), pos });
            }
            None => {
                cure.age += 1;
                if cure.age < WAIT_TICKS {
                    push_capped(&mut book().cures, cure);
                }
            }
        }
    }
}

/// The gear of colonists just hired from `Cured` goes back on their entity.
fn give_gear_back(host: &mut dyn ServerHost, state: &mut State, level: LevelRef, plan: &mut Plan) {
    for camp in &mut state.camps {
        let queued = std::mem::take(&mut camp.rt.restored_gear);
        for (uuid, key) in queued {
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
                camp.rt.restored_gear.push((uuid, key));
                continue;
            };
            let gear = graves::unstow(&mut state.cargo, key);
            if let Some((_, hand)) = gear.iter().find(|(s, _)| *s == Slot::MainHand) {
                state.cargo.entry(uuid).or_default().hand = Some(hand.clone());
            }
            plan.wear.push((entity, gear));
            state.dirty = true;
        }
    }
}

fn find_record(state: &State, pick: impl Fn(&infected::Infected) -> bool) -> Option<(usize, usize)> {
    state.camps.iter().enumerate().find_map(|(c, camp)| camp.infected.iter().position(&pick).map(|r| (c, r)))
}

/// A recorded zombie or `Cured` guest died: the colonist is back on the roster and dies the ordinary way, with the gear.
fn settle_death(host: &mut dyn ServerHost, state: &mut State, level: LevelRef, now: u64, dead: Dead) {
    let Some((ci, ri)) = find_record(state, |r| matches!(r.stage, Stage::Zombie(u) | Stage::Cured(u) if u == dead.uuid)) else { return };
    let guest = matches!(state.camps[ci].infected[ri].stage, Stage::Cured(_));
    let restored = if guest { infected::guest_died(&mut state.camps[ci], dead.uuid) } else { infected::restore(&mut state.camps[ci], ri) };
    let Some(restored) = restored else { return };
    // A destroyed zombie is no colony member killed: only a guest's killer is told.
    let (cause, killer) = if guest { (dead.cause, dead.killer) } else { (ZOMBIE.to_owned(), None) };
    let gear = restored.gear_key.map(|k| graves::unstow(&mut state.cargo, k)).unwrap_or_default();
    let death = PendingDeath { uuid: restored.uuid, pos: dead.pos.or(Some(restored.pos)), cause, gear, killer };
    super::apply_death(host, state, &death, Some(level), now);
    state.dirty = true;
}

/// Peaceful removes zombies without a death: every `Turning` and `Zombie` record of the dimension is closed as a death.
fn close_all(host: &mut dyn ServerHost, state: &mut State, level: LevelRef, dimension: &str, now: u64, plan: &mut Plan) {
    while let Some((ci, ri)) = find_record(state, |r| r.dimension == dimension && !matches!(r.stage, Stage::Cured(_))) {
        if let Stage::Zombie(z) = state.camps[ci].infected[ri].stage {
            plan.discard.push(z);
        }
        let Some(restored) = infected::restore(&mut state.camps[ci], ri) else { return };
        let gear = restored.gear_key.map(|k| graves::unstow(&mut state.cargo, k)).unwrap_or_default();
        let death = PendingDeath { uuid: restored.uuid, pos: Some(restored.pos), cause: ZOMBIE.to_owned(), gear, killer: None };
        super::apply_death(host, state, &death, Some(level), now);
        state.dirty = true;
    }
}

/// Spawns the `Role::Cured` guest where the zombie stood, moves the record to `Cured`, then removes the zombie (and the
/// vanilla villager that a cure made). False, with everything kept, when the record or the spawn is not there.
fn cure_one(host: &mut dyn ServerHost, level: LevelRef, zombie: u128, villager: Option<u128>, pos: Vec3) -> bool {
    let Some(name) = state::try_with_state(|s| find_record(s, |r| r.stage == Stage::Zombie(zombie)).map(|(c, r)| s.camps[c].infected[r].colonist.name.clone())).flatten() else { return false };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some(guest) = level.spawn_mob(host, super::COLONIST, pos, SpawnReason::Event) else { return false };
    let Some(guest_uuid) = guest.uuid(host) else {
        guest.discard(host);
        return false;
    };
    super::colonist_joined(host, guest);
    let _ = guest.set_custom_name(host, Some(Text::literal(name)));
    let done = state::try_with_state(|s| {
        let done = s.camps.iter_mut().any(|c| infected::cured(c, zombie, guest_uuid, now));
        if done {
            s.dirty = true;
            publish_known(s);
        }
        done
    })
    .unwrap_or(false);
    if !done {
        guest.discard(host);
        return false;
    }
    for uuid in std::iter::once(zombie).chain(villager) {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            e.discard(host);
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoctorCure {
    Cured,
    Wild,
    Retry,
}

fn doctor_cure_result(recorded: bool, restore: impl FnOnce() -> bool) -> DoctorCure {
    if !recorded { DoctorCure::Wild } else if restore() { DoctorCure::Cured } else { DoctorCure::Retry }
}

pub fn cured(host: &mut dyn ServerHost, level: LevelRef, zombie_uuid: u128) -> DoctorCure {
    let Some(dimension) = dimension_of(&*host, level) else { return DoctorCure::Retry };
    let Some(record) = state::try_with_state(|s| find_record(s, |r| r.stage == Stage::Zombie(zombie_uuid) && r.dimension == dimension).map(|(c, r)| s.camps[c].infected[r].pos)) else { return DoctorCure::Retry };
    doctor_cure_result(record.is_some(), || {
        let Some(at) = record else { return false };
        let pos = level.entity_by_uuid(&*host, EntityUuid(zombie_uuid)).and_then(|e| e.position(&*host)).unwrap_or(at);
        cure_one(host, level, zombie_uuid, None, pos)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::infected::Infected;

    const OVERWORLD: &str = "minecraft:overworld";

    fn camp_with_zombie(zombie: u128, at: Vec3, dimension: &str) -> Camp {
        let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
        camp.enlist(0xC0DE, "Ada", 0);
        let colonist = camp.colonists.pop().unwrap();
        camp.infected.push(Infected { colonist, stage: Stage::Zombie(zombie), dimension: dimension.into(), pos: at, gear_key: None });
        camp
    }

    #[test]
    fn recorded_failed_spawn_is_retried_and_never_treated_as_wild() {
        let mut camp = camp_with_zombie(7, [0.0; 3], OVERWORLD);
        let id = camp.infected[0].colonist.id;
        let failed_spawn: Option<u128> = None;
        assert_eq!(doctor_cure_result(true, || failed_spawn.is_some_and(|guest| infected::cured(&mut camp, 7, guest, 1))), DoctorCure::Retry);
        assert_eq!(camp.infected[0].stage, Stage::Zombie(7));
        assert_eq!(camp.infected[0].colonist.id, id);
        assert!(camp.trade.guests.is_empty());
        assert_eq!(doctor_cure_result(false, || panic!("wild cure must not restore a recorded colonist")), DoctorCure::Wild);
    }

    #[test]
    fn a_cure_belongs_to_the_gone_zombie_within_two_blocks() {
        let camps = [camp_with_zombie(7, [10.0, 64.0, 10.0], OVERWORLD)];
        assert_eq!(cured_zombie(&camps, OVERWORLD, [11.0, 64.0, 10.0], |_| true), Some(7));
        assert_eq!(cured_zombie(&camps, OVERWORLD, [14.0, 64.0, 10.0], |_| true), None, "too far");
        assert_eq!(cured_zombie(&camps, OVERWORLD, [11.0, 64.0, 10.0], |_| false), None, "its zombie still stands");
        assert_eq!(cured_zombie(&camps, "minecraft:the_nether", [11.0, 64.0, 10.0], |_| true), None, "other dimension");
    }

    #[test]
    fn a_cured_or_turning_record_is_no_vanilla_cure_target() {
        let mut camp = camp_with_zombie(7, [0.0; 3], OVERWORLD);
        camp.infected[0].stage = Stage::Cured(9);
        assert_eq!(cured_zombie(&[camp.clone()], OVERWORLD, [0.0; 3], |_| true), None);
        camp.infected[0].stage = Stage::Turning;
        assert_eq!(cured_zombie(&[camp], OVERWORLD, [0.0; 3], |_| true), None);
    }

    #[test]
    fn a_join_beside_a_conversion_note_is_a_cure_once() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        finalize_spawn(OVERWORLD, VILLAGER, SpawnReason::Conversion, [5.0, 64.0, 5.0]);
        finalize_spawn(OVERWORLD, VILLAGER, SpawnReason::Natural, [50.0, 64.0, 5.0]);
        note_join(1, OVERWORLD, [60.0, 64.0, 5.0]);
        assert!(book().cures.is_empty(), "no conversion near that join");
        note_join(2, OVERWORLD, [5.5, 64.0, 5.0]);
        note_join(3, OVERWORLD, [5.5, 64.0, 5.0]);
        let cures: Vec<u128> = book().cures.iter().map(|c| c.villager).collect();
        assert_eq!(cures, vec![2], "the note is spent by the first join");
        reset();
        assert!(book().cures.is_empty() && book().notes.is_empty());
    }

    #[test]
    fn known_zombies_and_guests_are_published_for_the_death_hook() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let mut state = State::default();
        let mut camp = camp_with_zombie(7, [0.0; 3], OVERWORLD);
        let mut guest = camp.infected[0].clone();
        guest.stage = Stage::Cured(8);
        camp.infected.push(guest);
        camp.infected.push(Infected { stage: Stage::Turning, ..camp.infected[0].clone() });
        state.camps.push(camp);
        publish_known(&state);
        assert_eq!(book().known.iter().copied().collect::<Vec<_>>(), vec![7, 8]);
        reset();
        assert!(book().known.is_empty());
    }
}
