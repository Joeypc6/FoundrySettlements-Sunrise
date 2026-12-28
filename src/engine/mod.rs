//! The Sunrise adapter: every `mod_api` call the mod makes is in this module, so an engine API change
//! (a Sunrise API change) touches only here. `crate::core` sees the game through `core::World` alone.
//!
//! - `state`: camps, cargo and walk targets in memory; saved as one level attachment.
//! - `world`: `core::World` over the level (blocks, containers, scoped fake-player actions).
//! - `commands`: `/foundry`, the first camp's control surface.
//! - here: the tick driver, the colonist entity's setup and its brain behavior.

pub mod ae2_net;
mod net_terminal;
pub mod animals;
pub mod ae2;
pub mod backstories;
pub mod battery;
pub mod bench;
pub mod big_beds;
mod area_commands;
mod bill_commands;
mod tonic_commands;
mod quest_commands;
pub mod butcher_table;
pub mod build_contribution;
mod bed_preflight;
pub mod data_tabs;
pub mod workstation_rule;
pub mod double_bed;
pub mod drops;
pub mod container_sweeps;
mod contribution_refunds;
pub mod buildings;
pub mod caravan_commands;
pub mod burns;
pub mod children;
mod action_poses;
mod bow_ammo;
mod crossbow;
mod hand_release;
pub(crate) use crossbow::projectile_joined as crossbow_arrow_joined;
pub mod shots;
pub mod gear;
pub mod bow_identity;
mod limp;
pub mod citizens;
pub mod wound_wire;
mod wound_debug;
mod wound_face;
mod wound_layers;
mod wound_render;
mod wound_runs;
mod mob_face;
mod mob_shapes;
mod mob_skins;
pub mod mob_wounds;
pub mod climate;
pub mod commands;
pub mod corpse_render;
pub mod crops;
// REPAIR-RP2
pub mod damage;
pub mod defence_commands;
pub mod defences;
pub mod deconstruct;
// FACTIONS-EVO WS
pub mod events;
pub mod wild;
pub mod event_structures;
pub mod evolution;
pub mod regions;
pub mod river_flood;
mod event_marks;
// FACTIONS-EVO S2
pub mod discovery;
pub mod draft;
// FACTIONS-EVO S3
pub mod faction_npcs;
// FACTIONS-EVO S4
pub mod colony_build;
// FILTH-FL1
pub mod filth;
pub mod fire;
pub mod food;
pub mod freezer;
pub mod gore;
pub mod gore_client;
pub mod blood_drops;
pub mod graves;
pub mod guide_pages;
pub mod wood_ask;
pub mod craft_ask;
pub mod loom;
mod arcana;
mod smithing;
pub mod colonist_requests;
pub mod mine_ask;
pub mod health;
pub mod armour_data;
pub mod damage_types;
pub mod unarmed;
pub mod weapon_profiles;
pub mod horse_nav;
pub mod hitscan;
pub mod huts;
pub mod infest;
pub mod jade;
pub mod keys;
pub mod lids;
pub mod machine_data;
pub mod frontier;
pub mod lights;
pub mod map;
pub mod materials;
pub mod markers;
pub mod mobs;
pub mod carryon;
pub mod ores;
pub mod zone_tool;
// RAIDS: one engine file per slice.
pub mod kidnap_world;
pub mod prison_camp_world;
pub mod rumour_world;
pub mod raid_damage;
pub mod raider_body;
// RAIDS-R4B
pub mod raid_fire;
pub mod raid_world;
pub mod raider_goals;
pub mod raider_render;
pub mod raiders;
pub mod revival;
pub mod perish;
pub mod lang;
pub mod part_block;
pub mod part_item;
pub mod legacy_bodies;
pub mod legacy_sweep;
pub mod part_player;
pub mod iron_doors;
mod item_slots;
pub mod pathing;
pub mod placement;
pub mod power;
pub(crate) mod potion_execution;
pub(crate) mod actor_reservations;
pub mod preview;
pub mod prone;
pub mod recipes;
pub mod resync;
pub mod comms;
pub mod pod_launcher;
pub mod endgame;
pub mod roads;
pub mod roof_collapse;
pub mod rooms;
pub mod ruin_vaults;
/// SCALE2 (#865): `/foundry perf` and `/foundry cap`.
pub mod scheduler;
pub mod screens;
pub mod sculpture_keep;
pub mod sculpture_stack;
mod seen;
pub mod stack_quality;
pub mod taint;
pub mod stack_limits;
pub mod state;
mod still;
pub mod titles;
pub mod colonist_titles;
/// SCALE1 (#864): paused settlements and slept-away nights.
pub mod timing;
pub mod townhall;
pub mod turned;
pub mod tutorial;
pub mod vehicle_nav;
mod vehicle_stock;
// VILLAGES-V1 / V2
pub mod village_convert;
pub mod village_extras;
pub mod village_infect;
pub mod village_trade;
pub mod villages;
pub mod window;
pub mod world;
mod weapon_stats;
#[cfg(test)]
mod reentry_tests;
#[cfg(test)]
mod window_c_tests;
#[cfg(test)]
mod window_d_tests;

use crate::core::ColonistId;
use crate::core::scheduler::{Laps, Part};
use crate::{tr, trx};
use mod_api::*;
use state::{steering, with_state};
use std::cell::RefCell;
use std::collections::HashMap;

pub const COLONIST: &str = "foundry_settlements:colonist";
pub const COLONIST_TEMPLATE: &str = "minecraft:villager";
/// Camps live in the overworld for the first milestone (level attachments address the host's
/// current dimension).
pub const DIMENSION: &str = "minecraft:overworld";
/// Ticks between saves of the camp attachment.
const SAVE_EVERY: u64 = 200;

/// Keeps the brain's walk target on the camp's destination, or on the colonist itself while `pathing` walks it.
#[derive(Default)]
pub struct FollowOrder;

impl Behavior for FollowOrder {
    fn name(&self) -> &'static str {
        "FoundryFollowOrder"
    }
    fn check_extra_start_conditions(&mut self, cx: &mut BehaviorCx<'_>) -> bool {
        steering(cx.mob().entity()).is_some()
    }
    fn can_still_use(&mut self, cx: &mut BehaviorCx<'_>) -> bool {
        steering(cx.mob().entity()).is_some()
    }
    fn tick(&mut self, cx: &mut BehaviorCx<'_>) {
        let entity = cx.mob().entity();
        if let Some((mut at, speed)) = steering(entity) {
            // On its own path the brain's target is where it already is, so its walk sink stays out.
            if pathing::following(entity) {
                at = entity.position(cx.host()).map_or(at, crate::core::camp::block_of);
            }
            cx.set_walk_target(at, speed, 1);
        }
    }
}

/// Overrules the villager's panic walk-away (#192): only the colony's hostility response moves a colonist.
#[derive(Default)]
pub struct HoldGround;

impl Behavior for HoldGround {
    fn name(&self) -> &'static str {
        "FoundryHoldGround"
    }
    // `can_still_use` stays false so `stop` runs this same brain tick, after panic's own walk targets were set.
    fn stop(&mut self, cx: &mut BehaviorCx<'_>) {
        let entity = cx.mob().entity();
        if steering(entity).is_none() {
            if let Some(at) = entity.position(cx.host()) {
                cx.set_walk_target(crate::core::camp::block_of(at), 0.5, 1);
            }
        }
    }
}

/// The colonist entity type's Part.
pub struct ColonistPart;

#[mod_api::sunrise_part]
impl EntityPart for ColonistPart {
    fn register_behaviors(&self, _host: &mut dyn ServerHost, event: &mut RegisterBehaviorsEvent<'_, '_>) {
        if let Err(e) = event.behaviors.add(Activity::Core, 0, 1, 1_000_000, &[], FollowOrder) {
            log::error!("Foundry Settlements: the colonist's walk behavior was refused: {e}");
        }
        if let Err(e) = event.behaviors.add(Activity::Panic, 0, 1, 1, &[], HoldGround) {
            log::error!("Foundry Settlements: the colonist's panic override was refused: {e}");
        }
    }
}

pub(crate) fn declare_colonist_attributes(r: &mut dyn EntityAttributesRegistrar) {
    // Without a declared attribute row, Sunrise's equipment tick logs UnknownEntity every tick.
    let _ = r.declare_entity_attributes(COLONIST, COLONIST_TEMPLATE, Vec::new());
}

