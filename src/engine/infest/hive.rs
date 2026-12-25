//! I2: hive block entity tick, hive removal, deep-mining wakes and `/foundry infest` commands (specs/INFESTATION.md 2, 3).

use super::{hive_of_nbt, hive_to_nbt, spot};
use crate::core::body::Rng;
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::Line;
use crate::core::infest::{HIVE_BLOCK, HIVE_JELLY, Hive, INSECTS, Note, Settings, SiteKind, event, hive, insects, spot as rule};
use crate::core::mobs::traits::MobTag;
use crate::core::{Pos, World};
use crate::engine::animals::table;
use crate::engine::commands::Answer;
use crate::engine::state::{State, try_with_state, with_state};
use crate::engine::{DIMENSION, damage, lang};
use crate::{tr, trx};
use mod_api::*;
use std::collections::HashSet;
use std::ops::ControlFlow;

const STEP_EVERY: u64 = 20;
/// Hive-born insects are counted this far from their hives.
const COUNT_REACH: i32 = 32;
const CAMPLESS_REACH: i32 = 64;
const COMMAND_REACH: i32 = 32;
/// A spawner's activation range.
const NEAR_REACH: i32 = 16;
const SPREAD_DRAWS: usize = 512;
const SPREAD_PROBES: usize = 24;

const SIDES: [Pos; 6] = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]];

fn offset(p: Pos, d: Pos) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

fn outbreak_tag(outbreak: u32) -> String {
    format!("foundry.hive_of.{outbreak}")
}

fn home_tag(pos: Pos) -> String {
    format!("foundry.hive_at.{}.{}.{}", pos[0], pos[1], pos[2])
}

/// The tags an insect of the hive at `pos` carries, so it is counted towards it.
pub(super) fn insect_tags(pos: Pos, outbreak: u32) -> [String; 2] {
    [outbreak_tag(outbreak), home_tag(pos)]
}

fn peaceful(host: &dyn ServerHost, level: LevelRef) -> bool {
    level.difficulty(host) == Some("peaceful")
}

fn visit_box(host: &dyn Host, level: LevelRef, min: Pos, max: Pos, reach: i32, visit: &mut dyn FnMut(EntityRef)) {
    let lo = min.map(|v| f64::from(v) - f64::from(reach));
    let hi = max.map(|v| f64::from(v) + 1.0 + f64::from(reach));
    let _ = level.visit_entities_in(host, lo, hi, &mut |e| {
        visit(e);
        ControlFlow::Continue(())
    });
}

fn tagged(host: &dyn Host, entity: EntityRef, tag: &str) -> bool {
    entity.tags(host).is_some_and(|t| t.contains(tag))
}

fn count_tagged(host: &dyn Host, level: LevelRef, min: Pos, max: Pos, tag: &str) -> usize {
    let mut n = 0;
    visit_box(host, level, min, max, COUNT_REACH, &mut |e| n += usize::from(tagged(host, e, tag)));
    n
}

/// Living insects of `outbreak` around its hives (and `also`).
fn outbreak_insects(host: &dyn Host, level: LevelRef, camp: &Camp, also: Pos, outbreak: u32) -> usize {
    let (mut min, mut max) = (also, also);
    for s in camp.infest_sites.iter().filter(|s| s.kind == SiteKind::Hive && s.outbreak.unwrap_or(0) == outbreak) {
        for i in 0..3 {
            min[i] = min[i].min(s.pos[i]);
            max[i] = max[i].max(s.pos[i]);
        }
    }
    count_tagged(host, level, min, max, &outbreak_tag(outbreak))
}

/// Living hive-born insects of `outbreak` around the box; a tamed one no longer counts.
pub(super) fn living_insects(host: &dyn Host, level: LevelRef, min: Pos, max: Pos, outbreak: u32) -> usize {
    let tag = outbreak_tag(outbreak);
    let mut n = 0;
    visit_box(host, level, min, max, CAMPLESS_REACH, &mut |e| {
        n += usize::from(tagged(host, e, &tag) && tagged(host, e, crate::core::infest::TAG_HIVE));
    });
    n
}

