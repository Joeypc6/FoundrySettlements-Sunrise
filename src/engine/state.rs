//! The mod's in-memory state: the camps of the open world, each colonist's cargo, and the walk
//! targets the colonists' brains follow. Saved as one level attachment.

use crate::core::Pos;
use crate::core::camp::{self, Camp};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub(crate) fn logical_item_id(host: &dyn Host, resource: &ItemResource) -> Option<String> {
    let native = resource.item().id(host)?;
    if native == "minecraft:bow" {
        let stack = resource.to_stack(1)?;
        if let Some(profile) = super::bow_identity::profile(&ItemStackView::from_stack(&stack)) {
            return Some(profile);
        }
    }
    Some(native.to_owned())
}
/// What a colonist carries: real stacks, components and all.
#[derive(Default)]
pub struct Cargo {
    pub stacks: Vec<ItemStack>,
    pub stowed_ranged: Option<ItemResource>,
    /// What we last put in the colonist's main hand (not saved: relearnt from the entity). The
    /// villager brain the colonist is built on empties the main hand when its trade display stops;
    /// this copy puts the tool back.
    pub hand: Option<ItemStack>,
    /// When it last swung (game time): swings keep a weapon's vanilla pace.
    pub last_swing: u64,
    /// The colonist or pack animal itself, while a caravan has it out of the world.
    pub entity: Option<Compound>,
}

impl Cargo {
    pub const SLOTS: usize = 15;

    /// The bow put aside for a blade, if the pack still has it; a record of one that is gone is dropped.
    pub(crate) fn stowed_bow(&mut self) -> Option<ItemResource> {
        let bow = self.stowed_ranged.clone()?;
        if self.stacks.iter().any(|s| bow.matches(s)) {
            return Some(bow);
        }
        self.stowed_ranged = None;
        None
    }

    pub(crate) fn take_exact_slot(&mut self, slot: usize, snapshot: &ItemStack) -> Option<ItemStack> {
        if slot >= Self::SLOTS { return None; }
        let current = self.stacks.get(slot)?;
        if current.count() == 0 || current.count() != snapshot.count() || !ItemResource::of(snapshot).matches(current) { return None; }
        let one = ItemResource::of(current).to_stack(1)?;
        let left = current.count() - 1;
        if left == 0 { self.stacks.remove(slot); }
        else { self.stacks[slot].set_count(left).ok()?; }
        Some(one)
    }

    pub(crate) fn return_exact_one(&mut self, one: &ItemStack, limit: u32) -> bool {
        if one.count() != 1 || limit == 0 { return false; }
        let resource = ItemResource::of(one);
        if let Some(stack) = self.stacks.iter_mut().take(Self::SLOTS)
            .find(|stack| resource.matches(stack) && stack.count() < limit) {
            return stack.set_count(stack.count() + 1).is_ok();
        }
        if self.stacks.len() >= Self::SLOTS { return false; }
        self.stacks.push(one.clone());
        true
    }

    pub(super) fn stack_limit(host: &dyn Host, resource: &ItemResource) -> u32 {
        let id = ComponentId::new("minecraft:max_stack_size").expect("valid component id");
        match resource.value(host, &id) {
            Some(Tag::Int(n)) => u32::try_from(n).unwrap_or(0),
            _ => 0,
        }
    }

    /// Free units for this exact resource; calculate before removing anything from a source.
    pub fn inv_free(&self, host: &dyn Host, resource: &ItemResource) -> u32 {
        let limit = Self::stack_limit(host, resource);
        let merges: u32 = self.stacks.iter().take(Self::SLOTS)
            .filter(|stack| resource.matches(stack))
            .fold(0u32, |sum, stack| sum.saturating_add(limit.saturating_sub(stack.count())));
        merges.saturating_add((Self::SLOTS.saturating_sub(self.stacks.len()) as u32).saturating_mul(limit))
    }

    /// Adds as many units as fit and returns the accepted count; leave the remainder at its source.
    pub fn inv_add(&mut self, host: &dyn Host, stack: &ItemStack) -> u32 {
        let resource = ItemResource::of(stack);
        let limit = Self::stack_limit(host, &resource);
        let mut left = stack.count().min(self.inv_free(host, &resource));
        let accepted = left;
        for slot in self.stacks.iter_mut().take(Self::SLOTS).filter(|s| resource.matches(s)) {
            let amount = left.min(limit.saturating_sub(slot.count()));
            if amount > 0 {
                slot.set_count(slot.count() + amount).expect("nonempty stack");
                left -= amount;
            }
        }
        while left > 0 {
            let amount = left.min(limit);
            self.stacks.push(resource.to_stack(amount).expect("nonempty stack"));
            left -= amount;
        }
        accepted
    }

    /// Counts exact matches, including any saved legacy overflow.
    pub fn inv_count(&self, resource: &ItemResource) -> u32 {
        self.stacks.iter().filter(|s| resource.matches(s)).fold(0u32, |n, s| n.saturating_add(s.count()))
    }

    /// Takes one exact resource in slot order, including legacy overflow.
    pub fn inv_take(&mut self, resource: &ItemResource, amount: u32) -> u32 {
        let mut left = amount;
        let mut i = 0;
        while i < self.stacks.len() && left > 0 {
            if !resource.matches(&self.stacks[i]) { i += 1; continue; }
            let taken = left.min(self.stacks[i].count());
            left -= taken;
            let remaining = self.stacks[i].count() - taken;
            if remaining == 0 { self.stacks.remove(i); } else {
                self.stacks[i].set_count(remaining).expect("nonempty stack");
                i += 1;
            }
        }
        amount - left
    }