pub fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    state::register(r);
    hitscan::debug::register(r);
    gore::register(r);
    screens::register(r);
    revival::register(r);
    citizens::register(r);
    corpse_render::register(r);
    mob_wounds::register(r);
    action_poses::register(r);
    limp::register(r);
    townhall::register(r);
    keys::register(r);
    draft::register(r);
    huts::register(r);
    bench::register(r);
    net_terminal::register(r);
    butcher_table::register(r);
    climate::register(r);
    freezer::register(r);
    preview::register(r);
    build_contribution::register(r);
    placement::register(r);
    double_bed::register(r);
    big_beds::register(r);
    deconstruct::register(r);
    zone_tool::register(r);
    stack_limits::register(r);
    stack_quality::register(r);
    taint::register(r);
    battery::register(r);
    part_item::register(r);
    part_block::register(r);
    sculpture_keep::register(r);
    bow_identity::register(r);
    part_player::register(r);
    raiders::register(r);
    raider_goals::register(r);
    mobs::constructs::register(r);
    filth::register(r);
    roads::register(r);
    // FIRE-F2
    fire::register(r);
    event_marks::register(r);
    defences::register(r);
    pod_launcher::register(r);
    burns::register(r);
    power::register(r);
    lights::register(r);
    river_flood::register(r);
    food::register(r);
    map::register(r);
    graves::register(r);
    animals::register(r);
    infest::register(r);
    mobs::register(r);
    carryon::register(r);
    ae2::register(r);
    ores::register(r, cx);
    declare_colonist_attributes(r);
    r.entity_part(COLONIST, ColonistPart);
}

/// A colonist joined the level: a nitwit (no trades or job sites), persistent, named.
pub fn colonist_joined(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(m) = host.merchant(entity) {
        let _ = m.set_profession(host, "minecraft:nitwit");
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
        let _ = mob.set_can_open_doors(host, true);
        let _ = mob.set_can_pass_doors(host, true);
    }
    kidnap_world::joined(host, entity);
    // A colonist loaded back may be struck before the camp's next tick.
    if let Some(uuid) = entity.uuid(host) {
        if state::try_with_state(|s| s.camps.iter().any(|c| c.protects(uuid))) == Some(true) {
            set_protected(entity.id().get() as i32, true);
        }
    }
}

/// Colonists' damage traits by entity id (Tough, Delicate, Nimble), refreshed every tick for the
/// damage hook, which only has the hit entity's id.
static HITS: std::sync::Mutex<Option<HashMap<i32, (f32, f32)>>> = std::sync::Mutex::new(None);

/// Whether all damage to an entity of `kind` is cancelled: a paused world runs no body system for colonists.
pub fn colonist_shielded(kind: &str) -> bool {
    kind == COLONIST && state::paused()
}

/// A colonist is built on the villager: refused mob griefing, it leaves lying items (the feed it laid out) and crops alone.
pub fn colonist_griefing(host: &dyn Host, event: &mut EntityMobGriefingEvent) {
    if event.can_grief {
        event.can_grief = colonist_may_grief(&kind_of(host, event.entity));
    }
}

fn colonist_may_grief(kind: &str) -> bool {
    kind != COLONIST
}

