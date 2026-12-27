use crate::core::Pos;
use crate::core::animals::mobrules::Behaviour;
use crate::core::body::Rng;
use crate::core::camp::ZoneKind;
use crate::core::mobs::events::{self, EventMobAction};
use crate::core::mobs::phantom::is_night_time;
use crate::core::mobs::undead_night;
use crate::core::mobs::traits::{MobTag, entity_behaviour, event_spawn_allowed, pick_event_kind};
use crate::core::mobs::{ActiveEventMob, MobEventKind, Settings, TAG_EVENT, TAG_FRENZY, TAG_HELD, TAG_HIVE, TAG_PASSING, TAG_RAID, TAG_RISEN, TAG_VISITOR};
use crate::core::raid_run;
use crate::core::raids;
use crate::engine::animals::{self, table};
use crate::engine::commands::{Answer, player_of};
use crate::engine::mobs::target;
use crate::engine::state::{State, with_state};
use crate::engine::{damage, lang, tell};
use crate::{tr, trx};
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::Mutex;

const CHECK_EVERY: u64 = 20;
const WALK_EVERY: u64 = 100;
const INSANITY_SCAN_CAP: usize = 256;

static LAST_DAY_TIME: Mutex<Option<u64>> = Mutex::new(None);

#[derive(Clone, Copy, Default)]
struct BiomeKind {
    cold: bool,
    forest: bool,
    mountain: bool,
    dry: bool,
    swamp: bool,
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn reset() {
    *LAST_DAY_TIME.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn block_of(p: [f64; 3]) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn biome_at(host: &dyn Host, level: LevelRef, pos: Pos) -> BiomeKind {
    let Some(here) = level.biome_at(host, pos) else {
        return BiomeKind::default();
    };
    let here_str = here.to_string();
    let registry = Identifier::parse("minecraft:worldgen/biome").ok();
    let tagged = |tag: &str| {
        let Some(ref reg) = registry else { return false };
        let Ok(tid) = Identifier::parse(tag) else { return false };
        matches!(host.tags().registry_tag(reg, &tid), TagMembers::Members(m) if m.iter().any(|id| id.as_str() == here_str))
    };
    let props = level.biome_properties(host, &here);
    let temp = props.as_ref().map_or(0.8, |p| p.temperature);
    let cold = temp < 0.25 || tagged("minecraft:is_taiga") || here_str.contains("snow") || here_str.contains("frozen") || here_str.contains("ice");
    let forest = tagged("minecraft:is_forest") || tagged("minecraft:is_taiga");
    let mountain = tagged("minecraft:is_mountain") || here_str.contains("peaks") || here_str.contains("slopes");
    let dry = temp >= 1.5 || tagged("minecraft:has_structure/desert_pyramid") || tagged("minecraft:is_badlands") || tagged("minecraft:is_savanna");
    let swamp = tagged("minecraft:has_structure/swamp_hut") || here_str.contains("swamp") || here_str.contains("mangrove");
    BiomeKind { cold, forest, mountain, dry, swamp }
}

fn find_camp_index(host: &dyn ServerHost, source: &CommandSource, state: &State) -> Option<usize> {
    let sender = player_of(source).ok();
    let player = sender.map(|p| p.uuid()).unwrap_or(0);
    let at = sender.and_then(|p| p.body(host)).and_then(|b| b.entity().position(host));
    crate::engine::camp_of(state, player, at).or_else(|| (!state.camps.is_empty()).then_some(0))
}

fn border_spawn_and_amount(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, seed: u64) -> (Pos, Pos, u32) {
    let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
    let camp = &state.camps[ci];
    let heart = camp.hall.unwrap_or(camp.center);
    let raid_amt = events::camp_raid_amount(camp, &w, seed);
    let sites = raids::buildings(camp);
    let mut rng = Rng::new(seed);
    let start = raids::spawn_point(&w, heart, &sites, &mut rng)
        .or_else(|| crate::core::traders::ground(&w, heart[0] + camp.claim_radius.max(2) * 16, heart[2], heart[1]))
        .unwrap_or(heart);
    let raw_far = events::far_edge(heart, start, camp.claim_radius);
    let far = crate::core::traders::ground(&w, raw_far[0], raw_far[2], raw_far[1]).unwrap_or(raw_far);
    (start, far, events::event_size(raid_amt))
}

fn rule_pair(host: &dyn Host, state: &State, kind: &str) -> (Option<crate::core::animals::mobrules::MobRule>, Option<crate::core::animals::mobrules::MobRule>) {
    (animals::mob_rule(host, kind), state.rules.mobs.get(kind).cloned())
}

fn spawn_offset(base: Pos, idx: u32) -> [f64; 3] {
    [f64::from(base[0]) + 0.5 + f64::from(idx % 3), f64::from(base[1]), f64::from(base[2]) + 0.5 + f64::from(idx / 3)]
}

fn make_hoglin_immune(host: &mut dyn ServerHost, entity: EntityRef) {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("IsImmuneToZombification"), Tag::Byte(1));
    let _ = entity.merge_nbt(host, nbt);
}

fn excluded_from_insanity(host: &dyn Host, entity: EntityRef) -> bool {
    entity
        .tags(host)
        .is_some_and(|t| [TAG_RAID, TAG_VISITOR, TAG_RISEN, TAG_HELD, TAG_HIVE].iter().any(|x| t.contains(x)))
}

fn run_event(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, kind: MobEventKind, now: u64) -> Result<u32, Text> {
    let settings = Settings::of(&state.rules);
    let day_time = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    let night = is_night_time(day_time);
    let seed = events::camp_seed(&state.camps[ci], now);
    let heart = state.camps[ci].hall.unwrap_or(state.camps[ci].center);

    match kind {
        MobEventKind::Rampage => {
            let (start, _, count) = border_spawn_and_amount(host, level, state, ci, seed);
            let b = biome_at(&*host, level, start);
            let candidates = events::rampage_candidates(b.cold, b.forest, settings.overworld_hoglins);
            let Some(species) = pick_event_kind(&candidates, |k| rule_pair(&*host, state, k), true, seed) else {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            };
            let mut spawned = 0u32;
            for idx in 0..count {
                let Some(mob) = level.spawn_mob(host, species, spawn_offset(start, idx), SpawnReason::Event) else { continue };
                if species == "minecraft:hoglin" {
                    make_hoglin_immune(host, mob);
                }
                table::set_mob_tag(host, mob, MobTag::Mad, true);
                let _ = mob.add_tag(host, TAG_EVENT);
                let _ = mob.add_tag(host, TAG_FRENZY);
                if let Some(uuid) = mob.uuid(host) {
                    events::track_mob(&mut state.camps[ci], ActiveEventMob { uuid, kind, started: now, until: now.saturating_add(events::MAD_DURATION), dest: None, saw_night: night });
                }
                spawned += 1;
            }
            if spawned == 0 {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            }
            let dir = raid_run::direction(heart, start);
            events::record_fired(&mut state.camps[ci], kind, now, format!("{spawned} {species}"), &settings);
            tell(host, &state.camps[ci], || trx!("message.foundry_settlements.mobs_event_rampage", "A rampaging pack of %s approaches from the %s!", lang::entity(species), lang::text(&dir)));
            state.dirty = true;
            Ok(spawned)
        }
        MobEventKind::Insanity => {
            let r = events::INSANITY_SEARCH_RADIUS;
            let min = [f64::from(heart[0]) - r, f64::from(heart[1]) - 64.0, f64::from(heart[2]) - r];
            let max = [f64::from(heart[0]) + r, f64::from(heart[1]) + 64.0, f64::from(heart[2]) + r];
            let mut candidates: Vec<(EntityRef, String, [f64; 3])> = Vec::new();
            let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                if e.is_alive(&*host) == Some(true) && host.living(e).is_some() && !excluded_from_insanity(&*host, e) {
                    let flags = table::get(e.id().get());
                    let tamed = flags.tamed || host.living(e).and_then(|l| l.is_tamed(&*host)) == Some(true);
                    if !tamed && !flags.downed && !flags.corpse && !flags.mad {
                        let ekind = crate::engine::kind_of(&*host, e);
                        // An unlisted mob that is no monster may be another mod's trader or companion.
                        let known = animals::listed(&*host, &ekind) || e.classification(&*host) == Some(MobCategory::Monster);
                        if known && animals::def(&*host, &ekind).is_some() {
                            let tags: Vec<String> = e.tags(&*host).map(|t| t.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default();
                            let (data, saved) = rule_pair(&*host, state, &ekind);
                            if entity_behaviour(data.as_ref(), saved.as_ref(), &tags) != Behaviour::Harmless {
                                if let Some(pos) = e.position(&*host) {
                                    let d2 = (pos[0] - f64::from(heart[0])).powi(2) + (pos[2] - f64::from(heart[2])).powi(2);
                                    if d2 <= r * r {
                                        candidates.push((e, ekind, pos));
                                    }
                                }
                            }
                        }
                    }
                }
                if candidates.len() < INSANITY_SCAN_CAP { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
            });
            if candidates.is_empty() {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            }
            let chosen_idx = (seed as usize) % candidates.len();
            let (first, species, origin) = candidates[chosen_idx].clone();
            let mut targets = vec![first];
            if events::insanity_pack_roll(seed ^ 0x40) {
                let pr2 = events::INSANITY_PACK_RADIUS * events::INSANITY_PACK_RADIUS;
                for (e, ekind, pos) in &candidates {
                    if e.id() != first.id() && ekind == &species {
                        let d2 = (pos[0] - origin[0]).powi(2) + (pos[1] - origin[1]).powi(2) + (pos[2] - origin[2]).powi(2);
                        if d2 <= pr2 {
                            targets.push(*e);
                        }
                    }
                }
            }
            let mut affected = 0u32;
            for entity in targets {
                table::set_mob_tag(host, entity, MobTag::Mad, true);
                let _ = entity.add_tag(host, TAG_EVENT);
                if let Some(uuid) = entity.uuid(host) {
                    events::track_mob(&mut state.camps[ci], ActiveEventMob { uuid, kind, started: now, until: now.saturating_add(events::MAD_DURATION), dest: None, saw_night: night });
                }
                affected += 1;
            }
            events::record_fired(&mut state.camps[ci], kind, now, format!("{affected} {species}"), &settings);
            tell(host, &state.camps[ci], || trx!("message.foundry_settlements.mobs_event_insanity", "The %s has gone mad!", lang::entity(&species)));
            state.dirty = true;
            Ok(affected)
        }
        MobEventKind::Migration => {
            let (start, far, _) = border_spawn_and_amount(host, level, state, ci, seed);
            let b = biome_at(&*host, level, start);
            let candidates = events::migration_candidates(b.mountain, b.dry, b.cold);
            let Some(species) = pick_event_kind(&candidates, |k| rule_pair(&*host, state, k), false, seed) else {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            };
            let count = events::migration_count(seed ^ 0xA1);
            let mut spawned = 0u32;
            for idx in 0..count {
                let Some(mob) = level.spawn_mob(host, species, spawn_offset(start, idx), SpawnReason::Event) else { continue };
                let _ = mob.add_tag(host, TAG_EVENT);
                if let Some(m) = host.mob(mob) {
                    let _ = m.move_to(host, [f64::from(far[0]) + 0.5, f64::from(far[1]), f64::from(far[2]) + 0.5], 1.0);
                }
                if let Some(uuid) = mob.uuid(host) {
                    events::track_mob(&mut state.camps[ci], ActiveEventMob { uuid, kind, started: now, until: now.saturating_add(events::MIGRATION_DURATION), dest: Some(far), saw_night: night });
                }
                spawned += 1;
            }
            if spawned == 0 {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            }
            events::record_fired(&mut state.camps[ci], kind, now, format!("{spawned} {species}"), &settings);
            tell(host, &state.camps[ci], || trx!("message.foundry_settlements.mobs_event_migration", "A herd of %s is passing by.", lang::entity(species)));
            state.dirty = true;
            Ok(spawned)
        }
        MobEventKind::Sniffer => {
            let (data, saved) = rule_pair(&*host, state, "minecraft:sniffer");
            if !event_spawn_allowed(data.as_ref(), saved.as_ref()) {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            }
            let (start, _, _) = border_spawn_and_amount(host, level, state, ci, seed);
            let Some(mob) = level.spawn_mob(host, "minecraft:sniffer", spawn_offset(start, 0), SpawnReason::Event) else {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            };
            if let Some(living) = host.living(mob) {
                let _ = living.set_attribute_base(host, "minecraft:max_health", f64::from(events::SNIFFER_HEALTH));
                let _ = living.set_health(host, events::SNIFFER_HEALTH);
            }
            let _ = mob.add_tag(host, TAG_PASSING);
            let _ = mob.add_tag(host, TAG_EVENT);
            if let Some(uuid) = mob.uuid(host) {
                events::track_mob(&mut state.camps[ci], ActiveEventMob { uuid, kind, started: now, until: now.saturating_add(events::SNIFFER_DURATION), dest: Some(start), saw_night: night });
            }
            let dir = raid_run::direction(heart, start);
            events::record_fired(&mut state.camps[ci], kind, now, "sniffer", &settings);
            tell(host, &state.camps[ci], || trx!("message.foundry_settlements.mobs_event_sniffer", "A sniffer is passing by, from the %s.", lang::text(&dir)));
            state.dirty = true;
            Ok(1)
        }
        MobEventKind::Undead => {
            if !undead_night::can_start(day_time) {
                return Err(tr!("message.foundry_settlements.mobs_event_day", "Cannot start %s by day.", kind.key()));
            }
            let (start, _, count) = border_spawn_and_amount(host, level, state, ci, seed);
            let b = biome_at(&*host, level, start);
            let primary = events::undead_kind(b.cold, b.swamp);
            let candidates = [primary, "minecraft:skeleton", "minecraft:stray", "minecraft:bogged"];
            let Some(species) = pick_event_kind(&candidates, |k| rule_pair(&*host, state, k), true, 0) else {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            };
            let mut spawned = 0u32;
            for idx in 0..count {
                let Some(mob) = level.spawn_mob(host, species, spawn_offset(start, idx), SpawnReason::Event) else { continue };
                let _ = mob.add_tag(host, TAG_EVENT);
                if let Some(m) = host.mob(mob) {
                    let _ = m.move_to(host, [f64::from(heart[0]) + 0.5, f64::from(heart[1]), f64::from(heart[2]) + 0.5], 1.0);
                }
                if let Some(uuid) = mob.uuid(host) {
                    events::track_mob(&mut state.camps[ci], ActiveEventMob { uuid, kind, started: now, until: now.saturating_add(crate::core::thoughts::DAY), dest: Some(heart), saw_night: night });
                }
                spawned += 1;
            }
            if spawned == 0 {
                return Err(tr!("message.foundry_settlements.mobs_event_none_spawned", "Could not start %s: no valid species or target available.", kind.key()));
            }
            events::record_fired(&mut state.camps[ci], kind, now, format!("{spawned} {species}"), &settings);
            tell(host, &state.camps[ci], || tr!("message.foundry_settlements.mobs_event_undead", "The dead walk tonight."));
            state.dirty = true;
            Ok(spawned)
        }
    }
}

fn maintain_active(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64, day_time: u64, day_jumped_back: bool) {
    let night = is_night_time(day_time);
    let walk_tick = now % WALK_EVERY == 0;
    for ci in 0..state.camps.len() {
        if state.camps[ci].mob_events.active.is_empty() || state.camps[ci].clock.paused() {
            continue;
        }
        let heart = state.camps[ci].hall.unwrap_or(state.camps[ci].center);
        let pastures: Vec<crate::core::camp::Zone> = state.camps[ci].zones.iter().filter(|z| z.kind == ZoneKind::Pasture).cloned().collect();
        let active = std::mem::take(&mut state.camps[ci].mob_events.active);
        let mut kept = Vec::with_capacity(active.len());
        let mut changed = false;

        for mut entry in active {
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(entry.uuid)) else {
                if events::keep_unloaded(now, entry.until) {
                    kept.push(entry);
                } else {
                    changed = true;
                }
                continue;
            };
            if entity.is_alive(&*host) != Some(true) {
                changed = true;
                continue;
            }
            let flags = table::get(entity.id().get());
            let tamed = flags.tamed || host.living(entity).and_then(|l| l.is_tamed(&*host)) == Some(true);
            let at = entity.position(&*host).map(block_of).unwrap_or(heart);

            match entry.kind {
                MobEventKind::Rampage | MobEventKind::Insanity => {
                    if events::should_calm_mad(now, entry.until, flags.downed, tamed, flags.corpse) {
                        table::set_mob_tag(host, entity, MobTag::Mad, false);
                        target::clear_target(host, entity);
                        let _ = entity.remove_tag(host, TAG_EVENT);
                        // One knocked down is still of the pack when it dies.
                        if !flags.downed {
                            let _ = entity.remove_tag(host, TAG_FRENZY);
                        }
                        changed = true;
                    } else {
                        kept.push(entry);
                    }
                }
                MobEventKind::Migration => {
                    let penned = crate::core::animals::pens::pen_at(&pastures, at).is_some();
                    let dest = entry.dest.unwrap_or(heart);
                    match events::migrant_action(now, entry.until, at, dest, tamed, penned) {
                        EventMobAction::Keep => {
                            let _ = entity.remove_tag(host, TAG_EVENT);
                            changed = true;
                        }
                        EventMobAction::Discard => {
                            let _ = entity.discard(host);
                            changed = true;
                        }
                        EventMobAction::Walk(to) => {
                            if walk_tick {
                                if let Some(m) = host.mob(entity) {
                                    let _ = m.move_to(host, [f64::from(to[0]) + 0.5, f64::from(to[1]), f64::from(to[2]) + 0.5], 1.0);
                                }
                            }
                            kept.push(entry);
                        }
                        EventMobAction::Wander => kept.push(entry),
                    }
                }
                MobEventKind::Sniffer => {
                    let dest = entry.dest.unwrap_or(heart);
                    match events::sniffer_action(now, entry.until, at, dest, tamed) {
                        EventMobAction::Keep => {
                            let _ = entity.remove_tag(host, TAG_PASSING);
                            let _ = entity.remove_tag(host, TAG_EVENT);
                            changed = true;
                        }
                        EventMobAction::Discard => {
                            let _ = entity.discard(host);
                            changed = true;
                        }
                        EventMobAction::Walk(to) => {
                            if walk_tick {
                                if let Some(m) = host.mob(entity) {
                                    let _ = m.move_to(host, [f64::from(to[0]) + 0.5, f64::from(to[1]), f64::from(to[2]) + 0.5], 1.0);
                                }
                            }
                            kept.push(entry);
                        }
                        EventMobAction::Wander => kept.push(entry),
                    }
                }
                MobEventKind::Undead => {
                    if night {
                        entry.saw_night = true;
                    }
                    if events::should_discard_undead(day_time, entry.saw_night, day_jumped_back) {
                        let _ = entity.discard(host);
                        changed = true;
                    } else {
                        if walk_tick {
                            if let Some(m) = host.mob(entity) {
                                if m.target(&*host).is_none() {
                                    let to = entry.dest.unwrap_or(heart);
                                    let _ = m.move_to(host, [f64::from(to[0]) + 0.5, f64::from(to[1]), f64::from(to[2]) + 0.5], 1.0);
                                }
                            }
                        }
                        kept.push(entry);
                    }
                }
            }
        }
        state.camps[ci].mob_events.active = kept;
        state.dirty |= changed;
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if !state.loaded || host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let day_time = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    let day_jumped_back = {
        let mut last = LAST_DAY_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let jumped = last.is_some_and(|prev| day_time % crate::core::thoughts::DAY < prev % crate::core::thoughts::DAY && !is_night_time(day_time));
        *last = Some(day_time);
        jumped
    };
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    let settings = Settings::of(&state.rules);

    for ci in 0..state.camps.len() {
        let Some(kind) = state.camps[ci].mob_events.pending.take() else {
            continue;
        };
        if state.camps[ci].raids.active.is_some() || !events::kind_enabled(&settings, kind) || (peaceful && !events::allowed_in_peaceful(kind)) {
            continue;
        }
        let _ = run_event(host, level, state, ci, kind, now);
    }

    if now % CHECK_EVERY == 0 || day_jumped_back {
        maintain_active(host, level, state, now, day_time, day_jumped_back);
    }
}

pub fn force_event(host: &mut dyn ServerHost, source: &CommandSource, kind: MobEventKind) -> Answer {
    let Some(level) = host.level(crate::engine::DIMENSION) else {
        return Err(Box::new(tr!("message.foundry_settlements.mobs_event_no_camp", "No colony found.")));
    };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let peaceful = level.difficulty(&*host) == Some("peaceful");

    let result = with_state(|state| {
        let settings = Settings::of(&state.rules);
        if !events::kind_enabled(&settings, kind) {
            return Err(tr!("message.foundry_settlements.mobs_event_disabled", "Mob event %s is disabled.", kind.key()));
        }
        if peaceful && !events::allowed_in_peaceful(kind) {
            return Err(tr!("message.foundry_settlements.mobs_event_peaceful", "Cannot start %s on Peaceful difficulty.", kind.key()));
        }
        let Some(ci) = find_camp_index(&*host, source, state) else {
            return Err(tr!("message.foundry_settlements.mobs_event_no_camp", "No colony found."));
        };
        if state.camps[ci].raids.active.is_some() {
            return Err(tr!("message.foundry_settlements.mobs_event_during_raid", "Cannot start a mob event during a raid."));
        }
        run_event(host, level, state, ci, kind, now)
    });

    match result {
        Ok(n) => {
            let _ = host.commands().feedback(tr!("message.foundry_settlements.mobs_event_started", "Started mob event %s (%s).", kind.key(), n), false);
            Ok(n as i32)
        }
        Err(msg) => Err(Box::new(msg)),
    }
}

pub fn status_cmd(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let lines = with_state(|state| {
        let ci = find_camp_index(&*host, source, state)?;
        Some(events::status(&state.camps[ci], now))
    });
    let Some(lines) = lines else {
        return Err(Box::new(tr!("message.foundry_settlements.mobs_event_no_camp", "No colony found.")));
    };
    for line in &lines {
        let _ = host.commands().feedback(lang::text(line), false);
    }
    Ok(lines.len() as i32)
}

/// Makes the colony's next scheduled pick happen now, whatever the day.
pub fn debug_due(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let ok = with_state(|state| {
        let ci = find_camp_index(&*host, source, state)?;
        state.camps[ci].mob_events.due = true;
        Some(())
    });
    if ok.is_none() {
        return Err(Box::new(tr!("message.foundry_settlements.mobs_event_no_camp", "No colony found.")));
    }
    let _ = host.commands().feedback(crate::engine::lang::lit("The next mob event pick is due."), false);
    Ok(1)
}

pub fn debug_tick(host: &mut dyn ServerHost, source: &CommandSource, ticks: u64) -> Answer {
    let ok = with_state(|state| {
        let ci = find_camp_index(&*host, source, state)?;
        events::advance_timers(&mut state.camps[ci], ticks);
        state.dirty = true;
        Some(())
    });
    if ok.is_none() {
        return Err(Box::new(tr!("message.foundry_settlements.mobs_event_no_camp", "No colony found.")));
    }
    let _ = host.commands().feedback(tr!("message.foundry_settlements.mobs_debug_tick", "Advanced mob event timers by %s ticks.", ticks), false);
    Ok(1)
}