/// Living insects of a site: a hive's own brood, else any insect close by.
pub(super) fn insects_at(host: &dyn Host, level: LevelRef, kind: SiteKind, pos: Pos) -> usize {
    let tag = home_tag(pos);
    let reach = if kind == SiteKind::Hive { COUNT_REACH } else { NEAR_REACH };
    let mut n = 0;
    visit_box(host, level, pos, pos, reach, &mut |e| {
        let counts = if kind == SiteKind::Hive {
            tagged(host, e, &tag) && tagged(host, e, crate::core::infest::TAG_HIVE)
        } else {
            crate::core::infest::is_insect(&crate::engine::kind_of(host, e))
        };
        n += usize::from(counts && e.is_alive(host) != Some(false));
    });
    n
}

/// Hive block entities within `reach` blocks sideways of `at`, listed or not.
fn hive_blocks(host: &dyn Host, level: LevelRef, at: Pos, reach: i32) -> Vec<Pos> {
    let min = [at[0] - reach, i32::MIN, at[2] - reach];
    let max = [at[0] + reach + 1, i32::MAX, at[2] + reach + 1];
    let found = level.block_entities(host, min, max).unwrap_or_default();
    found.into_iter().filter(|e| e.kind.id(host) == Some("foundry_settlements:hive")).map(|e| e.pos).collect()
}

fn block_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<&str> {
    level.block_state(host, pos)?.block().id(host)
}

fn state_of(host: &dyn ServerHost, id: &str) -> Option<BlockState> {
    host.block_states().metadata().and_then(|meta| meta.default_state(meta.key(id)?).ok())
}

pub(super) fn write_hive(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, data: &Hive) -> bool {
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let written = entity.merge_data_quiet(host, hive_to_nbt(data)).is_ok();
    let _ = entity.set_changed(host);
    written
}

fn read_hive(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<Hive> {
    Some(hive_of_nbt(&host.block_entity(level, pos)?.data(host)?))
}

/// Spawns up to `count` insects on free floor around `centre`, carrying `tags`; returns how many came.
#[allow(clippy::too_many_arguments)]
fn release(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, centre: Pos, count: usize, first: usize, tags: &[String], home: Option<Pos>) -> usize {
    let guards = {
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let stands = |q: Pos| spot::standable(&w, q);
        let allowed = |kind: &str| super::event::spawns(&**w.host.borrow(), &state.rules, kind);
        event::plan_spawns(centre, count, first, &mut Vec::new(), &allowed, &stands)
    };
    guards.iter().filter(|g| spawn_insect(host, level, g, tags, home)).count()
}

/// An insect with a `home` hive persists and stays by it.
pub(super) fn spawn_insect(host: &mut dyn ServerHost, level: LevelRef, guard: &event::Guard, tags: &[String], home: Option<Pos>) -> bool {
    let shift = if guard.kind == INSECTS[0] { 1.0 } else { 0.5 };
    let at = [f64::from(guard.cell[0]) + shift, f64::from(guard.cell[1]), f64::from(guard.cell[2]) + shift];
    let Some(entity) = level.spawn_mob(host, guard.kind, at, SpawnReason::Event) else { return false };
    if let (Some(mob), Some(home)) = (host.mob(entity), home) {
        let _ = mob.set_persistence_required(host);
        let _ = mob.restrict_to(host, home, insects::DEFENCE_RADIUS as i32);
    }
    table::set_mob_tag(host, entity, MobTag::Hive, true);
    if home.is_some() {
        table::set_mob_tag(host, entity, MobTag::HiveLocked, true);
    }
    for tag in tags {
        let _ = entity.add_tag(host, tag);
    }
    super::insects::apply_stats(host, entity, guard.kind);
    true
}

fn jelly_count(host: &dyn ServerHost, item: ItemEntityRef) -> u32 {
    item.with_stack(host, |v| v.project().and_then(|s| Some((s.item().id(host)? == HIVE_JELLY).then_some(s.count())))).flatten().flatten().unwrap_or(0)
}

fn jelly_near(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> u32 {
    let mut n = 0;
    visit_box(host, level, pos, pos, 1, &mut |e| n += host.item_entity(e).map_or(0, |item| jelly_count(host, item)));
    n
}

fn beside_hive(host: &dyn Host, level: LevelRef, cell: Pos) -> bool {
    (-1..=1).any(|x| (-1..=1).any(|y| (-1..=1).any(|z| block_at(host, level, offset(cell, [x, y, z])) == Some(HIVE_BLOCK))))
}

/// Jelly lying by its hive outlives the 6000 ticks of a dropped item; touches no state.
pub fn item_expire(host: &mut dyn ServerHost, event: &mut ItemExpireEvent) {
    let jelly = jelly_count(&*host, event.item) > 0;
    let entity = event.item.entity();
    let beside = jelly
        && entity.level(&*host).zip(entity.position(&*host)).is_some_and(|(level, at)| beside_hive(&*host, level, at.map(|v| v.floor() as i32)));
    event.extra_life = event.extra_life.max(hive::jelly_extra_life(jelly, beside));
}

fn drop_jelly(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, count: u32) {
    let Some(stack) = Identifier::parse(HIVE_JELLY).ok().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, count)) else { return };
    let air = SIDES.iter().map(|&d| offset(pos, d)).find(|&p| block_at(&*host, level, p) == Some("minecraft:air"));
    let cell = air.unwrap_or(offset(pos, SIDES[0]));
    let _ = level.spawn_item(host, f64::from(cell[0]) + 0.5, f64::from(cell[1]) + 0.25, f64::from(cell[2]) + 0.5, stack, 10);
}