/// A colonist is hit: its traits scale the damage, or it dodges.
pub fn colonist_damage(entity: i32, damage_type: &str, health: Option<f32>, container: &mut mod_api::DamageContainer<'_>) {
    // A dodge roll: a counter through a multiplicative hash (hits are rare; no level random needed).
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let roll = (n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32;
    let mut dmg = container.new_damage();
    if let Some((mult, dodge)) = HITS.lock().ok().and_then(|h| h.as_ref().and_then(|h| h.get(&entity).copied())) {
        dmg = if roll < dodge { 0.0 } else { dmg * mult };
    }
    // While the body lives the entity keeps at least 1 health: only the body ends a colonist.
    if let Some(hp) = health.filter(|_| death_held(entity, damage_type)) {
        dmg = crate::core::downed::clamp_hit(dmg, hp);
    }
    if (dmg - container.new_damage()).abs() > f32::EPSILON {
        let _ = container.set_new_damage(dmg);
    }
}

/// Entities whose body lives (set by `World::protect_from_death`): their lethal hits are clamped and
/// their death is cancelled.
static PROTECTED: std::sync::Mutex<Option<std::collections::HashSet<i32>>> = std::sync::Mutex::new(None);

pub fn set_protected(entity: i32, on: bool) {
    if let Ok(mut p) = PROTECTED.lock() {
        let p = p.get_or_insert_with(Default::default);
        if on {
            p.insert(entity);
        } else {
            p.remove(&entity);
        }
    }
}

pub fn is_protected(entity: i32) -> bool {
    PROTECTED.lock().ok().is_some_and(|p| p.as_ref().is_some_and(|p| p.contains(&entity)))
}

/// Whether a blow of `damage_type` is held short of the entity's death: its body lives and decides.
pub fn death_held(entity: i32, damage_type: &str) -> bool {
    crate::core::downed::cancel_death(is_protected(entity), crate::core::downed::bypasses_body(damage_type))
}

pub fn reset_protected() {
    if let Ok(mut p) = PROTECTED.lock() {
        *p = None;
    }
}

/// The entity's death backstop: while the body lives (it is protected), heal it back to the floor and
/// say the death is cancelled.
pub fn colonist_death_vetoed(host: &mut dyn ServerHost, entity: EntityRef, damage_type: &str) -> bool {
    if !death_held(entity.id().get() as i32, damage_type) {
        set_protected(entity.id().get() as i32, false);
        return false;
    }
    if let Some(living) = host.living(entity) {
        let max = living.max_health(&*host).unwrap_or(20.0);
        let _ = living.set_health(host, (crate::core::downed::ENTITY_FLOOR * max).max(1.0));
    }
    true
}

/// The overworld's tick: load once, run every camp, save now and then.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    filth::learn_species(&*host);
    // VILLAGES-V2 (R3): infection/cure tick runs before villages::drain on every level.
    if let Some(time) = level.game_time(&*host) {
        hitscan::debug::sync(host, level, time.max(0) as u64);
    }
    village_infect::tick(host, level);
    // VILLAGES-V1: every level's joins, before the overworld-only return
    villages::drain(host, level);
    if host.level(DIMENSION) != Some(level) {
        // Mobs here are hurt and marked too (#220-#224).
        animals::downed::away_tick(host, level);
        if let Some(time) = level.game_time(&*host) {
            mob_wounds::sync(host, level, time.max(0) as u64);
            limp::sync(host, level, time.max(0) as u64);
            action_poses::sync(host, level);
        }
        return;
    }
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    // Before any drive is asked about a cold cell.
    mod_api::if_installed!(host, ae2, {
        ae2::ensure_registered();
    });
    horse_nav::load_recovery(host, level);
    // REPAIR-RP2
    damage::set_now(time);
    run_deferred(host);
    event_structures::run_queued_functions(host);
    resync::tick(host);
    screens::flush(host, time);
    tutorial::level_tick(host, level, time);
    lids::tick(host, level, time);
    let day = level.day_time(&*host).unwrap_or(0).rem_euclid(24000);
    let night = (13000..23000).contains(&day);
    let mut village_writes = Vec::new();
    let mut defence_effects = Vec::new();
    with_state(|state| {
        let mut laps = Laps::start();
        if !state.loaded {
            state::load(host, state);
            if state.loaded {
                townhall::refresh(&state.camps);
                // Jade's colonist lines, when Jade is installed.
                mod_api::if_installed!(host, jade, {
                    jade::register();
                });
            }
        }
        // VILLAGES-V1: before the no-camp return
        village_writes = villages::sync(&*host, state);
        // FACTIONS-EVO WS: `world.json`, the faction clock, the queued inputs and whether a day ended.
        let mut day_ended = false;
        if state.loaded && regions::load(&*host, state) {
            if let Some(seed) = level.seed(&*host).map(|s| s as u64) {
                if state.roster.as_ref().is_none_or(|r| r.seed != seed) {
                    state.roster = Some(crate::core::diplomacy::Roster::for_world(seed, state.camps.iter().map(|c| &c.factions)));
                }
            }
            crate::core::world_file::advance_clock(&mut state.faction_clock, &mut state.clock_seen, time, state.rules.debug_faction_speed);
            evolution::drain(state);
            let forced = std::mem::take(&mut state.end_day_now);
            day_ended = state.evolution.new_day(time) || forced;
        }
        // TS4: placed parts and the parts and food in inventories (every pass), with or without a camp.
        part_block::set_now(time);
        part_block::set_cap(state.rules.max_placed_parts);
        food::publish(host, &state.rules);
        crops::publish(&state.rules);
        ores::ensure_loaded(&*host);
        ores::publish_difficulty(level.difficulty(&*host));
        if state.loaded {
            timing::level_tick(host, level, state, time);
        }
        if state.loaded && time % 200 == 0 {
            crops::publish_climates(&*host, level, &state.camps, time);
        }
        if state.loaded && time % crate::core::part_spoil::PASS == 0 {
            part_block::placed_pass(host, level, state, time);
            part_player::pass(host, level, state, time);
            legacy_sweep::pass(host, level, state, time);
            ae2::pass(host, level, state, time);
        }
        if state.loaded {
            laps.lap(Part::Other);
            animals::level_tick(host, level, state, time);
            laps.lap(Part::Animals);
            infest::level_tick(host, level, state, time);
            laps.lap(Part::Infestations);
            mobs::level_tick(host, level, state, time);
            wild::publish(&*host, level, &state.camps);
            laps.lap(Part::Mobs);
            power::level_tick(host, level, state, time);
            // NET6: after the grid took this tick's block changes.
            ae2_net::level_tick(host, level, &mut state.power, time);
            laps.lap(Part::Power);
            battery::recover_shipments(host, level, state, time);
            lights::level_tick(state, time);
        }
        if state.loaded {
            ruin_vaults::level_tick(host, level, state, time, night);
        }
        // Event fluids end on their own, even while the camps can't be read.
        river_flood::level_tick(host, level, state, time);
        // Deaths the hooks saw while a command or a tick held the state (includes strays with no camp).
        for death in state::take_deferred_deaths() {
            apply_death(host, state, &death, Some(level), time);
        }
        if state.camps.is_empty() {
            if day_ended {
                end_day(host, state, &[]);
            }
            if time % SAVE_EVERY == 0 || state.dirty {
                regions::save(&*host, state);
            }
            // RAIDS-R4B
            raid_fire::sync(state.rules.arson, &state.camps);
            // REPAIR-RP2
            damage::publish(&state.camps);
            // No camp saves the level attachment: the placed-part ledger does (its rot moves every pass), and a
            // world-wide change by command (rules, evolution) does at once.
            if state.loaded && (state.dirty || !part_block::rows().is_empty() && (time >= state.last_save + SAVE_EVERY || time < state.last_save)) {
                state.last_save = time;
                state::save(host, state);
            }
            laps.lap(Part::Other);
            scheduler::end_tick(&laps.spent);
            return;
        }
        let now = time;
        state.hurts.extend(state::take_deferred_hurts());
        for hurt in std::mem::take(&mut state.hurts) {
            let Some(uuid) = host.entity(hurt.victim).and_then(|e| e.uuid(host)) else { continue };
            let (by, player, attacker_kind) = match host.entity(hurt.attacker.max(0) as u32).filter(|_| hurt.attacker > 0) {
                Some(e) => {
                    let kind = kind_of(host, e);
                    let player = if kind == "minecraft:player" { e.uuid(host) } else { None };
                    (kind.clone(), player, Some(kind))
                }
                None => (hurt.damage.clone(), None, None),
            };
            let amount = hurt.fin.max(hurt.raw);
            let aim = match attacker_kind.as_deref() {
                _ if hurt.hand.is_some() => hurt.hand.and_then(|id| crate::core::body_armour::colonist_aim(&state.camps, id)),
                Some("minecraft:player") | None => None,
                Some(COLONIST) => host.entity(hurt.attacker.max(0) as u32).and_then(|e| e.uuid(host)).and_then(|id| crate::core::body_armour::colonist_aim(&state.camps, id)),
                Some(kind) => Some(crate::core::body_armour::npc_aim(kind)),
            };
            let from = host.entity(hurt.attacker.max(0) as u32).filter(|_| hurt.attacker > 0).and_then(|e| e.position(host));
            let height = host.entity(hurt.attacker.max(0) as u32).filter(|_| hurt.attacker > 0).and_then(|e| {
                let victim = host.entity(hurt.victim)?.bounding_box(host)?;
                crate::core::body::standing_height(e.bounding_box(host)?, victim)
            });
            if hurt.fin > 0.0 || (hurt.part.is_some() && hurt.raw > 0.0) {
                weapon_profiles::note_weapon(&*host, hurt.weapon);
                let weapon = hurt.weapon.and_then(|k| k.id(&*host).map(str::to_owned));
                world::note_colonist_hit(uuid, crate::core::Hit { height, aim, from, ..hurt.into_hit(weapon, attacker_kind) });
            }
            for camp in &mut state.camps {
                if let Some(id) = camp.by_uuid(uuid) {
                    camp.attacked(id, &by, player, amount, now);

                }
            }
        }
        // REPAIR-RP2: before the camps run (see `damage::drain`).
        damage::drain(host, level, state);
        iron_doors::settle(host, level, time, &state.camps, &pathing::walkers());
        let hands = host.fake_player(level, FAKE_UUID, "FoundryCrew");
        if hands.is_none() {
            log::warn!("foundry: no fake player for the overworld this tick");
        }
        if time % 20 == 0 {
            let present: Vec<u128> = host.players().server_players().into_iter().map(|p| p.uuid()).collect();
            let online = |players: &[u128]| players.iter().any(|p| present.contains(p));
            if crate::core::pvp::tick(&mut state.camps, &state.rules, &online, time) {
                state.dirty = true;
                let shown = state.screens.iter().filter(|(_, open)| open.screen == crate::core::screens::Screen::Camp);
                state.redraw.extend(shown.map(|(&uuid, open)| (uuid, open.camp.clone(), open.screen, 0)));
            }
            comms::watch(state);
            if crate::core::comms::tick(&mut state.camps, &online, time) {
                state.dirty = true;
                townhall::refresh(&state.camps);
                comms::redraw(state);
            }
        }
        let mut camps = std::mem::take(&mut state.camps);
        // VILLAGES-V2: adopt loaded overworld strays every SCAN ticks, outside Camp::trade_tick.
        if time % crate::core::traders::SCAN == 0 && !state.strays.is_empty() {
            let mut w = world::SunriseWorld { traversal: Default::default(),
                host: RefCell::new(&mut *host),
                level,
                entities: HashMap::new(),
                cargo: &mut state.cargo,
                known: RefCell::new(&mut state.creatures),
                uuids: HashMap::new(),
                hands,
                time,
                night,
                power: None,
            };
            if crate::core::strays::adopt(&mut state.strays, &mut camps, &mut w, time) > 0 {
                state.dirty = true;
            }
        }
        // DEF: its hits land once the state is free.
        let defence_notes = defences::take_notes();
        {
            let mut w = world::SunriseWorld { traversal: Default::default(),
                host: RefCell::new(&mut *host),
                level,
                entities: HashMap::new(),
                cargo: &mut state.cargo,
                known: RefCell::new(&mut state.creatures),
                uuids: HashMap::new(),
                hands,
                time,
                night,
                power: None,
            };
            state.dirty |= !defence_notes.is_empty();
            defence_effects = crate::core::defences::step(&mut camps, &mut w, defence_notes, time);
            state.dirty |= defence_effects.iter().any(crate::core::defences::Effect::is_lasting);
        }
        // Each site sees what its sister sites (same leader) are short of, for couriers.
        let exports: Vec<(u128, std::sync::Arc<crate::core::camp::Sister>)> = camps.iter().filter_map(|c| c.export().map(|s| (c.owner, s.into()))).collect();
        let mut out = Vec::with_capacity(camps.len());
        // FIRE-F1: the record cap and the block writes are per world.
        let mut fire_records: usize = camps.iter().map(|c| c.fires.fires.len()).sum();
        let mut fire_writes = crate::core::fire::WRITES_PER_TICK;
        // FILTH-FL1: the new-filth writes and the waiting queue are per world.
        let mut filth_queued: usize = camps.iter().map(|c| c.rt.filth.queue.len()).sum();
        let mut filth_writes = crate::core::filth::WRITES_PER_TICK;
        // FILTH-FL2 / NEW-BLOOD1: what the death, explosion and combat-hit hooks queued.
        let (deaths, explosions) = (filth::take_deaths(), filth::take_explosions());
        let combat_hits: Vec<(String, crate::core::Pos, String, f32)> = filth::take_combat_hits()
            .into_iter()
            .filter_map(|(eid, kind, damage_type, amount)| {
                let entity = host.entity(eid)?;
                if entity.level(&*host) != Some(level) {
                    return None;
                }
                let at = crate::core::filth_sources::feet_cell(entity.position(&*host)?);
                Some((kind, at, damage_type, amount))
            })
            .collect();
        let mut allies = crate::core::caravan_trade::allies(&camps).into_iter();
        for i in 0..camps.len() {
            let enemies = if camps[i].carries_launcher() { crate::core::event_scope::enemy_players(&camps, i) } else { Default::default() };
            camps[i].rt.gear.enemies = enemies;
        }
        let mut friends = crate::core::caravan_trade::friends(&camps).into_iter();
        let lands: Vec<(u32, crate::core::Pos, i32)> = camps.iter().map(|c| (c.colony_id, c.hall.unwrap_or(c.center), c.claim_radius)).collect();
        // FIRE-F2: what the fire hooks queued, by the camp whose ground it is.
        let mut fire_asks = fire::take(&camps).into_iter();
        // RAIDS-R4B: burning raider arrow hits inside claims.
        let mut raid_arrow_hits = raid_fire::take_hits(&camps).into_iter();
        let mut smoke = fire::smoke_budget();
        let mut days = Vec::new();
        // W1-abandoned: online players in the overworld, for manager-in-range checks.
        let online_managers: Vec<(u128, crate::core::Pos)> = host
            .players()
            .server_players()
            .into_iter()
            .filter_map(|p| {
                if p.level(&*host) != Some(level) {
                    return None;
                }
                let pos = p.body(&*host)?.entity().position(&*host)?;
                Some((p.uuid(), [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32]))
            })
            .collect();
        let mut abandon_notices: Vec<crate::core::Line> = Vec::new();
        let mut camp_notices: Vec<(u128, crate::core::Line)> = Vec::new();
        // EV32: one political change per world, applied once every camp has ticked.
        let politics_ready = state.rules.factions_enabled && state.roster.as_ref().is_some_and(|r| crate::core::faction_politics::ready(r, time));
        let mut politics: Option<u64> = None;
        let mut crypt_found = crate::core::sealed_crypt::found(state.crypt_found, &camps);
        // STORY2: raids under way on the server, for its cap.
        let mut raids_on = camps.iter().filter(|c| !c.clock.paused() && c.raids.active.is_some()).count() as u32;
        let mut quest_places: Vec<crate::core::quest_sites::Places> = camps.iter().map(crate::core::quest_sites::Places::of).collect();
        quest_places.push(crate::core::quest_sites::Places::faction_sites(discovery::site_spots()));
        laps.lap(Part::Other);
        // #706: colonies planning craft orders share one tick's slice.
        let planning = camps.iter().filter(|c| !c.clock.paused() && !c.craft_jobs.is_empty()).count() as u32;
        for mut camp in camps {
            if camp.clock.paused() {
                // Its share of what the hooks queued is dropped: nothing burns or gets hurt meanwhile.
                let _ = (allies.next(), friends.next(), fire_asks.next(), raid_arrow_hits.next());
                camp.rt.rules = state.rules.clone();
                camp.rt.managers_in_range = Some(crate::core::abandon::manager_in_range(&camp, &online_managers));
                camp.rt.day_ahead = level.day_time(&*host).unwrap_or(0).max(0) as i64 - time as i64;
                camp.tick_paused(time);
                crypt_found |= camp.trade.events.crypt.is_some();
                abandon_notices.extend(camp.rt.abandon_notice.take());
                ae2_net::terminal_tick(host, level, &mut camp);
                out.push(camp);
                continue;
            }
            camp.rt.laps = Some(Laps::start());
            camp.rt.stagger = Some(camp.colony_id);
            // An unread `world.json` may already say the crypt is taken.
            camp.rt.crypt_elsewhere = (crypt_found || !state.world_loaded) && camp.trade.events.crypt.is_none();
            camp.rt.politics_ready = politics_ready;
            camp.rt.ae2 = ae2_net::installed(&*host);
            camp.rt.craft_plans.share = planning;
            camp.rt.craft_plans.online = Some(host.players().server_players().into_iter().map(|p| p.uuid()).collect());
            camp.rt.caravan.allies = allies.next().unwrap_or_default();
            camp.rt.caravan.friends = friends.next().unwrap_or_default();
            camp.rt.caravan.claims = lands.iter().filter(|l| l.0 != camp.colony_id).map(|l| (l.1, l.2)).collect();
            camp.rt.quests.elsewhere = crate::core::quest_sites::Elsewhere::of(&quest_places, camp.colony_id);
            camp.rt.sisters = exports.iter().filter(|(o, s)| *o == camp.owner && s.name != camp.name).map(|(_, s)| s.clone()).collect();
            let mut entities = HashMap::new();
            let mut uuids = HashMap::new();
            for c in &camp.colonists {
                uuids.insert(c.id, c.uuid);
                if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
                    entities.insert(c.id, e);
                    let (mult, dodge) = (crate::core::traits::damage_mult(&c.traits), crate::core::traits::dodge(&c.traits));
                    if let Ok(mut hits) = HITS.lock() {
                        let hits = hits.get_or_insert_with(HashMap::new);
                        if mult != 1.0 || dodge > 0.0 {
                            hits.insert(e.id().get() as i32, (mult, dodge));
                        } else {
                            hits.remove(&(e.id().get() as i32));
                        }
                    }
                }
            }
            let event_registry = events::get(&*host);
            let mut w = world::SunriseWorld { traversal: camp.colonists.iter().map(|c| (c.id, c.body.traversal())).collect(),
                host: RefCell::new(&mut *host),
                level,
                entities,
                cargo: &mut state.cargo,
                known: RefCell::new(&mut state.creatures),
                uuids,
                hands,
                time,
                night,
                power: Some((&mut state.power, &mut state.dirty)),
            };
            w.keep_hands();
            for (player, work) in std::mem::take(&mut camp.rt.asks.suggest) {
                let note = match crate::core::colony_needs::suggest_spot(&camp, &w, work) {
                    Some(at) => crate::line!("message.foundry_settlements.ask_suggest_spot", "A good place for it: %s %s %s (free ground, no other plot, reachable).", at[0], at[1], at[2]),
                    None => crate::line!("message.foundry_settlements.ask_no_spot", "No free, reachable ground was found near the town hall; pick a place yourself."),
                };
                camp_notices.push((player, note));
            }
            camp_notices.extend(std::mem::take(&mut camp.rt.asks.failed));
            camp.rt.research_speed = state.rules.research_speed;
            camp.rt.trade.event_registry = Some(event_registry);
            // KIDNAP (begin)
            camp.rt.rules = state.rules.clone();
            // KIDNAP (end)
            camp.rt.animal_rules = crate::core::animals::Settings::of(&state.rules);
            camp.rt.infest_rules = crate::core::infest::Settings::of(&state.rules);
            camp.rt.mob_rules = crate::core::mobs::Settings::of(&state.rules);
            // RAIDS: the world's raid rules, and the evolution its `raid_mods` reads.
            camp.rt.raid_settings = crate::core::raids::Settings::of(&state.rules);
            camp.rt.raid_settings.max_raiders = camp.cap_of(crate::core::scheduler::Cap::Raiders) as i32;
            camp.rt.evolution = state.evolution.evolution.factor();
            raids_on -= u32::from(camp.raids.active.is_some());
            camp.rt.raids_elsewhere = raids_on;
            // FIRE-F1
            fire_records -= camp.fires.fires.len();
            // FIRE-F1
            camp.rt.blaze.settings = crate::core::fire::Settings::of(&state.rules);
            // LIGHT1
            camp.rt.lights = crate::core::lights::Settings::of(&state.rules);
            camp.rt.blaze.others = fire_records;
            // FACTIONS-EVO F1: every camp knows the same factions.
            if let Some(roster) = &state.roster {
                roster.apply(&mut camp.factions, camp.trade.legacy_goodwill);
            }
            // REPAIR-RP1
            camp.rt.damage.settings = crate::core::damage::Settings::of(&state.rules);
            // FILTH-FL1
            filth_queued -= camp.rt.filth.queue.len();
            camp.rt.filth.settings = crate::core::filth::Settings::of(&state.rules);
            camp.rt.filth.others = filth_queued;
            camp.rt.filth.allowance = Some(filth_writes);
            camp.filth_events(&mut w, &deaths, &explosions);
            camp.filth_combat_hits(&mut w, &combat_hits);
            // FIRE-F2: ignitions the hooks saw spend the tick's block writes first.
            camp.rt.blaze.spare = Some(fire_writes);
            fire::apply(&mut camp, &mut w, fire_asks.next().unwrap_or_default());
            // RAIDS-R4B
            for hit in raid_arrow_hits.next().unwrap_or_default() {
                crate::core::raid_fire_units::on_arrow_hit(&mut camp, &mut w, hit);
            }
            camp.rt.blaze.allowance = camp.rt.blaze.spare;
            // W1-abandoned
            camp.rt.managers_in_range = Some(crate::core::abandon::manager_in_range(&camp, &online_managers));
            horse_nav::begin_camp(state.rules.horse_riding, state.rules.vehicle_riding);
            camp.lap(Part::Other);
            townhall::with_crew_camp(camp.owner, camp.name.clone(), || camp.tick(&mut w));
            horse_nav::finish_camp(&camp);
            raids_on += u32::from(camp.raids.active.is_some());
            crypt_found |= camp.trade.events.crypt.is_some();
            if let Some(own) = quest_places.iter_mut().find(|p| p.colony == camp.colony_id) {
                *own = crate::core::quest_sites::Places::of(&camp);
            }
            for note in std::mem::take(&mut camp.rt.notices) {
                camp_notices.extend(online_managers.iter().filter(|(player, _)| camp.is_manager(*player)).map(|(player, _)| (*player, note.clone())));
            }
            if let Some(note) = camp.rt.abandon_notice.take() {
                abandon_notices.push(note);
            }
            abandon_notices.append(&mut camp.rt.endgame.news);
            if day_ended {
                days.push(crate::core::evolution::camp_day(&camp, &w));
            }
            drop(w);
            for record_id in std::mem::take(&mut camp.rt.captivity.spy_redraw) {
                state.dirty = true;
                let letter = crate::core::screens::Screen::Letter(record_id);
                for (&uuid, open) in &state.screens {
                    if open.camp.0 == camp.owner && open.camp.1 == camp.name && open.screen == letter {
                        state.redraw.push((uuid, open.camp.clone(), open.screen, 0));
                    }
                }
            }
            if std::mem::take(&mut camp.rt.trade.redraw) {
                state.dirty = true;
                let shown = state.screens.iter().filter(|(_, open)| open.camp.0 == camp.owner && open.camp.1 == camp.name && open.screen == crate::core::screens::Screen::Trade);
                state.redraw.extend(shown.map(|(&uuid, open)| (uuid, open.camp.clone(), open.screen, 0)));
            }
            state.dirty |= std::mem::take(&mut camp.rt.escape.repair_dirty);
            state.dirty |= std::mem::take(&mut camp.rt.totem_spent);
            state.dirty |= std::mem::take(&mut camp.rt.drops_landed);
            state.dirty |= std::mem::take(&mut camp.rt.gear.changed);
            camp_notices.append(&mut camp.rt.gear.answers);
            camp_notices.append(&mut camp.rt.craft_answers);
            state.dirty |= std::mem::take(&mut camp.rt.comms.save);
            if std::mem::take(&mut camp.rt.comms.redraw) {
                let tab = crate::core::ui::comms::screen();
                let shown = state.screens.iter().filter(|(_, open)| open.camp.0 == camp.owner && open.camp.1 == camp.name && open.screen == tab);
                state.redraw.extend(shown.map(|(&uuid, open)| (uuid, open.camp.clone(), open.screen, 0)));
            }
            state.dirty |= std::mem::take(&mut camp.rt.quests.changed);
            fire_records += camp.fires.fires.len();
            // FILTH-FL1: commands between ticks write unlimited.
            filth_writes = camp.rt.filth.allowance.take().unwrap_or(0);
            filth_queued += camp.rt.filth.queue.len();
            fire_writes = camp.rt.blaze.spare.unwrap_or(0);
            fire::show(host, level, &mut camp, time, &mut smoke);
            climate::drain(host, &mut camp);
            // NET10: the colony's terminals are AE2 devices while they are reported.
            ae2_net::terminal_tick(host, level, &mut camp);
            for note in std::mem::take(&mut camp.rt.jail.notes) {
                tell(host, &camp, || lang::text(&note));
            }
            if crate::core::scheduler::due(time, 20, camp.colony_id) {
                let titles = crate::core::titles::data();
                for (name, title) in camp.new_titles(&titles, time / 24_000) {
                    state.dirty = true;
                    tell(host, &camp, || {
                        let earned = lang::trt(&title.lang_key, &title.id, Vec::new());
                        lang::trt("message.foundry_settlements.title_earned", "%s earned the title %s", vec![lang::lit(name.clone()), earned])
                    });
                }
            }
            colonist_requests::tick(host, &mut camp, time);
            caravan_commands::note_openings(&mut camp);
            visitors(host, level, &mut camp, time);
            rumour_world::sync_carrier_marks(host, level, &camp);
            politics = politics.or(camp.rt.politics.take());
            if let Some(mut spent) = camp.rt.laps.take() {
                spent.lap(Part::Other);
                scheduler::settlement(camp.colony_id, &spent.spent);
                laps.take_over(&spent.spent);
            }
            out.push(camp);
        }
        if let Some((seed, roster)) = politics.zip(state.roster.as_mut()) {
            state.dirty |= crate::core::faction_politics::apply(roster, &mut out, seed, time).is_some();
        }
        state.camps = out;
        if crypt_found && !state.crypt_found {
            state.crypt_found = true;
            state.dirty = true;
        }
        for p in host.players().server_players() {
            for (_, note) in camp_notices.iter().filter(|(player, _)| *player == p.uuid()) {
                let _ = p.tell(host, lang::text(note));
            }
        }
        if !abandon_notices.is_empty() {
            state.dirty = true;
            townhall::refresh(&state.camps);
            for note in abandon_notices {
                let text = lang::text(&note);
                for p in host.players().server_players() {
                    let _ = p.tell(host, text.clone());
                }
            }
        }
        if day_ended {
            end_day(host, state, &days);
        }
        raid_world::sweep_bars(host, &state.camps);
        mobs::constructs::sync(host, level, &state.camps, time);
        // RAIDS-R4B
        raid_fire::sync(state.rules.arson, &state.camps);
        // REPAIR-RP2
        damage::publish(&state.camps);
        // FILTH-FL5
        filth::publish(&state.camps, state.rules.filth_weathering);
        // FIRE-F4
        fire::shown(&state.camps);
        climate::sync_lit(host, &state.camps);
        // Research finished: protection's copy carries the drop bonuses.
        townhall::refresh_if_bonuses_changed(&state.camps);
        if time >= state.last_save + SAVE_EVERY || time < state.last_save || state.dirty {
            state.last_save = time;
            // Guests let in or sent away: protection's copy of the claims follows.
            townhall::refresh(&state.camps);
            state::save(host, state);
        }
        laps.lap(Part::Other);
        scheduler::end_tick(&laps.spent);
    });
    // #148: outside the state lock, since hurting fires hooks
    power::shock_tick(host, level, time);
    defences::apply(host, level, defence_effects);
    horse_nav::tick(host, level, time);
    build_contribution::publish(host, time);
    mobs::cure::drain(host, level, time);
    // VILLAGES-V1 / V2
    villages::run(host, level, village_writes);
    village_extras::tick(host);
    pathing::stand_abandoned(time);
    citizens::sync(host, level, time);
    corpse_render::sync(host, level, time);
    lights::sync(host, level, time);
    map::sync(host, level, time);
    markers::sync(host, level, time);
    // FACTIONS-EVO S2
    if !state::paused() {
        discovery::tick(host, level, time);
    }
    // FACTIONS-EVO S3
    faction_npcs::tick(host, level, time);
    raider_render::sync(host, level, time);
    mob_wounds::sync(host, level, time);
    action_poses::sync(host, level);
    limp::sync(host, level, time);
    preview::sync(host, level, time);
    zone_tool::sync_overlays(host, level, time);
    // FILTH-FL3
    filth::slow_pass(host, level, time);
    // ROADS (#240)
    roads::speed_pass(host, level, time);
    // BURN2
    burns::tick(host, level, time);
    // Last, so a panic in earlier tick work cannot roll back a placed contribution while its credit stays.
    build_contribution::drain(host);
}