    /// The retained legacy stacks beyond the normal inventory slots.
    pub fn inv_overflow(&self) -> &[ItemStack] {
        &self.stacks[self.stacks.len().min(Self::SLOTS)..]
    }

    fn migrate_stack(&mut self, host: &dyn Host, stack: ItemStack) {
        let accepted = self.inv_add(host, &stack);
        if accepted < stack.count() {
            let resource = ItemResource::of(&stack);
            let limit = Self::stack_limit(host, &resource);
            let mut left = stack.count() - accepted;
            if limit == 0 { self.stacks.push(resource.to_stack(left).expect("nonempty stack")); return; }
            for slot in self.stacks.iter_mut().skip(Self::SLOTS).filter(|s| resource.matches(s)) {
                let amount = left.min(limit.saturating_sub(slot.count()));
                if amount > 0 {
                    slot.set_count(slot.count() + amount).expect("nonempty stack");
                    left -= amount;
                }
            }
            while left > 0 {
                let amount = left.min(limit);
                self.stacks.push(resource.to_stack(amount).expect("nonempty stack"));
                left -= amount;
            }
        }
    }

    pub fn add(&mut self, stack: ItemStack) {
        if stack.count() == 0 {
            return;
        }
        let res = ItemResource::of(&stack);
        // Merge into a like stack while it takes more (a tool or a full stack refuses the larger
        // count); otherwise it is a stack of its own. Nothing is ever dropped here.
        if let Some(s) = self.stacks.iter_mut().find(|s| ItemResource::of(s) == res) {
            if s.set_count(s.count() + stack.count()).is_ok() {
                return;
            }
        }
        self.stacks.push(stack);
    }

    /// The stack [`Cargo::take_one`] takes from: a plain one first, a tainted one last.
    pub fn pick(&self, host: &dyn Host, item: &str) -> Option<usize> {
        (self.stacks.iter().enumerate())
            .filter(|(_, s)| logical_item_id(host, &ItemResource::of(s)).as_deref() == Some(item))
            .min_by_key(|(_, s)| (super::stack_quality::resource_tainted(&ItemResource::of(s)), s.components().is_some()))
            .map(|(i, _)| i)
    }

    /// Takes one of `item` out, as a one-count stack.
    pub fn take_one(&mut self, host: &dyn Host, item: &str) -> Option<ItemStack> {
        let i = self.pick(host, item)?;
        let one = ItemResource::of(&self.stacks[i]).to_stack(1)?;
        let left = self.stacks[i].count() - 1;
        if left == 0 {
            self.stacks.remove(i);
        } else {
            let _ = self.stacks[i].set_count(left);
        }
        Some(one)
    }

    /// Takes up to `n` of `item` out of one stack, components and all.
    pub fn split_off(&mut self, host: &dyn Host, item: &str, n: u32) -> Option<ItemStack> {
        let i = self.pick(host, item)?;
        let have = self.stacks[i].count();
        if have <= n {
            return Some(self.stacks.remove(i));
        }
        let part = ItemResource::of(&self.stacks[i]).to_stack(n)?;
        self.stacks[i].set_count(have - n).ok()?;
        Some(part)
    }

    pub fn counts(&self, host: &dyn Host) -> crate::core::Counts {
        let mut counts = crate::core::Counts::new();
        for s in &self.stacks {
            if let Some(id) = logical_item_id(host, &ItemResource::of(s)) {
                *counts.entry(id).or_default() += s.count();
            }
        }
        counts
    }
}

/// One colonist hit recorded from `living_damage_post` for resolution on the next tick.
#[derive(Clone, Debug, PartialEq)]
pub struct ColonistHurt {
    pub victim: u32,
    pub attacker: i32,
    pub damage: String,
    /// Damage before armour (`container.original()`).
    pub raw: f32,
    /// Vanilla damage after armour (`container.new_damage()`).
    pub fin: f32,
    /// Attacker's main-hand weapon item key, if any (resolved to its string id on the next tick).
    pub weapon: Option<ItemKey>,
    /// Exact body part resolved by hit-scan (`attack_entity` or `projectile_impact`), if any.
    pub part: Option<(crate::core::body::Kind, crate::core::body::Side)>,
    pub ray: Option<crate::core::hitboxes::HitRay>,
    /// The damage type the strike was captured with.
    pub struck_as: Option<String>,
    /// The colonist who struck through the crew's stand-in player.
    pub hand: Option<u128>,
}

impl ColonistHurt {
    pub fn simple(victim: u32, attacker: i32, damage: String, amount: f32) -> Self {
        Self { victim, attacker, damage, raw: amount, fin: amount, weapon: None, part: None, ray: None, struck_as: None, hand: None }
    }

    /// The hit as the camp's armour and body take it.
    pub fn into_hit(self, weapon: Option<String>, attacker: Option<String>) -> crate::core::Hit {
        crate::core::Hit {
            raw: self.raw.max(self.fin),
            fin: self.fin.max(0.0),
            source: self.damage,
            weapon,
            attacker,
            part: self.part,
            ray: self.ray,
            height: None,
            aim: None,
            from: None,
            struck_as: self.struck_as,
        }
    }
}