/// The camp that lists the hive at `pos`, else the one whose claim holds it.
fn camp_for(state: &State, pos: Pos) -> Option<usize> {
    let lists = |c: &Camp| c.infest_sites.iter().any(|s| s.kind == SiteKind::Hive && s.pos == pos);
    state.camps.iter().position(lists).or_else(|| state.camps.iter().position(|c| Claim::of(c).holds(pos)))
}

/// The settlement a hive in this level stands on, and how long that one has stood still (`Hive::held`).
fn held_by(host: &dyn Host, level: LevelRef, state: &State, pos: Pos) -> (u32, u64) {
    let camp = if host.level(DIMENSION) == Some(level) { camp_for(state, pos) } else { None };
    camp.map_or((0, 0), |i| (state.camps[i].colony_id, state.camps[i].clock.frozen))
}

/// The hive's data, its clocks past any time its settlement stood still (loaded or not).
fn read_thawed(host: &dyn ServerHost, level: LevelRef, state: &State, pos: Pos) -> Option<Hive> {
    let mut data = read_hive(host, level, pos)?;
    hive::thaw(&mut data, held_by(host, level, state, pos));
    Some(data)
}

/// Places a daughter hive on an eligible cell near `from`; false when none was found.
fn spread(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ci: Option<usize>, from: Pos, outbreak: u32, now: u64) -> bool {
    let Some(block) = state_of(&*host, HIVE_BLOCK) else { return false };
    let listed: Vec<Pos> = state.camps.iter().flat_map(|c| &c.infest_sites).filter(|s| s.kind == SiteKind::Hive).map(|s| s.pos).chain([from]).collect();
    let rules = Settings::of(&state.rules);
    let found = {
        let campless;
        let camp = match ci {
            Some(i) => &state.camps[i],
            None => {
                campless = Camp::new(0, "", from);
                &campless
            }
        };
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let cache = event::Cache::new(|q| spot::standable(&w, q));
        let stands = |q: Pos| cache.get(q);
        let seed = from.iter().fold(now, |s, &v| s.wrapping_mul(0x0100_0000_01B3) ^ v as u64);
        let mut rng = Rng::new(seed);
        let r = hive::SPREAD_RADIUS;
        let mut probes = 0;
        (0..SPREAD_DRAWS).find_map(|_| {
            if probes >= SPREAD_PROBES || cache.spent() {
                return None;
            }
            let d: Pos = std::array::from_fn(|_| (rng.next_u64() % (2 * r as u64 + 1)) as i32 - r);
            let p = offset(from, d);
            if d.iter().map(|v| v * v).sum::<i32>() > r * r || !hive::spread_clear(p, &listed) || !stands(p) {
                return None;
            }
            let unlisted = (-1..=1).any(|x| (-1..=1).any(|y| (-1..=1).any(|z| w.block(offset(p, [x, y, z])).id() == Some(HIVE_BLOCK))));
            if unlisted {
                return None;
            }
            probes += 1;
            let mut probe = spot::probe(camp, &w, p, &stands)?;
            probe.near_structure = true;
            (rule::weight(&probe, &rules) > 0.0).then_some(p)
        })
    };
    let Some(cell) = found else { return false };
    if !matches!(level.set_block(host, cell, block, BlockUpdateFlags::CLIENTS), Ok(true)) {
        return false;
    }
    let held = held_by(&*host, level, state, cell);
    if !write_hive(host, level, cell, &hive::new_hive(now, outbreak, held)) {
        log::warn!("foundry: the hive at {cell:?} kept no data");
    }
    if let Some(i) = ci {
        event::track_hive(&mut state.camps[i], cell, outbreak);
    }
    state.dirty = true;
    true
}