/// FACTIONS-EVO WS: closes the evolution day with the camps' points and workers; a new tier is told to all.
fn end_day(host: &mut dyn ServerHost, state: &mut state::State, camps: &[(f64, u32)]) {
    let points = crate::core::evolution::colony_points(&camps.iter().map(|c| c.0).collect::<Vec<_>>());
    let workers = camps.iter().map(|c| c.1).sum();
    let crossed = state.evolution.end_day(&state.rules, !camps.is_empty(), points, workers);
    state.dirty = true;
    if let Some(tier) = crossed {
        let _ = host.messages().broadcast(lang::text(&crate::core::evolution::tier_crossed(tier)));
    }
}

/// Places the event structures the level tick queued, then at most one piece of a faction site: the game places no
/// template from the level tick.
pub fn place_event_structures(host: &mut dyn ServerHost) {
    if let Some(level) = host.level(DIMENSION) {
        event_structures::run_queued_placements(host, level);
        // FACTIONS-EVO S4
        if !state::paused() {
            colony_build::tick(host, level);
        }
    }
}

/// After the level's entities ran: a villager brain (ShowTradesToPlayer, in `Step::Entities`) may have emptied a
/// colonist's main hand since `level_tick` kept the hands, so the tool is put back before the tick ends.
pub fn level_tick_post(host: &mut dyn ServerHost, level: LevelRef) {
    if host.level(DIMENSION) != Some(level) {
        return;
    }
    restore_hands(host, level);
}