/// Everything the server side keeps between ticks.
#[derive(Default)]
pub struct State {
    pub loaded: bool,
    pub camps: Vec<Camp>,
    pub committed_body_tokens: std::collections::HashSet<String>,
    /// Cargo by colonist entity UUID.
    pub cargo: HashMap<u128, Cargo>,
    pub contribution_refunds: Compound,
    pub contribution_refunds_held: Compound,
    pub contribution_refunds_in_flight: HashMap<u128, Tag>,
    pub contribution_refunds_warned: std::collections::HashSet<u128>,
    pub(crate) actor_reservations: Option<Tag>,
    pub(crate) actor_reservations_sequence: Option<Tag>,
    pub(crate) actor_reservations_active: std::collections::HashSet<(u128, u64)>,
    pending_cargo: HashMap<u128, PendingCargo>,
    /// Creature handles the camps hold (targets for fights, feeding, shearing) to entity UUIDs.
    pub creatures: HashMap<u64, u128>,
    /// Hits on colonists since the last tick. Hit hooks can't read entities, so the tick resolves them.
    pub hurts: Vec<ColonistHurt>,
    /// Foundry screens players have open, by player UUID.
    pub screens: HashMap<u128, super::screens::Open>,
    /// Per-player build menu selection (hook for B2 placement and B5 zone tool).
    pub build_selections: crate::core::build_menu::SelectionState,
    /// W1-abandoned: pending `/foundry abandon` confirmations (player UUID -> (camp key, tick)).
    pub abandon_confirm: HashMap<u128, (super::screens::CampKey, u64)>,
    pub herd_slaughter_confirm: HashMap<(super::screens::CampKey, u128, u128), std::time::Instant>,
    pub animal_release_confirm: HashMap<(super::screens::CampKey, u128, u128), std::time::Instant>,
    /// Screens to (re)draw on the next tick: opening a menu inside a click only stages it.
    pub redraw: Vec<(u128, super::screens::CampKey, crate::core::screens::Screen, u16)>,
    /// CFG-rules: the world's rules, saved with the camps.
    pub rules: crate::core::rules::Rules,
    /// FACTIONS-EVO: the world-wide evolution.
    pub evolution: crate::core::evolution::EvoState,
    /// FACTIONS-EVO WS: the faction clock, the game time it last saw, and `world.json` as last written.
    pub faction_clock: u64,
    pub clock_seen: Option<u64>,
    pub world_loaded: bool,
    pub world_written: String,
    /// `/foundry evolution day`: close the day at the next tick.
    pub end_day_now: bool,
    /// FACTIONS-EVO F1: the world's factions, derived from the world seed once the camps are loaded.
    pub roster: Option<crate::core::diplomacy::Roster>,
    /// MAP: the faction sites each player has come to.
    pub visited: crate::core::map::Visited,
    /// MAP: player colonies each player has discovered on the map.
    pub discovered_colonies: crate::core::map::DiscoveredColonies,
    /// ANIMALS: the last colony number given out.
    pub next_colony: u32,
    /// VILLAGES-V1: the game rules' values from before they were turned off.
    pub villages: crate::core::village_rules::VillageRules,
    // VILLAGES-V2: converted villagers/traders roaming outside any camp, and first-conversion notice flag.
    pub strays: Vec<crate::core::strays::Stray>,
    pub villages_converted: bool,
    /// BURN2: per-player burn injuries, persisted in `world.json`.
    pub player_burns: std::collections::BTreeMap<u128, crate::core::burns::PlayerBurns>,
    /// PWR1: world-wide electricity grid, persisted in `world.json`.
    pub power: crate::core::power::PowerGrid,
    /// LIGHT2: placed coloured lamps and raid alarm lights, persisted in `world.json`.
    pub lights: crate::core::lights::LightStore,
    /// #462: the world's sealed crypt is taken, persisted in `world.json`.
    pub crypt_found: bool,
    /// HAZARDS3: the sealed ruin vaults, persisted in `world.json`.
    pub vaults: crate::core::ruin_vaults::Vaults,
    /// Per-player tutorial progress, persisted in `world.json`.
    pub tutorial: std::collections::BTreeMap<u128, crate::core::tutorial::Progress>,
    /// MOBS G6: every elder guardian that has fallen.
    pub elder_deaths: Vec<crate::core::mobs::dangers::ElderDeath>,
    /// The saved camps can't be decoded: `loaded` stays false, so the mod is paused for this world.
    pub camps_unreadable: bool,
    /// Saved sections that can't be decoded, written back unchanged.
    pub preserved: Compound,
    pub dirty: bool,
    pub last_save: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct CargoTicket(u64);

struct PendingCargo {
    stack: ItemStack,
    ticket: Option<CargoTicket>,
}

static NEXT_CARGO_TICKET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl State {
    pub(crate) fn stage_pending_cargo(&mut self, uuid: u128, stack: ItemStack) -> Result<CargoTicket, ItemStack> {
        if self.pending_cargo.contains_key(&uuid) { return Err(stack); }
        let Ok(id) = NEXT_CARGO_TICKET.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |id| id.checked_add(1)) else { return Err(stack) };
        let ticket = CargoTicket(id);
        self.pending_cargo.insert(uuid, PendingCargo { stack, ticket: Some(ticket) });
        Ok(ticket)
    }

    pub(crate) fn take_pending_cargo(&mut self, uuid: u128, ticket: CargoTicket) -> Option<ItemStack> {
        if self.pending_cargo.get(&uuid)?.ticket != Some(ticket) { return None; }
        self.pending_cargo.remove(&uuid).map(|pending| pending.stack)
    }
}

pub(crate) fn confirm_herd_slaughter(pending: &mut HashMap<(super::screens::CampKey, u128, u128), std::time::Instant>, camp: &super::screens::CampKey, viewer: u128, animal: u128, now: std::time::Instant) -> bool {
    pending.retain(|_, at| now.checked_duration_since(*at).is_some_and(|age| age < std::time::Duration::from_secs(5)));
    let key = (camp.clone(), viewer, animal);
    if pending.remove(&key).is_some() { true } else { pending.insert(key, now); false }
}

#[cfg(test)]
mod herd_confirmation_tests {
    use super::{State, confirm_herd_slaughter};
    use std::time::{Duration, Instant};