/// One clock step of the hive at `pos`.
fn tick_hive(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, pos: Pos, now: u64) {
    let ci = if host.level(DIMENSION) == Some(level) { camp_for(state, pos) } else { None };
    if ci.is_some_and(|i| state.camps[i].clock.paused()) {
        return;
    }
    let Some(before) = read_hive(&*host, level, pos) else { return };
    let mut data = before;
    hive::thaw(&mut data, held_by(&*host, level, state, pos));
    if let Some(i) = ci {
        state.dirty |= event::track_hive(&mut state.camps[i], pos, data.outbreak);
    }
    let rules = Settings::of(&state.rules);
    let campless;
    let camp = match ci {
        Some(i) => &state.camps[i],
        None => {
            campless = Camp::new(0, "", pos);
            &campless
        }
    };
    let temp = {
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        let air = SIDES.iter().map(|&d| offset(pos, d)).find(|&p| w.plain_air(p)).unwrap_or(pos);
        camp.temp_at(&w, air)
    };
    let Some(temp) = temp else { return };
    let (mut here, mut all, mut hives, mut jelly) = (0, 0, 0, 0);
    let awake = hive::is_awake(temp, &rules);
    if awake && hive::due(data.next_insect, now) {
        here = count_tagged(&*host, level, pos, pos, &home_tag(pos));
        all = outbreak_insects(&*host, level, camp, pos, data.outbreak);
    }
    if awake && hive::due(data.next_spread, now) {
        hives = match ci {
            Some(_) => event::standing_hives(camp),
            None => hive_blocks(&*host, level, pos, CAMPLESS_REACH).len(),
        };
    }
    if awake && hive::due(data.next_jelly, now) {
        jelly = jelly_near(&*host, level, pos);
    }
    let step = hive::step(&mut data, now, temp, here, all, hives, jelly, &rules);
    if step.spawn_insect && !peaceful(&*host, level) {
        let turn = (now / hive::INSECT_TICKS) as usize;
        release(host, level, state, pos, 1, turn, &insect_tags(pos, data.outbreak), Some(pos));
    }
    if step.drop_jelly > 0 {
        drop_jelly(host, level, pos, step.drop_jelly);
    }
    if step.spread && !spread(host, level, state, ci, pos, data.outbreak, now) {
        data.next_spread = now + hive::SPREAD_RETRY_TICKS;
    }
    if data != before {
        write_hive(host, level, pos, &data);
    }
}