/// A living colonist gets its remembered tool back only while its main hand is empty.
fn should_restore_hand(health: Option<f32>, has_live_hand: bool) -> bool {
    health.is_some_and(|h| h > 0.0) && !has_live_hand
}

/// Reads the remembered hands under the state, releases it, then touches the entities (a host call may fire a hook).
fn restore_hands(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(hands) = state::try_with_state(|state| {
        if !state.loaded || state.camps.is_empty() {
            return Vec::new();
        }
        state.camps.iter().flat_map(|camp| camp.colonists.iter())
            .filter_map(|c| Some((c.uuid, state.cargo.get(&c.uuid)?.hand.clone()?)))
            .collect::<Vec<(u128, ItemStack)>>()
    }) else {
        return;
    };
    let mut carried: Vec<(u128, ItemStack)> = Vec::new();
    for (uuid, lost) in hands {
        let Some(living) = level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| host.living(e)) else { continue };
        let has_live_hand = living.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project()).flatten().is_some();
        if !should_restore_hand(living.health(&*host), has_live_hand) {
            continue;
        }
        if !matches!(living.set_equipment(host, EquipmentSlot::MainHand, Some(lost.clone())), Ok(true)) {
            carried.push((uuid, lost));
        }
    }
    if carried.is_empty() {
        return;
    }
    // Can't hold it: carry it instead, never lose it.
    let _ = state::try_with_state(|state| {
        for (uuid, lost) in &carried {
            let cargo = state.cargo.entry(*uuid).or_default();
            if cargo.hand.as_ref() == Some(lost) && cargo.inv_free(&*host, &ItemResource::of(lost)) >= lost.count() {
                cargo.inv_add(&*host, lost);
                cargo.hand = None;
            }
        }
    });
}