    #[test]
    fn confirmations_are_scoped_to_world_camp_viewer_animal_and_expire() {
        let mut world = State::default();
        let mut other_world = State::default();
        let camp = (1, "one".to_owned());
        let other_camp = (1, "two".to_owned());
        let now = Instant::now();
        assert!(!confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &camp, 10, 20, now));
        assert!(!confirm_herd_slaughter(&mut other_world.herd_slaughter_confirm, &camp, 10, 20, now));
        assert!(!confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &other_camp, 10, 20, now));
        assert!(!confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &camp, 11, 20, now));
        assert!(!confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &camp, 10, 21, now));
        assert!(confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &camp, 10, 20, now + Duration::from_secs(4)));
        assert!(!confirm_herd_slaughter(&mut world.herd_slaughter_confirm, &camp, 10, 21, now + Duration::from_secs(5)));
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Recent diagnostics (menu clicks, tool moves) for `/foundry debug`, apart from the state lock so any
/// code can note one.
static TRACE: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn trace(line: String) {
    if let Ok(mut t) = TRACE.lock() {
        if t.len() >= 200 {
            t.drain(..100);
        }
        t.push(line);
    }
}

pub fn traces(n: usize) -> Vec<String> {
    TRACE.lock().map(|t| t.iter().rev().take(n).rev().cloned().collect()).unwrap_or_default()
}

