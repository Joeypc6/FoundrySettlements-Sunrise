//! I2: runs the event's spot search, places the hives and their guards, and `/foundry event infestation`.

use super::spot;
use crate::core::body::Rng;
use crate::core::infest::{HIVE_BLOCK, Settings, event, hive, spot as rule};
use crate::core::mobs::traits::event_spawn_allowed;
use crate::core::rules::Rules;
use crate::core::{Pos, fire_fighting, raids};
use crate::engine::animals;
use crate::engine::commands::{Answer, player_of};
use crate::engine::state::{State, with_state};
use crate::engine::{damage, lang};
use crate::{tr, trx};
use mod_api::*;

fn peaceful(host: &dyn ServerHost, level: LevelRef) -> bool {
    level.difficulty(host) == Some("peaceful")
}

pub(super) fn spawns(host: &dyn ServerHost, rules: &Rules, kind: &str) -> bool {
    event_spawn_allowed(animals::mob_rule(host, kind).as_ref(), rules.mobs.get(kind))
}

fn refusal(host: &dyn ServerHost, level: LevelRef, state: &State, ci: usize) -> Option<event::Refusal> {
    let camp = &state.camps[ci];
    event::blocked(camp, peaceful(host, level), camp.raids.active.is_some(), &|k| spawns(host, &state.rules, k), &Settings::of(&state.rules))
}

fn tell_player(host: &mut dyn ServerHost, player: Option<u128>, line: Text) {
    if let Some(player) = player.and_then(|p| host.player(p)) {
        let _ = player.tell(host, line);
    }
}

/// One tick of one camp's search: at most 64 candidate cells.
fn search(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, now: u64) {
    if let Some(refusal) = refusal(host, level, state, ci) {
        let by = event::finish(&mut state.camps[ci].infest);
        tell_player(host, by, lang::text(&refusal.line()));
        return;
    }
    let rules = Settings::of(&state.rules);
    let camp = &state.camps[ci];
    let free = (rules.max_hives.max(0) as usize).saturating_sub(event::standing_hives(camp));
    let count = event::hive_count(raids::colony_level(camp, camp.raids.beds)).min(free);
    let anchors = spot::structures(camp);
    let mut rng = Rng::new(now ^ camp.owner as u64 ^ u64::from(camp.infest.search_left).rotate_left(32));
    let mut infest = state.camps[ci].infest.clone();
    let progress = if anchors.is_empty() {
        event::Progress::Failed
    } else {
        let camp = &state.camps[ci];
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let mut draw = |rng: &mut Rng| {
            let anchor = anchors[rng.next_u64() as usize % anchors.len()];
            std::array::from_fn(|i| anchor[i] + (rng.next_u64() % 61) as i32 - 30)
        };
        let cache = event::Cache::new(|q| spot::standable(&w, q));
        let stands = |q: Pos| cache.get(q);
        let mut weight = |p: Pos, chosen: &[Pos]| {
            if !stands(p) {
                return 0.0;
            }
            let Some(probe) = spot::probe(camp, &w, p, &stands) else { return 0.0 };
            let weight = rule::weight(&probe, &rules);
            let hives: Vec<Pos> = chosen.iter().copied().chain([p]).collect();
            let allowed = |kind: &str| spawns(&**w.host.borrow(), &state.rules, kind);
            if weight > 0.0 && event::plan_guards(&hives, &allowed, &stands).is_some() { weight } else { 0.0 }
        };
        event::advance(&mut infest, count, &mut rng, &mut draw, &mut weight, &|| cache.spent())
    };
    state.camps[ci].infest = infest;
    let hives = match progress {
        event::Progress::Searching => return,
        event::Progress::Failed => Vec::new(),
        event::Progress::Found(hives) => hives,
    };
    let by = event::finish(&mut state.camps[ci].infest);
    let message = match outbreak(host, level, state, ci, hives, now) {
        0 => tr!("message.foundry_settlements.infest_no_spot", "No eligible cell for an infestation."),
        n => tr!("message.foundry_settlements.infest_started", "An infestation of %s hive(s) started.", n),
    };
    tell_player(host, by, message);
}

/// Places the hives that still have room for their guards; 0 (and nothing changed) when none has.
fn outbreak(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: usize, mut hives: Vec<Pos>, now: u64) -> usize {
    let Some(block) = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key(HIVE_BLOCK)?).ok()) else {
        log::warn!("foundry: no hive block state");
        return 0;
    };
    let guards = {
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let cache = event::Cache::new(|q| spot::standable(&w, q));
        let stands = |q: Pos| cache.get(q);
        hives.retain(|&p| stands(p));
        let allowed = |kind: &str| spawns(&**w.host.borrow(), &state.rules, kind);
        loop {
            if hives.is_empty() {
                return 0;
            }
            match event::plan_guards(&hives, &allowed, &stands) {
                Some(guards) => break guards,
                None => {
                    hives.pop();
                }
            }
        }
    };
    let mut placed = Vec::new();
    let mut spawn = Vec::new();
    for (pos, pair) in hives.into_iter().zip(guards.chunks(event::GUARDS)) {
        if matches!(level.set_block(host, pos, block, BlockUpdateFlags::CLIENTS), Ok(true)) {
            placed.push(pos);
            spawn.extend(pair.iter().map(|&guard| (pos, guard)));
        }
    }
    if placed.is_empty() {
        return 0;
    }
    let number = event::record_outbreak(&mut state.camps[ci], &placed, now);
    state.dirty = true;
    let held = (state.camps[ci].colony_id, state.camps[ci].clock.frozen);
    for &p in &placed {
        if !super::hive::write_hive(host, level, p, &hive::new_hive(now, number, held)) {
            log::warn!("foundry: the hive at {p:?} kept no data");
        }
    }
    for (pos, guard) in spawn {
        super::hive::spawn_insect(host, level, &guard, &super::hive::insect_tags(pos, number), Some(pos));
    }
    let camp = &state.camps[ci];
    let way = lang::text(&fire_fighting::direction(camp.hall.unwrap_or(camp.center), placed[0]));
    let message = trx!("message.foundry_settlements.infest_event", "An infestation! Insects are coming out of the rock %s of %s.", way, lang::lit(camp.name.clone()));
    crate::engine::tell(host, camp, || message.clone());
    placed.len()
}

/// One camp's search advances per tick.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if let Some(ci) = state.camps.iter().position(|c| c.infest.search_left > 0) {
        search(host, level, state, ci, now);
    }
}

pub fn cmd_event(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let no_overworld = || Box::new(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded."));
    let level = host.level(crate::engine::DIMENSION).ok_or_else(no_overworld)?;
    with_state(|state| {
        let Some(ci) = crate::engine::camp_of(state, owner, at) else {
            return Err(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>."));
        };
        super::hive::drop_gone(host, level, state);
        if let Some(refusal) = refusal(host, level, state, ci) {
            return Err(lang::text(&refusal.line()));
        }
        event::begin(&mut state.camps[ci], owner).map_err(|r| lang::text(&r.line()))
    })
    .map_err(Box::new)?;
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_searching", "Looking for a place for an infestation..."), false);
    Ok(1)
}