/// What the hooks saw while the state was held (see `state::try_with_state`), applied now that it is free.
fn run_deferred(host: &mut dyn ServerHost) {
    use state::Deferred;
    for work in state::take_deferred() {
        match work {
            Deferred::HutBroken { player, pos } => huts::broken(host, player, pos),
            Deferred::HallBroken { player, pos } => townhall::hall_broken(host, player, pos),
            Deferred::HutPlaced { player, building, facing, pos, level, item } => huts::order_hut(host, player, building, facing, pos, level, item),
            Deferred::HallPlaced { player, level, pos } => townhall::found(host, player, level, pos),
            Deferred::ScreenClosed { player, window: None } => screens::closed_unnamed(&*host, player),
            Deferred::ScreenClosed { player, window } => {
                let _ = screens::closed_core(player, window);
            }
            Deferred::CarryCapture { uuid } => state::with_state(|s| carryon::picked_up(s, uuid)),
            Deferred::CarryRelease { uuid, to, dimension, at } => carried_released(host, uuid, to, &dimension, at),
            Deferred::CorpseCapture { player, pos } => state::with_state(|s| carryon::corpse_picked_up(s, player, pos)),
            Deferred::CorpseRelease { player, to, dimension, at } => carried_corpse_released(host, player, to, &dimension, at),
            Deferred::Raid(note) => {
                raid_world::apply(host, &note);
                raid_damage::apply(host, note);
            }
            Deferred::PrisonCamp(note) => prison_camp_world::apply(host, &note),
            Deferred::Rumour(note) => rumour_world::apply(host, &note),
            // FACTIONS-EVO S3
            Deferred::FactionNpc(note) => faction_npcs::apply(host, &note),
            Deferred::Animal(note) => animals::apply(host, &note),
            Deferred::Infest(note) => infest::apply(host, &note),
            Deferred::Mob(note) => mobs::apply(host, &note),
        }
    }
}

/// A carried colonist was set down or thrown away; a thrown-away one spills what the camp kept for it.
fn carried_released(host: &mut dyn ServerHost, uuid: u128, to: crate::core::carried::SetDown, dimension: &str, at: [f64; 3]) {
    let now = host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let Some(spill) = state::with_state(|state| carryon::released(state, uuid, to, at, now)) else { return };
    // Carry On discards with no loaded dimension too: the camp must still lose the colonist.
    let Some(level) = host.level(dimension) else {
        log::warn!("Foundry Settlements: a thrown-away colonist's items are lost, dimension '{dimension}' is not loaded");
        return;
    };
    let part = spill.part.and_then(|h| part_block::part_stack(&*host, &h.item, h.hp, h.rot, now, None));
    for stack in spill.stacks.into_iter().chain(part) {
        let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10);
    }
}

/// A carried corpse was set down or thrown away; one set down out of the colony's world is taken away again.
fn carried_corpse_released(host: &mut dyn ServerHost, player: u128, to: crate::core::carried::SetDown, dimension: &str, at: crate::core::Pos) {
    let released = state::with_state(|state| carryon::corpse_released(state, player, to, at));
    if !released || to != crate::core::carried::SetDown::OtherDimension {
        return;
    }
    let Some(level) = host.level(dimension) else { return };
    let reader: &dyn ServerHost = &*host;
    let there = level.block_state(reader, at).is_some_and(|s| s.block().id(reader) == Some(crate::core::corpses::BLOCK));
    let air = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok());
    if let Some(air) = air.filter(|_| there) {
        let _ = level.set_block(host, at, air, BlockUpdateFlags::CLIENTS);
    }
}

/// Travellers: one arrives now and then at a camp with room, says what gift would make it stay, and
/// leaves after a day if nobody welcomes it.
fn visitors(host: &mut dyn ServerHost, level: LevelRef, camp: &mut crate::core::camp::Camp, now: u64) {
    if let Some(v) = camp.visitor_leaves(now) {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(v.uuid)) {
            let _ = e.discard(host);
        }
        tell(host, camp, || tr!("message.foundry_settlements.traveller_left", "%s the traveller left %s.", v.name, camp.name));
        return;
    }
    if !camp.visit_due(now) {
        return;
    }
    let Some(name) = camp.free_name(&commands::NAMES, 0) else { return };
    let c = camp.center;
    let at = [c[0] as f64 + 0.5, c[1] as f64, c[2] as f64 + 3.5];
    let Some(entity) = level.spawn_mob(host, COLONIST, at, SpawnReason::Event) else { return };
    let Some(uuid) = entity.uuid(host) else { return };
    colonist_joined(host, entity);
    let _ = entity.set_custom_name(host, Some(tr!("message.foundry_settlements.traveller_name", "%s (traveller)", name)));
    let v = camp.visitor_arrived(uuid, name, now).clone();
    let (cname, count, wants) = (camp.name.clone(), v.count, crate::core::short(&v.wants).replace('_', " "));
    tell(
        host,
        camp,
        || trx!(
            "message.foundry_settlements.traveller_came",
            "%s the traveller, a level %s %s, came to %s. Hold %s %s and use /foundry welcome to ask them to stay.",
            lang::lit(v.name.clone()),
            lang::lit(v.level.to_string()),
            lang::text(&v.skill.title_line()),
            lang::lit(cname.clone()),
            lang::lit(count.to_string()),
            lang::lit(wants.clone())
        ),
    );
    let past = crate::core::backstories::Backstory::of(v.uuid, Some(v.skill));
    for about in past.line().into_iter().chain(past.incapable_line()) {
        tell(host, camp, || lang::text(&about));
    }
}

/// A line to the camp's leader and every player whose rank has RECEIVE_MESSAGES, who are online.
fn tell(host: &mut dyn ServerHost, camp: &crate::core::camp::Camp, line: impl Fn() -> Text) {
    for p in camp.permissions.who_can(camp.owner, crate::core::permissions::Action::ReceiveMessages) {
        if let Some(player) = host.player(p) {
            let _ = player.tell(host, line());
        }
    }
}

/// The crew's hands: one fake player per world (Foundry's own identity for protection checks).
pub(crate) const FAKE_UUID: u128 = 0x666f_756e_6472_7953_6574_746c_656d_0001;