thread_local! {
    /// Whether this thread is inside [`with_state`] / [`try_with_state`] (the mutex is not re-entrant).
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks the thread as holding the state until dropped (also on a panic's unwind).
struct HeldGuard;

impl HeldGuard {
    fn enter() -> Self {
        HELD.with(|h| h.set(true));
        HeldGuard
    }
}

impl Drop for HeldGuard {
    fn drop(&mut self) {
        HELD.with(|h| h.set(false));
    }
}

/// Whether this thread holds the state right now: any hook that runs now was fired synchronously by a host
/// call made under the lock, and must not lock it again.
pub fn held() -> bool {
    HELD.with(|h| h.get())
}

pub fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    if held() {
        // A re-lock would block this thread on itself forever (the round-106 server hang).
        #[cfg(test)]
        panic!("foundry: with_state re-entered on the thread that holds the state (a hook fired synchronously by a host call under the lock); use state::try_with_state and state::defer");
        #[cfg(not(test))]
        log::error!("foundry: with_state re-entered on the thread that holds the state; this will hang (a hook must use try_with_state and defer)");
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let _held = HeldGuard::enter();
    f(guard.get_or_insert_with(State::default))
}

/// Like [`with_state`], but `None` when this thread already holds the state. The mutex is not re-entrant: a hook
/// that the game fires synchronously from inside a command or a level tick (a kill's `living_death` and
/// `living_damage_post`, a block break, a menu close...), which run on the thread that holds the state, must use
/// this and queue its work ([`defer`]), or the server thread deadlocks on itself.
pub fn try_with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    if held() {
        return None;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let _held = HeldGuard::enter();
    Some(f(guard.get_or_insert_with(State::default)))
}

/// The tests that drain the process-wide deferral queues take turns on this.
#[cfg(test)]
pub static QUEUE_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Work a hook saw while the state was held: applied at the start of the next level tick ([`super::run_deferred`]).
pub enum Deferred {
    /// A hut block was broken: its unfinished order is cancelled.
    HutBroken { player: u128, pos: Pos },
    /// A town hall was broken: its colony stands without one.
    HallBroken { player: u128, pos: Pos },
    /// A hut block was placed: its first level is ordered.
    HutPlaced { player: u128, building: &'static str, facing: usize, pos: Pos, level: LevelRef, item: String },
    /// A town hall was placed: it founds a colony.
    HallPlaced { player: u128, level: LevelRef, pos: Pos },
    /// A Foundry menu closed.
    ScreenClosed { player: u128, window: Option<i32> },
    /// RAIDS: something a hook saw of a raider.
    Raid(crate::core::raids::Note),
    /// KIDNAP K7a: something a hook saw of a prison outpost entity.
    PrisonCamp(crate::core::prison_camp::Note),
    /// KIDNAP K7b: something a hook saw of a betrayed sleeper entity.
    Rumour(crate::core::rumour::Note),
    /// FACTIONS-EVO S3: something a hook saw of a faction presence NPC, chest, or town hall.
    FactionNpc(crate::core::presence::Note),
    /// ANIMALS: something a hook saw of an animal.
    Animal(crate::core::animals::Note),
    Infest(crate::core::infest::Note),
    Mob(crate::core::mobs::Note),
    /// Carry On: a player lifted a colonist.
    #[cfg_attr(not(feature = "carryon"), allow(dead_code))]
    CarryCapture { uuid: u128 },
    /// Carry On: a carried colonist left the player's arms.
    #[cfg_attr(not(feature = "carryon"), allow(dead_code))]
    CarryRelease { uuid: u128, to: crate::core::carried::SetDown, dimension: String, at: [f64; 3] },
    /// Carry On: a player lifted a corpse block.
    #[cfg_attr(not(feature = "carryon"), allow(dead_code))]
    CorpseCapture { player: u128, pos: Pos },
    /// Carry On: a carried corpse left the player's arms.
    #[cfg_attr(not(feature = "carryon"), allow(dead_code))]
    CorpseRelease { player: u128, to: crate::core::carried::SetDown, dimension: String, at: Pos },
}

static DEFERRED: Mutex<Vec<Deferred>> = Mutex::new(Vec::new());

pub fn defer(d: Deferred) {
    let mut q = DEFERRED.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 256 {
        q.push(d);
    }
}

pub fn take_deferred() -> Vec<Deferred> {
    std::mem::take(&mut *DEFERRED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A colonist's death seen by the hook while the state was held: applied on the next level tick.
pub struct PendingDeath {
    pub uuid: u128,
    pub pos: Option<[f64; 3]>,
    pub cause: String,
    /// What it wore and held at the death, read in the hook (the entity may be gone later).
    pub gear: Vec<(crate::core::Slot, ItemStack)>,
    /// The player or colonist who killed it.
    pub killer: Option<crate::core::goodwill::Killer>,
}

static PENDING_DEATHS: Mutex<Vec<PendingDeath>> = Mutex::new(Vec::new());
static PENDING_HURTS: Mutex<Vec<ColonistHurt>> = Mutex::new(Vec::new());

pub fn defer_death(d: PendingDeath) {
    let mut q = PENDING_DEATHS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 256 {
        q.push(d);
    }
}

pub fn take_deferred_deaths() -> Vec<PendingDeath> {
    std::mem::take(&mut *PENDING_DEATHS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Records a hit on a colonist for the next tick, whether or not the state is free right now.
pub fn note_hurt(hit: ColonistHurt) {
    let hit = match try_with_state(|state| {
        if state.hurts.len() < 256 {
            state.hurts.push(hit.clone());
        }
    }) {
        Some(()) => return,
        None => hit,
    };
    let mut q = PENDING_HURTS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 256 {
        q.push(hit);
    }
}

/// The hits that arrived while the state was held.
pub fn take_deferred_hurts() -> Vec<ColonistHurt> {
    std::mem::take(&mut *PENDING_HURTS.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(not(test))]
mod pause {
    use std::sync::atomic::{AtomicBool, Ordering};
    static PAUSED: AtomicBool = AtomicBool::new(false);
    pub(super) fn set(on: bool) {
        PAUSED.store(on, Ordering::Relaxed);
    }
    pub(super) fn get() -> bool {
        PAUSED.load(Ordering::Relaxed)
    }
}

// Per thread in tests, so one test's unreadable world doesn't pause another's.
#[cfg(test)]
mod pause {
    thread_local! {
        static PAUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    pub(super) fn set(on: bool) {
        PAUSED.with(|p| p.set(on));
    }
    pub(super) fn get() -> bool {
        PAUSED.with(|p| p.get())
    }
}

/// Whether this world's camps can't be read; lock-free, so hooks fired under the state's lock can ask.
pub fn paused() -> bool {
    pause::get()
}

#[cfg(test)]
pub(crate) fn set_paused_for_test(on: bool) {
    pause::set(on);
}

/// Forget the open world's state (the world closed).
pub fn reset() {
    pause::set(false);
    super::part_block::reset();
    super::part_player::reset();
    super::pathing::reset();
    super::roads::reset();
    super::evolution::reset();
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *STEER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Walk targets by colonist entity, read by the colonists' brain behavior.
static STEER: Mutex<Option<HashMap<EntityRef, (Pos, f64)>>> = Mutex::new(None);

pub fn steer(entity: EntityRef, target: Option<(Pos, f64)>) {
    let mut guard = STEER.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    match target {
        Some(t) => {
            map.insert(entity, t);
        }
        None => {
            map.remove(&entity);
        }
    }
}

pub fn steering(entity: EntityRef) -> Option<(Pos, f64)> {
    STEER.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&entity).copied()
}

// ---------------------------------------------------------------- saving

pub static SAVE_KEY: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

pub(super) const CODEC: AttachmentCodec<Compound> = AttachmentCodec { encode: |c, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };

pub fn register(r: &mut dyn Registrar) {
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC)) {
        let _ = SAVE_KEY.set(key);
    }
}

fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

/// Loads the camps the world saved (once per world).
pub fn load(host: &mut dyn ServerHost, state: &mut State) {
    let Some(save) = SAVE_KEY.get() else {
        state.loaded = true;
        return;
    };
    load_from(save, host, state);
}

pub(super) fn load_from(save: &AttachmentKey<Compound>, host: &mut dyn ServerHost, state: &mut State) {
    if state.camps_unreadable {
        return;
    }
    let data = match save.get_existing(host, Holder::Level, |v| v.cloned()) {
        Ok(Some(data)) => data,
        Ok(None) => {
            log::info!("Foundry Settlements: no saved camps in this world");
            state.loaded = true;
            return;
        }
        Err(e) => {
            // Not readable yet (or refused): try again next tick rather than start empty.
            log::warn!("Foundry Settlements: the saved camps can't be read yet: {e:?}");
            return;
        }
    };
    if let Some(tag) = data.get(&key("json")) {
        match decode_bytes(tag, decode_camps) {
            Ok(camps) => {
                log::info!("Foundry Settlements: loaded {} camp(s)", camps.len());
                state.camps = camps;
                state.committed_body_tokens = state.camps.iter().flat_map(|c| c.migrated_bodies.iter().map(|m| m.token.clone())).collect();
            }
            Err(e) => {
                state.camps_unreadable = true;
                pause::set(true);
                log::error!("Foundry Settlements: the saved camps can't be read ({e}); the colony mod is paused for this world and nothing is saved, to protect the data");
                return;
            }
        }
    }
    state.loaded = true;
    // TS4: the placed-part ledger (older saves have none)
    if let Some(text) = section(&data, "parts", state, |t| ::serde_json::from_str::<crate::core::part_spoil::PartBook>(t).map(|_| t.to_owned()).map_err(|e| e.to_string())) {
        super::part_block::decode(&text);
    }
    // CFG-rules
    if let Some(rules) = section(&data, "rules", state, |t| ::serde_json::from_str::<crate::core::rules::Rules>(t).map(|_| crate::core::rules::Rules::decode(t)).map_err(|e| e.to_string())) {
        state.rules = rules;
    }
    // FACTIONS-EVO: older saves have none and start at 0
    if let Some(evolution) = section(&data, "evolution", state, |t| ::serde_json::from_str::<crate::core::evolution::EvoState>(t).map_err(|e| e.to_string())) {
        state.evolution = evolution;
    }
    // ANIMALS
    if let Some(Tag::Int(n)) = data.get(&key("next_colony")) {
        state.next_colony = (*n).max(0) as u32;
    }
    // MAP: older saves have none
    if let Some(visited) = section(&data, "visited", state, crate::core::map::decode_visited) {
        state.visited = visited;
    }
    if let Some(discovered) = section(&data, "discovered_colonies", state, crate::core::map::decode_discovered) {
        state.discovered_colonies = discovered;
    }
    // MOBS G6: older saves have none
    if let Some(fallen) = section(&data, "elder_deaths", state, |t| crate::core::mobs::dangers::decode_elders(t).map_err(|e| e.to_string())) {
        state.elder_deaths = fallen;
    }
    // VILLAGES-V1: older saves have none
    if let Some(villages) = section(&data, "villages", state, crate::core::village_rules::VillageRules::decode) {
        state.villages = villages;
    }
    // VILLAGES-V2: older saves have none
    load_strays(&data, state);
    super::contribution_refunds::load(&data, state);
    super::actor_reservations::load(&data, state);
    if let Some(Tag::Compound(pending)) = data.get(&key("pending_cargo")) {
        for (k, v) in pending.iter() {
            let Ok(name) = k.to_string() else { continue };
            let Ok(uuid) = u128::from_str_radix(&name, 16) else { continue };
            let Tag::Compound(nbt) = v else { continue };
            if let Some(stack) = ItemStack::from_nbt(host, nbt) {
                state.pending_cargo.insert(uuid, PendingCargo { stack, ticket: None });
                log::warn!("Foundry Settlements: cargo transfer for {uuid:032x} is unresolved after restart; it will not be replayed");
            }
        }
    }
    if let Some(Tag::Compound(cargo)) = data.get(&key("cargo")) {
        for (k, v) in cargo.iter() {
            let Ok(name) = k.to_string() else { continue };
            let Ok(uuid) = u128::from_str_radix(&name, 16) else { continue };
            let Tag::List(list) = v else { continue };
            let mut c = Cargo::default();
            for t in list {
                if let Tag::Compound(s) = t {
                    if let Some(stack) = ItemStack::from_nbt(host, s) {
                        c.migrate_stack(host, stack);
                    }
                }
            }
            state.cargo.insert(uuid, c);
        }
    }
    if let Some(Tag::Compound(stowed)) = data.get(&key("stowed_ranged")) {
        for (k, v) in stowed.iter() {
            let Ok(name) = k.to_string() else { continue };
            let Ok(uuid) = u128::from_str_radix(&name, 16) else { continue };
            let Tag::Compound(nbt) = v else { continue };
            if let Some(stack) = ItemStack::from_nbt(host, nbt) {
                state.cargo.entry(uuid).or_default().stowed_ranged = Some(ItemResource::of(&stack));
            }
        }
    }
    // Older saves have none.
    if let Some(Tag::Compound(away)) = data.get(&key("away_entities")) {
        for (k, v) in away.iter() {
            let Ok(name) = k.to_string() else { continue };
            let Ok(uuid) = u128::from_str_radix(&name, 16) else { continue };
            let Tag::Compound(entity) = v else { continue };
            state.cargo.entry(uuid).or_default().entity = Some(entity.clone());
        }
    }
}

fn decode_camps(text: &str) -> Result<Vec<Camp>, String> {
    camp::decode_all(text)
}

fn decode_bytes<T>(tag: &Tag, decode: impl FnOnce(&str) -> Result<T, String>) -> Result<T, String> {
    let Tag::ByteArray(bytes) = tag else { return Err("not a byte array".to_owned()) };
    decode(std::str::from_utf8(bytes).map_err(|e| e.to_string())?)
}

/// A saved section decoded; one that can't be is kept in `state.preserved` for the next save.
fn section<T>(data: &Compound, name: &str, state: &mut State, decode: impl FnOnce(&str) -> Result<T, String>) -> Option<T> {
    let tag = data.get(&key(name))?;
    decode_bytes(tag, decode)
        .map_err(|e| {
            log::error!("Foundry Settlements: the saved {name} can't be read ({e}); the saved data is kept unchanged");
            state.preserved.insert(key(name), tag.clone());
        })
        .ok()
}

/// Writes the camps and cargo into the level attachment (saved with the world).
pub fn save(host: &mut dyn ServerHost, state: &mut State) {
    let _ = persist(host, state);
}

pub(crate) fn persist(host: &mut dyn ServerHost, state: &mut State) -> bool {
    SAVE_KEY.get().is_some_and(|save| save_to(save, host, state))
}

pub(super) fn save_to(save: &AttachmentKey<Compound>, host: &mut dyn ServerHost, state: &mut State) -> bool {
    // Not loaded yet: what the world saved is unknown, so it must not be replaced.
    if !state.loaded {
        return false;
    }
    for camp in &mut state.camps {
        camp.stash_removals();
    }
    let json = camp::encode_all(&state.camps);
    let mut data = Compound::new();
    data.insert(key("json"), Tag::ByteArray(json.into_bytes()));
    let mut cargo = Compound::new();
    for (uuid, c) in &state.cargo {
        let list: Vec<Tag> = c.stacks.iter().filter_map(|s| s.to_nbt(host)).map(Tag::Compound).collect();
        if !list.is_empty() {
            cargo.insert(key(&format!("{uuid:032x}")), Tag::List(list));
        }
    }
    data.insert(key("cargo"), Tag::Compound(cargo));
    let mut stowed = Compound::new();
    for (uuid, c) in &state.cargo {
        if let Some(nbt) = c.stowed_ranged.as_ref().and_then(|resource| resource.to_stack(1)).and_then(|stack| stack.to_nbt(host)) {
            stowed.insert(key(&format!("{uuid:032x}")), Tag::Compound(nbt));
        }
    }
    data.insert(key("stowed_ranged"), Tag::Compound(stowed));
    let mut away = Compound::new();
    for (uuid, c) in &state.cargo {
        if let Some(entity) = &c.entity {
            away.insert(key(&format!("{uuid:032x}")), Tag::Compound(entity.clone()));
        }
    }
    data.insert(key("away_entities"), Tag::Compound(away));
    let mut pending = Compound::new();
    for (uuid, record) in &state.pending_cargo {
        if let Some(nbt) = record.stack.to_nbt(host) {
            pending.insert(key(&format!("{uuid:032x}")), Tag::Compound(nbt));
        }
    }
    data.insert(key("pending_cargo"), Tag::Compound(pending));
    // TS4: the placed-part ledger
    data.insert(key("parts"), Tag::ByteArray(super::part_block::encode().into_bytes()));
    // CFG-rules
    data.insert(key("rules"), Tag::ByteArray(state.rules.encode().into_bytes()));
    // FACTIONS-EVO WS: the evolution lives in `world.json`; the attachment keeps it only until that is written.
    super::regions::save(&*host, state);
    if state.world_written.is_empty() {
        data.insert(key("evolution"), Tag::ByteArray(state.evolution.encode().into_bytes()));
    }
    // ANIMALS
    data.insert(key("next_colony"), Tag::Int(state.next_colony as i32));
    // MAP
    data.insert(key("visited"), Tag::ByteArray(crate::core::map::encode_visited(&state.visited).into_bytes()));
    data.insert(key("discovered_colonies"), Tag::ByteArray(crate::core::map::encode_discovered(&state.discovered_colonies).into_bytes()));
    // MOBS G6
    data.insert(key("elder_deaths"), Tag::ByteArray(crate::core::mobs::dangers::encode_elders(&state.elder_deaths).into_bytes()));
    // VILLAGES-V1
    data.insert(key("villages"), Tag::ByteArray(state.villages.encode().into_bytes()));
    // VILLAGES-V2
    save_strays(&mut data, state);
    super::contribution_refunds::save(&mut data, state);
    super::actor_reservations::save(&mut data, state);
    for (name, tag) in state.preserved.iter() {
        data.insert(name.clone(), tag.clone());
    }
    if let Err(e) = save.set(host, Holder::Level, data) {
        log::warn!("Foundry Settlements: saving the camps failed: {e:?}");
        state.dirty = true;
        return false;
    }
    state.dirty = false;
    true
}

fn load_strays(data: &Compound, state: &mut State) {
    if let Some(strays) = section(data, "strays", state, crate::core::strays::decode) {
        state.strays = strays;
    }
    if let Some(Tag::Byte(told)) = data.get(&key("villages_converted")) {
        state.villages_converted = *told != 0;
    }
}

fn save_strays(data: &mut Compound, state: &State) {
    data.insert(key("strays"), Tag::ByteArray(crate::core::strays::encode(&state.strays).into_bytes()));
    data.insert(key("villages_converted"), Tag::Byte(i8::from(state.villages_converted)));
}

#[cfg(test)]
mod reentrancy_tests {
    use super::*;

    #[test]
    fn old_save_without_cargo_starts_empty() {
        let state = State::default();
        assert!(state.cargo.is_empty());
        let cargo = Cargo::default();
        assert!(cargo.stacks.is_empty());
        assert!(cargo.inv_overflow().is_empty());
    }

    #[test]
    fn fifteen_slot_cargo_saves_reloads_and_migrates_empty_old_save() {
        use mod_api::testing::{FakeHost, install_attachment_fixture};
        use mod_api::prelude::ItemsHost;

        let mut host = FakeHost::new();
        let save = install_attachment_fixture("foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
        let stone_id = Identifier::parse("minecraft:stone").unwrap();
        let sword_id = Identifier::parse("minecraft:diamond_sword").unwrap();
        host.registries.resolve_items(vec![stone_id.clone(), sword_id.clone()]).unwrap();
        host.registries.item_component("minecraft:diamond_sword", "minecraft:max_stack_size", Tag::Int(1));
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&stone_id).unwrap()));
        let sword = ItemResource::of(&ItemStack::of(host.item_key(&sword_id).unwrap()));

        let mut old_data = Compound::new();
        let mut camp = camp::Camp::new(7, "Home", [0, 64, 0]);
        camp.enlist(42, "Ada", 0);
        old_data.insert(key("json"), Tag::ByteArray(camp::encode_all(&[camp.clone()]).into_bytes()));
        save.set(&mut host, Holder::Level, old_data).unwrap();
        let mut migrated = State::default();
        load_from(&save, &mut host, &mut migrated);
        assert!(migrated.loaded);
        assert!(migrated.cargo.is_empty());

        let mut state = State { loaded: true, camps: vec![camp], ..State::default() };
        let cargo = state.cargo.entry(42).or_default();
        assert_eq!(cargo.inv_add(&host, &stone.to_stack(14 * 64).unwrap()), 14 * 64);
        assert_eq!(cargo.inv_add(&host, &sword.to_stack(1).unwrap()), 1);
        assert_eq!(cargo.inv_free(&host, &stone), 0);
        assert!(save_to(&save, &mut host, &mut state));

        let mut reloaded = State::default();
        load_from(&save, &mut host, &mut reloaded);
        let back = reloaded.cargo.get(&42).expect("cargo saved");
        assert_eq!(back.stacks.len(), Cargo::SLOTS);
        assert_eq!(back.inv_count(&stone), 14 * 64);
        assert_eq!(back.inv_count(&sword), 1);
        assert_eq!(back.inv_free(&host, &stone), 0);
        assert!(back.inv_overflow().is_empty());
    }

    #[test]
    fn an_entity_kept_for_a_caravan_survives_an_attachment_reload() {
        use mod_api::testing::{FakeHost, install_attachment_fixture};

        let mut host = FakeHost::new();
        let save = install_attachment_fixture("foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
        let mut state = State { loaded: true, ..State::default() };
        let mut entity = Compound::new();
        entity.insert(key("id"), Tag::String(key("minecraft:donkey")));
        entity.insert(key("ChestedHorse"), Tag::Byte(1));
        state.cargo.entry(u128::MAX - 3).or_default().entity = Some(entity.clone());
        assert!(save_to(&save, &mut host, &mut state));

        let mut reloaded = State::default();
        load_from(&save, &mut host, &mut reloaded);
        assert_eq!(reloaded.cargo.get(&(u128::MAX - 3)).and_then(|c| c.entity.clone()), Some(entity));

        // Restored: the next save forgets it.
        reloaded.cargo.get_mut(&(u128::MAX - 3)).unwrap().entity = None;
        assert!(save_to(&save, &mut host, &mut reloaded));
        let mut after = State::default();
        load_from(&save, &mut host, &mut after);
        assert!(after.cargo.values().all(|c| c.entity.is_none()));
    }

    #[test]
    fn spent_totem_cargo_stays_spent_after_immediate_attachment_reload() {
        use mod_api::testing::{FakeHost, install_attachment_fixture};
        use mod_api::prelude::ItemsHost;

        let mut host = FakeHost::new();
        let save = install_attachment_fixture("foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
        let totem = Identifier::parse("minecraft:totem_of_undying").unwrap();
        host.registries.resolve_items(vec![totem.clone()]).unwrap();
        let mut state = State { loaded: true, ..State::default() };
        let mut camp = camp::Camp::new(7, "Home", [0, 64, 0]);
        camp.enlist(42, "Ada", 0);
        state.camps.push(camp);
        state.cargo.entry(42).or_default().stacks.push(ItemStack::of(host.item_key(&totem).unwrap()));
        assert!(save_to(&save, &mut host, &mut state));

        state.cargo.get_mut(&42).unwrap().take_one(&host, "minecraft:totem_of_undying").unwrap();
        state.dirty = true;
        assert!(save_to(&save, &mut host, &mut state));
        let mut reloaded = State::default();
        load_from(&save, &mut host, &mut reloaded);

        assert!(reloaded.loaded);
        assert!(reloaded.camps[0].by_uuid(42).is_some());
        assert!(reloaded.cargo.get(&42).is_none_or(|cargo| cargo.stacks.is_empty()));
    }

    /// A kill fired from inside a command or the tick re-enters the hooks on the thread that holds the state:
    /// `try_with_state` must answer `None` there, not block (the round-106 `/foundry body hit` hang).
    #[test]
    fn a_hook_inside_the_held_state_defers_instead_of_deadlocking() {
        let _q = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let inner = with_state(|_| {
            let seen = try_with_state(|_| ()).is_none();
            note_hurt(ColonistHurt::simple(1, 0, "minecraft:generic".into(), 3.0));
            defer_death(PendingDeath { uuid: 7, pos: None, cause: "test".into(), gear: Vec::new(), killer: None });
            seen
        });
        assert!(inner, "the state is held, so the hook must not lock it again");
        assert_eq!(take_deferred_hurts().iter().filter(|h| h.victim == 1 && h.fin == 3.0).count(), 1);
        assert!(take_deferred_deaths().iter().any(|d| d.uuid == 7));
        assert!(try_with_state(|_| ()).is_some(), "free again once the outer call returns");
    }

    #[test]
    fn strays_and_old_saves_round_trip_through_state_nbt() {
        use crate::core::Work;
        use crate::core::strays::{Stray, StrayKind, remove};

        let mut old_state = State::default();
        load_strays(&Compound::new(), &mut old_state);
        assert!(old_state.strays.is_empty());
        assert!(!old_state.villages_converted);

        let mut state = State::default();
        state.strays.push(Stray {
            uuid: 0x1234_5678_9abc_def0_0fed_cba9_8765_4321,
            name: "Bob".into(),
            what: StrayKind::Settler { skill: Work::Farm, level: 4 },
            dimension: "minecraft:overworld".into(),
            named: true,
        });
        state.strays.push(Stray {
            uuid: 0x42,
            name: "Marek".into(),
            what: StrayKind::Trader,
            dimension: "minecraft:the_nether".into(),
            named: false,
        });
        state.villages_converted = true;
        let mut data = Compound::new();
        save_strays(&mut data, &state);

        let mut loaded = State::default();
        load_strays(&data, &mut loaded);
        assert_eq!(loaded.strays, state.strays);
        assert!(loaded.villages_converted);

        assert!(remove(&mut loaded.strays, 0x42));
        let mut after_remove = Compound::new();
        save_strays(&mut after_remove, &loaded);
        let mut reloaded = State::default();
        load_strays(&after_remove, &mut reloaded);
        assert_eq!(reloaded.strays.len(), 1);
        assert_eq!(reloaded.strays[0].name, "Bob");
    }
}

#[cfg(test)]
mod cargo_tests {
    include!("cargo_tests.rs");
}

#[cfg(test)]
#[path = "state_load_tests.rs"]
mod state_load_tests;