#[cfg_attr(not(feature = "jade"), allow(dead_code))]
pub(crate) fn jade_line(host: &mut dyn ServerHost, pos: Pos) -> Option<Line> {
    let level = host.level(DIMENSION)?;
    if block_at(&*host, level, pos) != Some(HIVE_BLOCK) {
        return None;
    }
    let now = u64::try_from(level.game_time(&*host)?).ok()?;
    crate::engine::state::with_state(|state| {
        let data = read_thawed(&*host, level, state, pos)?;
        let ci = camp_for(state, pos);
        let campless;
        let camp = match ci {
            Some(i) => &state.camps[i],
            None => {
                campless = Camp::new(0, "", pos);
                &campless
            }
        };
        let temp = {
            let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
            let air = SIDES.iter().map(|&d| offset(pos, d)).find(|&p| w.plain_air(p)).unwrap_or(pos);
            camp.temp_at(&w, air)
        }?;
        let rules = Settings::of(&state.rules);
        let insects = insects_at(&*host, level, SiteKind::Hive, pos);
        let until = (rules.enabled && rules.spread && data.next_spread != 0).then(|| data.next_spread.saturating_sub(now));
        Some(crate::core::infest::ui::hive_lines(insects, until, hive::is_dormant(temp)))
    })
}

pub fn block_entity_tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((level, pos)) = event.subject.with_view(|v| (v.level(), v.position())) else { return };
    let host = event.subject.host();
    let Some(now) = level.game_time(&*host).and_then(|t| u64::try_from(t).ok()) else { return };
    let phase = pos.iter().fold(0u64, |n, &v| n.wrapping_add(v as u64));
    if now.wrapping_add(phase) % STEP_EVERY != 0 {
        return;
    }
    try_with_state(|state| {
        if state.loaded {
            tick_hive(host, level, state, pos, now);
        }
    });
}

/// Drops the sites of broken or burnt hives; an outbreak left without insects gets two angry ones.
pub(super) fn drop_gone(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    for ci in 0..state.camps.len() {
        if !state.camps[ci].infest_sites.iter().any(|s| s.kind == SiteKind::Hive) {
            continue;
        }
        let gone = {
            let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
            event::prune_hives(&mut state.camps[ci], |p| event::hive_gone(&w, p))
        };
        for site in gone {
            state.dirty = true;
            let outbreak = site.outbreak.unwrap_or(0);
            let alive = outbreak_insects(&*host, level, &state.camps[ci], site.pos, outbreak);
            let calm = peaceful(&*host, level);
            if let Some(stands) = event::avengers(&state.camps[ci], outbreak, alive, calm, &Settings::of(&state.rules)) {
                release(host, level, state, site.pos, 2, 0, &insect_tags(site.pos, outbreak), stands.then_some(site.pos));
            }
        }
    }
}