thread_local! {
    static ACTING_COLONIST: std::cell::Cell<Option<u128>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` while `FAKE_UUID` acts on behalf of colonist `uuid`, so kills attribute to that colonist.
pub(crate) fn with_acting_colonist<R>(uuid: Option<u128>, f: impl FnOnce() -> R) -> R {
    struct Reset(Option<u128>);
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTING_COLONIST.with(|c| c.set(self.0));
        }
    }
    let prev = ACTING_COLONIST.with(|c| c.replace(uuid));
    let _reset = Reset(prev);
    f()
}

pub(crate) fn acting_colonist() -> Option<u128> {
    ACTING_COLONIST.with(|c| c.get())
}

/// The colonist whose blow this is, when `striker` is the crew's stand-in player; read while it strikes.
pub(crate) fn hand_behind(striker: Option<u128>) -> Option<u128> {
    striker.filter(|&uuid| uuid == FAKE_UUID).and_then(|_| acting_colonist())
}

/// [`hand_behind`] for whoever causes the damage of a hook.
pub(crate) fn hand_of(level: &dyn HitHost) -> Option<u128> {
    hand_behind(level.causing().and_then(|c| match c.holder() {
        Some(Holder::Player(uuid)) => Some(uuid),
        _ => None,
    }))
}

/// The player or colonist behind a kill.
pub fn killer_of(host: &mut dyn ServerHost, e: EntityRef) -> Option<crate::core::goodwill::Killer> {
    killer_of_parts(&kind_of(host, e), e.uuid(host))
}

fn killer_of_parts(kind: &str, uuid: Option<u128>) -> Option<crate::core::goodwill::Killer> {
    use crate::core::goodwill::Killer;
    match kind {
        "minecraft:player" => match uuid? {
            FAKE_UUID => acting_colonist().map(Killer::Colonist),
            other => Some(Killer::Player(other)),
        },
        COLONIST => uuid.map(Killer::Colonist),
        _ => None,
    }
}

/// `s` cut into pieces of at most `max` bytes, at character boundaries (a payload string holds 4096).
pub fn chunks(s: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let mut cut = rest.len().min(max);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        out.push(rest[..cut].to_owned());
        rest = &rest[cut..];
    }
    out
}

/// An entity's type id (`minecraft:zombie`).
pub fn kind_of(host: &dyn Host, e: EntityRef) -> String {
    e.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned()).unwrap_or_default()
}

/// `living_model_posed`: injured animals limp and biters lunge.
pub fn limp_posed(event: &mut LivingModelPosedEvent<'_>) {
    limp::posed(event);
    action_poses::posed(event);
}

pub fn hit_reaction_post(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>) {
    action_poses::damage_post(level, event);
}

pub fn limp_clear() {
    limp::clear();
}

/// A colonist died: the camp keeps a memorial, what it wore, held and carried stays on the corpse, and
/// it leaves the roster.
pub fn colonist_died(host: &mut dyn ServerHost, entity: EntityRef, cause: String, killer: Option<crate::core::goodwill::Killer>) {
    let Some(uuid) = entity.uuid(host) else { return };
    let pos = entity.position(&*host);
    let level = entity.level(&*host);
    let now = level.and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    // The game fires this hook synchronously from a kill; a command or the level tick that caused it holds the
    // state, so then the death is queued for the next tick instead of locking twice on one thread.
    let mut gear = graves::equipment(host, entity);
    // The lights pass made this one from nothing (`lights.rs`): it is no loot.
    gear.retain(|(slot, stack)| *slot != crate::core::Slot::OffHand || stack.item().id(&*host).is_none_or(|id| crate::core::lights::item_light_level(id) == 0));
    let death = state::PendingDeath { uuid, pos, cause, gear, killer };
    if state::try_with_state(|state| apply_death(host, state, &death, level, now)).is_none() {
        state::defer_death(death);
    }
}

/// The camp side of a colonist's death (see [`colonist_died`]).
pub(crate) fn apply_death(host: &mut dyn ServerHost, state: &mut state::State, death: &state::PendingDeath, level: Option<LevelRef>, now: u64) {
    let (uuid, pos, cause) = (death.uuid, death.pos, &death.cause);
    let at = pos.map_or([0, 0, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
    {
        let mut found = false;
        // What it held, also when the villager brain had just emptied the hand.
        let mut gear = death.gear.clone();
        if !gear.iter().any(|(s, _)| *s == crate::core::Slot::MainHand) {
            gear.extend(state.cargo.get(&uuid).and_then(|c| c.hand.clone()).map(|s| (crate::core::Slot::MainHand, s)));
        }
        let mut on_corpse = None;
        let mut held = Vec::new();
        // FACTIONS-EVO F2: before the camps forget a guest or trader.
        if let Some(killer) = death.killer {
            if crate::core::goodwill::member_killed(&mut state.camps, uuid, killer, now) {
                evolution::killed();
            }
        }
        for camp in &mut state.camps {
            // Witnesses are judged by where everyone stands at this death, not at the last social pass.
            if let Some(level) = level {
                camp.see_colonists(|u| level.entity_by_uuid(&*host, EntityUuid(u)).and_then(|e| e.position(&*host)));
            }
            if let Some(id) = camp.by_uuid(uuid) {
                // VILLAGES-V5: a colonist who turns leaves no corpse, memorial, parts or mourning; the camp keeps them whole.
                if camp.rt.turning.contains(&id) {
                    let dimension = level.and_then(|l| village_infect::dimension_of(&*host, l)).unwrap_or_else(|| DIMENSION.to_owned());
                    let key = graves::stow(&mut state.cargo, uuid, std::mem::take(&mut gear));
                    if crate::core::infected::turn(camp, id, &dimension, pos.unwrap_or_else(|| camp.center.map(f64::from)), key) {
                        found = true;
                        continue;
                    }
                    gear = key.map(|k| graves::unstow(&mut state.cargo, k)).unwrap_or_default();
                }
                // TS4: a part in the dying colonist's hand falls with them.
                if let Some(h) = camp.colonists.iter_mut().find(|c| c.id == id).and_then(|c| c.hand.take()) {
                    held.push(h);
                }
                if let Some(body) = camp.died(id, cause, at, now) {
                    let pack = state.cargo.remove(&uuid).map_or_else(Vec::new, |c| c.stacks);
                    on_corpse = Some(graves::lay_out(host, camp, body, uuid, std::mem::take(&mut gear), pack, crate::core::taint::Penalties::of(&state.rules)));
                }
                found = true;
            } else {
                let before = camp.next_corpse;
                // A trader or a guest (RC2, RC3) died.
                if camp.guest_died(uuid, Some(at), now) {
                    if camp.next_corpse != before {
                        let body = camp.next_corpse;
                        let pack = state.cargo.remove(&uuid).map_or_else(Vec::new, |c| c.stacks);
                        on_corpse = Some(graves::lay_out(host, camp, body, uuid, std::mem::take(&mut gear), pack, crate::core::taint::Penalties::of(&state.rules)));
                    }
                    found = true;
                }
            }
        }
        if let Some((key, stacks)) = on_corpse {
            if !stacks.stacks.is_empty() {
                state.cargo.insert(key, stacks);
            }
        }
        // No corpse took it (an entity no camp knows): it falls where it stood.
        if let (Some(p), Some(level)) = (pos, level) {
            for (_, s) in gear {
                let _ = level.spawn_item(host, p[0], p[1] + 0.5, p[2], s, 10);
            }
        }
        // VILLAGES-V2: a stray that dies is removed from the list (also with no camp).
        if !found && crate::core::strays::remove(&mut state.strays, uuid) {
            state.dirty = true;
            found = true;
        }
        if !found {
            return;
        }
        state.dirty = true;
        if let (Some(cargo), Some(p), Some(level)) = (state.cargo.remove(&uuid), pos, level) {
            for s in cargo.stacks {
                let _ = level.spawn_item(host, p[0], p[1] + 0.5, p[2], s, 10);
            }
        }
        if let (Some(p), Some(level)) = (pos, level) {
            for h in &held {
                let Some(stack) = part_block::part_stack(&*host, &h.item, h.hp, h.rot, now, None) else { continue };
                let _ = level.spawn_item(host, p[0], p[1] + 0.5, p[2], stack, 10);
            }
        }
    }
}

/// The camp a player works with: the nearest one they lead or were invited to (LAN guests see and
/// command their host's camps the same way).
pub fn camp_of(state: &state::State, player: u128, at: Option<[f64; 3]>) -> Option<usize> {
    state
        .camps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.admits(player))
        .min_by_key(|(_, c)| {
            at.map_or(0, |p| {
                let (dx, dz) = (p[0] - c.center[0] as f64, p[2] - c.center[2] as f64);
                (dx * dx + dz * dz) as i64
            })
        })
        .map(|(i, _)| i)
}

/// The colonist a player names in a command.
pub fn named(camp: &crate::core::camp::Camp, name: &str) -> Option<ColonistId> {
    camp.by_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;
    use crate::core::events::{Guest, Role};
    use crate::core::factions::FactionKind;
    use crate::core::goodwill::{self, Killer};
    use crate::core::traders::{Caravan, Kind as TraderKind};

    #[test]
    fn a_held_death_lets_kill_and_the_void_through() {
        let entity = 33_702;
        set_protected(entity, true);
        for (damage, held) in [("minecraft:generic", true), ("minecraft:mob_attack", true), ("minecraft:generic_kill", false), ("minecraft:out_of_world", false)] {
            assert_eq!(death_held(entity, damage), held, "{damage}");
        }
        set_protected(entity, false);
        assert!(!death_held(entity, "minecraft:generic"));
    }

    #[test]
    fn only_a_colonist_is_refused_villager_griefing() {
        assert!(!colonist_may_grief(COLONIST));
        assert!(colonist_may_grief(COLONIST_TEMPLATE));
    }

    #[test]
    fn an_emptied_hand_is_restored_only_for_the_living() {
        for health in [Some(1.0), Some(20.0)] {
            assert!(should_restore_hand(health, false));
            assert!(!should_restore_hand(health, true));
        }
        for health in [Some(0.0), Some(-1.0), Some(f32::NAN), None] {
            assert!(!should_restore_hand(health, false));
            assert!(!should_restore_hand(health, true));
        }
    }

    #[test]
    fn restoring_hands_while_the_state_is_held_neither_blocks_nor_touches_the_host() {
        // Every host call on this stub is unexpected: the held state must end the pass first.
        struct NoHostCalls;
        impl Host for NoHostCalls {}
        mod_api::impl_host_areas!(NoHostCalls);
        impl ServerHost for NoHostCalls {}
        mod_api::impl_server_host_areas!(NoHostCalls);

        let mut host = NoHostCalls;
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        state::with_state(|_| restore_hands(&mut host, level));
        assert!(state::try_with_state(|_| ()).is_some());
    }

    #[test]
    fn colonist_and_guest_deaths_leave_one_corpse_without_a_body_item() {
        // With empty hands and cargo, requesting an item key here is an unexpected
        // host call. The old body-item drop tries to resolve its item key.
        struct NoItemDrops;
        impl Host for NoItemDrops {}
        mod_api::impl_host_areas!(NoItemDrops, except(items));
        impl mod_api::prelude::ItemsHost for NoItemDrops {
            fn item_key(&self, id: &Identifier) -> Option<ItemKey> {
                panic!("death unexpectedly requested an item stack for {id}");
            }
        }
        impl ServerHost for NoItemDrops {}
        mod_api::impl_server_host_areas!(NoItemDrops);

        let mut host = NoItemDrops;
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);

        for is_guest in [false, true] {
            let mut camp = Camp::new(7, "Home", [0, 64, 0]);
            let uuid = 0xAA01;
            if is_guest {
                camp.trade.guests.push(Guest { uuid, name: "Ada".into(), role: Role::Escort, ..Guest::default() });
            } else {
                camp.enlist(uuid, "Ada", 0);
            }
            let mut state = state::State::default();
            state.camps.push(camp);
            let death = state::PendingDeath {
                uuid,
                pos: Some([2.5, 64.0, 3.5]),
                cause: "test".into(),
                gear: Vec::new(),
                killer: None,
            };

            apply_death(&mut host, &mut state, &death, Some(level), 100);
            apply_death(&mut host, &mut state, &death, Some(level), 100);

            let camp = &state.camps[0];
            assert_eq!(camp.corpses.len(), 1);
            assert_eq!(camp.corpses[0].name, "Ada");
            assert_eq!(camp.corpses[0].pos, [2, 64, 3]);
        }
    }

    #[test]
    fn fake_player_kills_resolve_to_acting_colonist_and_lower_goodwill() {
        assert_eq!(killer_of_parts("minecraft:player", Some(FAKE_UUID)), None);
        assert_eq!(killer_of_parts("minecraft:player", Some(7)), Some(Killer::Player(7)));

        let mut camp = Camp::new(7, "Home", [0, 64, 0]);
        let guard = 0xAA01;
        camp.enlist(guard, "Ada", 0);
        camp.factions.ensure(1, 50);
        let mut other = Camp::new(99, "Other", [900, 64, 0]);
        other.factions = camp.factions.clone();

        let faction = FactionKind::CivilSettlement.slot();
        camp.factions.set(faction, 90.0);
        other.factions.set(faction, 90.0);

        let trader_uuid = 0xBB01;
        camp.trade.caravan = Some(Caravan { sky: false,
            uuid: trader_uuid,
            kind: TraderKind::Bulk,
            name: "T".into(),
            faction,
            arrived: 0,
            leaves: 1000,
            purse: 0,
            offers: Vec::new(),
            captives: Vec::new(),
            spot: [0, 64, 0],
            edge: [10, 64, 0],
            departing: false,
            met: true,
            missing: 0,
            pack_animals: Vec::new(),
        });
        let visitor_uuid = 0xBB02;
        camp.trade.guests.push(Guest {
            uuid: visitor_uuid,
            name: "V".into(),
            role: Role::Escort,
            faction: Some(faction),
            ..Guest::default()
        });

        let mut camps = vec![camp, other];
        let killer = with_acting_colonist(Some(guard), || killer_of_parts("minecraft:player", Some(FAKE_UUID)));
        assert_eq!(killer, Some(Killer::Colonist(guard)));
        assert_eq!(killer_of_parts("minecraft:player", Some(FAKE_UUID)), None);

        assert!(goodwill::member_killed(&mut camps, trader_uuid, killer.unwrap(), 100));
        let after_trader = camps[0].factions.get(faction).unwrap().goodwill;
        assert!(after_trader <= 70.0, "trader kill -20: {after_trader}");
        assert_eq!(camps[1].factions.get(faction).unwrap().goodwill, 90.0);

        camps[0].factions.set(faction, 90.0);
        assert!(goodwill::member_killed(&mut camps, visitor_uuid, killer.unwrap(), 200));
        let after_visitor = camps[0].factions.get(faction).unwrap().goodwill;
        assert!(after_visitor <= 85.0, "allied visitor kill -5: {after_visitor}");
        assert_eq!(camps[1].factions.get(faction).unwrap().goodwill, 90.0);
    }

    #[test]
    fn every_entity_type_file_declares_matching_attributes() {
        #[derive(Default)]
        struct Recorder(Vec<(String, String, Vec<(String, f64)>)>);
        impl EntityAttributesRegistrar for Recorder {
            fn declare_entity_attributes(
                &mut self,
                path: &str,
                template: &str,
                attributes: Vec<(String, f64)>,
            ) -> Result<(), EntityAttributeError> {
                self.0.push((path.to_owned(), template.to_owned(), attributes));
                Ok(())
            }
            fn modify_entity_attributes(
                &mut self,
                _entity: &str,
                _attributes: Vec<(String, Option<f64>)>,
            ) -> Result<(), EntityAttributeError> {
                Ok(())
            }
        }

        let mut rec = Recorder::default();
        declare_colonist_attributes(&mut rec);
        raiders::declare_entity_attributes(&mut rec);

        let mut declared = std::collections::BTreeMap::new();
        for (id, template, overrides) in rec.0 {
            assert!(overrides.is_empty(), "{id}: unexpected base overrides");
            assert!(declared.insert(id.clone(), template).is_none(), "duplicate entity attribute declaration: {id}");
        }
        assert_eq!(declared.get(COLONIST).map(String::as_str), Some(COLONIST_TEMPLATE));

        let dir = format!("{}/data/foundry_settlements/sunrise/entity_type", env!("CARGO_MANIFEST_DIR"));
        let mut seen = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let id = format!("foundry_settlements:{stem}");
            let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            // A thrown item is no living entity, so it has no attributes.
            if file.get("item").is_some() {
                continue;
            }
            let expected = file["template"].as_str().unwrap();
            assert_eq!(declared.get(&id).map(String::as_str), Some(expected), "{id}: missing or mismatched declare_entity_attributes");
            assert!(file.get("attributes").is_none(), "{id}: declared row replaces inline attributes");
            seen.insert(id);
        }
        assert_eq!(declared.len(), seen.len(), "declared entity attributes must match entity_type JSON files");
    }

    #[test]
    fn the_crew_hand_is_its_colonists_only_while_it_strikes() {
        assert_eq!(hand_behind(Some(FAKE_UUID)), None);
        assert!(hitscan::looks_pick_the_part());
        with_acting_colonist(Some(7), || {
            assert_eq!(hand_behind(Some(FAKE_UUID)), Some(7));
            assert_eq!(hand_behind(Some(1)), None, "a real player's blow keeps its own aim");
            assert_eq!(hand_behind(None), None);
            assert!(!hitscan::looks_pick_the_part(), "the stand-in's look picks no part");
        });
        assert_eq!(hand_behind(Some(FAKE_UUID)), None);
        assert!(hitscan::looks_pick_the_part());
    }
}
