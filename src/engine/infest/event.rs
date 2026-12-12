//! I2: searches for the event's spot, places the hives and their guards, and `/foundry event infestation`.

use super::spot;
use crate::core::body::Rng;
use crate::core::infest::{HIVE_BLOCK, Settings, event, hive, insects, spot as rule};
use crate::core::mobs::traits::{MobTag, event_spawn_allowed};
use crate::core::rules::Rules;
use crate::core::{Pos, World, fire_fighting, raids};
use crate::engine::animals::{self, table};
use crate::engine::commands::{Answer, player_of};
use crate::engine::state::{State, with_state};
use crate::engine::{damage, lang};
use crate::{tr, trx};
use mod_api::*;

/// Guards each hive starts with.
const GUARDS: usize = 2;

fn peaceful(host: &dyn ServerHost, level: LevelRef) -> bool {
    level.difficulty(host) == Some("peaceful")
}

fn spawns(host: &dyn ServerHost, rules: &Rules, kind: &str) -> bool {
    event_spawn_allowed(animals::mob_rule(host, kind).as_ref(), rules.mobs.get(kind))
}

fn refusal(host: &dyn ServerHost, level: LevelRef, state: &State, ci: usize) -> Option<event::Refusal> {
    let camp = &state.camps[ci];
    event::blocked(camp, peaceful(host, level), camp.raids.active.is_some(), &|k| spawns(host, &state.rules, k), &Settings::of(&state.rules))
}

/// One batch of 64 sampled cells.
fn search(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, seed: &mut u64) -> Option<Pos> {
    let rules = Settings::of(&state.rules);
    let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
    spot::sample(&state.camps[ci], &w, &rules, seed)
}

/// Places the hives from `first` outwards and their guards; 0 when no block could be set.
fn outbreak(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, first: Pos, now: u64) -> usize {
    let rules = Settings::of(&state.rules);
    let camp = &state.camps[ci];
    let free = rules.max_hives.max(0) as usize - event::standing_hives(camp).min(rules.max_hives.max(0) as usize);
    let count = event::hive_count(raids::colony_level(camp, camp.raids.beds)).min(free);
    let mut rng = Rng::new(now ^ camp.owner as u64);
    let r = event::CLUSTER_RADIUS;
    let around: Vec<Pos> = (-r..=r)
        .flat_map(|x| (-r..=r).flat_map(move |y| (-r..=r).map(move |z| [first[0] + x, first[1] + y, first[2] + z])))
        .filter(|&p| p != first)
        .collect();
    let (hives, guards) = {
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let open: Vec<Pos> = around.iter().copied().filter(|&p| spot::standable(&w, p)).collect();
        let eligible = |p: Pos| spot::probe(camp, &w, p).is_some_and(|c| rule::check(&c, &rules) == rule::Verdict::Eligible);
        let hives = event::pick_cluster(first, open.clone(), count, &mut rng, &eligible);
        let free = |p: Pos| !hives.contains(&p);
        let mut guards: Vec<(&'static str, [f64; 3])> = Vec::new();
        for (index, hive) in hives.iter().flat_map(|h| [h; GUARDS]).enumerate() {
            let mut near: Vec<Pos> = open.iter().copied().chain([first]).filter(|&p| free(p)).collect();
            near.sort_by_key(|p| (0..3).map(|i| (p[i] - hive[i]).pow(2)).sum::<i32>());
            let corner = near.iter().take(8).find_map(|&p| spot::wide_corner(&w, p, &free));
            let allowed = |kind: &str| spawns(&**w.host.borrow(), &state.rules, kind);
            let Some(kind) = insects::pick_kind(corner.is_some(), index, &allowed) else { continue };
            let at = match corner.filter(|_| kind == "minecraft:spider") {
                Some(c) => [f64::from(c[0]) + 1.0, f64::from(c[1]), f64::from(c[2]) + 1.0],
                None => match near.get(index % GUARDS) {
                    Some(p) => [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5],
                    None => continue,
                },
            };
            guards.push((kind, at));
        }
        (hives, guards)
    };
    let Some(block) = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key(HIVE_BLOCK)?).ok()) else {
        log::warn!("foundry: no hive block state");
        return 0;
    };
    let placed: Vec<Pos> = hives.into_iter().filter(|&p| matches!(level.set_block(host, p, block, BlockUpdateFlags::CLIENTS), Ok(true))).collect();
    if placed.is_empty() {
        return 0;
    }
    let number = event::record_outbreak(&mut state.camps[ci], &placed, now);
    state.dirty = true;
    for &p in &placed {
        let data = super::hive_to_nbt(&hive::new_hive(now, number));
        if !host.block_entity(level, p).is_some_and(|e| e.merge_data(host, data).is_ok()) {
            log::warn!("foundry: the hive at {p:?} kept no data");
        }
    }
    for (kind, at) in guards {
        let Some(entity) = level.spawn_mob(host, kind, at, SpawnReason::Event) else { continue };
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_persistence_required(host);
        }
        table::set_mob_tag(host, entity, MobTag::Hive, true);
    }
    let camp = &state.camps[ci];
    let way = lang::text(&fire_fighting::direction(camp.hall.unwrap_or(camp.center), placed[0]));
    let message = trx!("message.foundry_settlements.infest_event", "An infestation! Insects are coming out of the rock %s of %s.", way, lang::lit(camp.name.clone()));
    crate::engine::tell(host, camp, || message.clone());
    placed.len()
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    for ci in 0..state.camps.len() {
        let camp = &state.camps[ci];
        if camp.infest.search_left == 0 {
            continue;
        }
        if refusal(host, level, state, ci).is_some() {
            state.camps[ci].infest.search_left = 0;
            continue;
        }
        let mut seed = now ^ camp.owner as u64 ^ u64::from(camp.infest.search_left).rotate_left(32);
        state.camps[ci].infest.search_left -= 1;
        if let Some(first) = search(host, level, state, ci, &mut seed) {
            outbreak(host, level, state, ci, first, now);
        }
    }
}

pub fn cmd_event(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.entity().position(&*host);
    let no_overworld = || Box::new(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded."));
    let level = host.level(crate::engine::DIMENSION).ok_or_else(no_overworld)?;
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let count = with_state(|state| {
        let Some(ci) = crate::engine::camp_of(state, owner, at) else {
            return Err(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>."));
        };
        {
            let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
            event::prune_hives(&mut state.camps[ci], |p| event::hive_gone(&w, p));
        }
        if let Some(refusal) = refusal(host, level, state, ci) {
            return Err(lang::text(&refusal.line()));
        }
        let mut seed = now ^ owner as u64;
        let placed = (0..event::SEARCH_BATCHES)
            .find_map(|_| search(host, level, state, ci, &mut seed))
            .map_or(0, |first| outbreak(host, level, state, ci, first, now));
        match placed {
            0 => Err(tr!("message.foundry_settlements.infest_no_spot", "No eligible cell for an infestation.")),
            n => Ok(n as i32),
        }
    })
    .map_err(Box::new)?;
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_started", "An infestation of %s hive(s) started.", count), false);
    Ok(count)
}