/// The insects deep mining woke: they have no hive.
fn wake(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    for ci in 0..state.camps.len() {
        let Some((pos, count)) = state.camps[ci].infest.wake.take() else { continue };
        if peaceful(&*host, level) || release(host, level, state, pos, count as usize, now as usize, &[], None) == 0 {
            continue;
        }
        let message = tr!("message.foundry_settlements.infest_wake", "Miners broke into a nest! Insects are coming out of the rock.");
        crate::engine::tell(host, &state.camps[ci], || message.clone());
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % STEP_EVERY == 0 {
        drop_gone(host, level, state);
    }
    wake(host, level, state, now);
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn entity_place(_host: &mut dyn ServerHost, _event: &mut EntityPlaceEvent) {}

pub fn break_block(_host: &mut dyn ServerHost, _event: &mut BreakBlockEvent<'_>) {}

pub fn block_drops(_level: &dyn LevelHost, _event: &mut BlockDropsEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn block_burn(_level: &dyn LevelHost, _event: &mut BlockBurnEvent) {}

/// Every listed hive, plus any hive block near `at` that no colony lists.
fn known_hives(host: &dyn Host, level: LevelRef, state: &State, at: Option<Pos>) -> Vec<Pos> {
    let mut seen = HashSet::new();
    let listed = state.camps.iter().flat_map(|c| &c.infest_sites).filter(|s| s.kind == SiteKind::Hive).map(|s| s.pos);
    let near = at.map(|p| hive_blocks(host, level, p, COMMAND_REACH)).unwrap_or_default();
    listed.chain(near).filter(|&p| seen.insert(p)).collect()
}

fn block_pos(host: &dyn Host, player: PlayerRef) -> Option<Pos> {
    player.body(host)?.entity().position(host).map(|p| p.map(|v| v.floor() as i32))
}

fn at_text(p: Pos) -> [Text; 3] {
    p.map(|v| lang::lit(v.to_string()))
}

pub fn cmd_list(host: &mut dyn ServerHost, player: PlayerRef) -> Vec<Text> {
    let Some(level) = host.level(DIMENSION) else { return Vec::new() };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let at = block_pos(&*host, player);
    with_state(|state| {
        let mut sites: Vec<(u32, SiteKind, Pos)> = state.camps.iter().flat_map(|c| &c.infest_sites).map(|s| (s.id, s.kind, s.pos)).collect();
        for pos in known_hives(&*host, level, state, at) {
            if !sites.iter().any(|s| s.2 == pos) {
                sites.push((0, SiteKind::Hive, pos));
            }
        }
        let mut lines = Vec::new();
        for (id, kind, pos) in sites {
            let [x, y, z] = at_text(pos);
            lines.push(trx!("message.foundry_settlements.infest_site_row", "#%s %s at %s %s %s", lang::lit(id.to_string()), lang::text(&kind.line()), x, y, z));
            let Some(data) = read_thawed(&*host, level, state, pos).filter(|_| kind == SiteKind::Hive) else { continue };
            let left = |clock: u64| clock.saturating_sub(now);
            lines.push(tr!("message.foundry_settlements.infest_hive_clocks", "Insects in %s, spread in %s, jelly in %s ticks.", left(data.next_insect), left(data.next_spread), left(data.next_jelly)));
        }
        lines
    })
}

pub fn cmd_age(host: &mut dyn ServerHost, player: PlayerRef, ticks: u64) -> Answer {
    let at = block_pos(&*host, player);
    let mut aged = 0;
    if let Some(level) = host.level(DIMENSION) {
        let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        aged = with_state(|state| {
            known_hives(&*host, level, state, at)
                .into_iter()
                .filter(|&pos| {
                    let Some(mut data) = read_thawed(&*host, level, state, pos) else { return false };
                    hive::schedule(&mut data, now);
                    hive::age(&mut data, ticks);
                    write_hive(host, level, pos, &data)
                })
                .count()
        });
    }
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_aged", "Aged hives by %s ticks.", ticks), false);
    Ok(aged as i32)
}

pub fn cmd_clear(host: &mut dyn ServerHost, player: PlayerRef) -> Answer {
    let at = block_pos(&*host, player);
    let (mut hives, mut insects) = (0, 0);
    if let (Some(level), Some(air)) = (host.level(DIMENSION), state_of(&*host, "minecraft:air")) {
        (hives, insects) = with_state(|state| {
            let found = known_hives(&*host, level, state, at);
            let mut cleared = HashSet::new();
            for &pos in &found {
                if block_at(&*host, level, pos) == Some(HIVE_BLOCK) && matches!(level.set_block(host, pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true)) {
                    cleared.insert(pos);
                }
            }
            for camp in &mut state.camps {
                camp.infest.open.clear();
                state.dirty |= !event::prune_hives(camp, |p| cleared.contains(&p)).is_empty();
            }
            let mut born = Vec::new();
            let mut seen = HashSet::new();
            for &pos in found.iter().chain(at.iter()) {
                visit_box(&*host, level, pos, pos, CAMPLESS_REACH, &mut |e| {
                    if tagged(&*host, e, crate::core::infest::TAG_HIVE) && seen.insert(e.id()) {
                        born.push(e);
                    }
                });
            }
            (cleared.len(), born.into_iter().filter(|e| e.discard(host)).count())
        });
    }
    let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_cleared_cmd", "Removed %s hive(s) and %s insect(s).", hives, insects), false);
    Ok(hives as i32)
}

pub fn reset() {}
