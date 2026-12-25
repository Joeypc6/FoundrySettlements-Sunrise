use super::events_framework_tests::test_camp;
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::events::EventState;
use crate::core::lava_flow::{
    LavaFlow, MAX_SOURCES, MOLTEN_TICKS, STEP_TICKS, WARNING_TICKS, end_of, lava_step, plan_flow,
    volcanic_biome,
};
use crate::core::river_flood::{
    FloodNote, FloodProbe, FloodRecord, FloodStage, SAVE_LEAD, chunk_of, flood_step,
};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const AIR: &str = "minecraft:air";
const STONE: &str = "minecraft:stone";
const LAVA: &str = "minecraft:lava";
/// Lava that runs; the game gives it the same block id as a source.
const RUNNING: &str = "running lava";
const WATER: &str = "minecraft:water";
const BASALT: &str = "minecraft:basalt";
const OBSIDIAN: &str = "minecraft:obsidian";
const TORCH: &str = "minecraft:torch";

/// Flat ground at y 63. Blocks and records are kept per chunk, as the game saves them.
#[derive(Clone, Default)]
struct Land {
    blocks: BTreeMap<Pos, &'static str>,
    records: BTreeMap<[i32; 2], Arc<FloodRecord>>,
    unloaded: BTreeSet<[i32; 2]>,
    known: BTreeSet<[i32; 2]>,
    notes: Vec<FloodNote>,
    /// Lava runs three blocks from its sources.
    runs: bool,
    /// Cells the game refuses to pour into.
    refused: BTreeSet<Pos>,
    poured: Vec<Pos>,
}

impl Land {
    fn natural(p: Pos) -> &'static str {
        if p[1] <= 63 { STONE } else { AIR }
    }

    fn at(&self, p: Pos) -> &'static str {
        self.blocks.get(&p).copied().unwrap_or(Land::natural(p))
    }

    fn owned(&self, p: Pos) -> bool {
        self.records.get(&chunk_of(p)).is_some_and(|r| {
            let mut cells = r.parts.iter().flat_map(|part| &part.cells);
            cells.any(|c| c.pos == p && c.stage == FloodStage::Wet)
        })
    }

    /// Any change, told to the mod as the game tells it.
    fn set(&mut self, p: Pos, id: &'static str) {
        if self.at(p) == id {
            return;
        }
        if self.owned(p) {
            self.notes.push(FloodNote::Changed {
                pos: p,
                held: id == LAVA,
                block: id.to_owned(),
            });
        }
        if Land::natural(p) == id {
            self.blocks.remove(&p);
        } else {
            self.blocks.insert(p, id);
        }
    }

    /// A player's bucket; into a lava source it changes no block.
    fn pour(&mut self, p: Pos) {
        let event = self.owned(p);
        self.set(p, LAVA);
        if event {
            self.notes.push(FloodNote::Poured(p));
        }
    }

    fn all(&self, id: &str) -> Vec<Pos> {
        let same = self.blocks.iter().filter(|(_, b)| **b == id);
        same.map(|(p, _)| *p).collect()
    }

    /// Lava runs from its sources, and dries where none is left.
    fn spread(&mut self) {
        let sources = self.all(LAVA);
        let fed = |p: Pos| {
            sources
                .iter()
                .any(|s| s[1] == p[1] && (s[0] - p[0]).abs() + (s[2] - p[2]).abs() <= 3)
        };
        for p in self.all(RUNNING) {
            if !fed(p) {
                self.set(p, AIR);
            }
        }
        for s in &sources {
            for dx in -3..=3 {
                for dz in -3..=3 {
                    let p = [s[0] + dx, s[1], s[2] + dz];
                    if self.at(p) == AIR && fed(p) {
                        self.set(p, RUNNING);
                    }
                }
            }
        }
    }

    /// What a restart leaves of the world: nothing the mod kept in memory.
    fn reload(&mut self) {
        self.known.clear();
        self.notes.clear();
    }

    /// One tick of the level, in the order the engine runs it.
    fn tick(&mut self, camps: &mut [Camp], now: u64) {
        flood_step(self, camps, now);
        lava_step(self, camps, now);
        if self.runs {
            self.spread();
        }
    }

    /// Every tick on which a flow of these tests can do something.
    fn run(&mut self, camps: &mut [Camp], ticks: std::ops::RangeInclusive<u64>) {
        for now in ticks.step_by(50) {
            self.tick(camps, now);
        }
    }
}

impl World for Land {
    fn event_lava_reach(&self, _p: Pos) -> Option<u8> {
        Some(3)
    }
    fn event_flood_probe(&self, p: Pos) -> FloodProbe {
        if self.unloaded.contains(&chunk_of(p)) {
            return FloodProbe::Keep;
        }
        match self.at(p) {
            AIR => FloodProbe::Air,
            WATER => FloodProbe::Water,
            STONE | BASALT | OBSIDIAN => FloodProbe::Solid,
            _ => FloodProbe::Keep,
        }
    }
    fn event_lava_pour(&mut self, p: Pos) -> bool {
        if self.unloaded.contains(&chunk_of(p)) || self.refused.contains(&p) {
            return false;
        }
        assert!(self.owned(p), "lava without a record at {p:?}");
        self.poured.push(p);
        self.set(p, LAVA);
        true
    }
    fn event_lava_held(&self, p: Pos) -> bool {
        !self.unloaded.contains(&chunk_of(p)) && self.at(p) == LAVA
    }
    fn event_lava_cool(&mut self, p: Pos) -> bool {
        if self.unloaded.contains(&chunk_of(p)) {
            return false;
        }
        if self.at(p) == LAVA {
            self.set(p, BASALT);
        }
        true
    }
    fn event_flood_chunks(&mut self) -> Vec<([i32; 2], bool)> {
        let loaded: BTreeSet<[i32; 2]> = self
            .records
            .keys()
            .filter(|c| !self.unloaded.contains(*c))
            .copied()
            .collect();
        let known = std::mem::replace(&mut self.known, loaded.clone());
        let fresh = |c: [i32; 2]| (c, !known.contains(&c));
        loaded.into_iter().map(fresh).collect()
    }
    fn event_flood_record(&self, chunk: [i32; 2]) -> Option<Arc<FloodRecord>> {
        self.records
            .get(&chunk)
            .filter(|_| !self.unloaded.contains(&chunk))
            .cloned()
    }
    fn set_event_flood_record(&mut self, chunk: [i32; 2], record: FloodRecord) -> bool {
        if self.unloaded.contains(&chunk) {
            return false;
        }
        if record.parts.is_empty() {
            self.records.remove(&chunk);
            self.known.remove(&chunk);
        } else {
            let saved = serde_json::to_string(&record).unwrap();
            let read = serde_json::from_str(&saved).unwrap();
            assert_eq!(record, read);
            self.records.insert(chunk, Arc::new(read));
            self.known.insert(chunk);
        }
        true
    }
    fn event_flood_notes(&mut self) -> Vec<FloodNote> {
        std::mem::take(&mut self.notes)
    }
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded.contains(&chunk_of(p)) {
            return BlockView::Unloaded;
        }
        let id = match self.at(p) {
            AIR => return BlockView::Air,
            RUNNING => LAVA,
            id => id,
        };
        BlockView::Block {
            id: id.to_owned(),
            mature: false,
        }
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::default()
    }
    fn take(
        &mut self,
        _c: ColonistId,
        _from: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(
        &mut self,
        _c: ColonistId,
        _to: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _c: ColonistId,
        _pos: Pos,
        _item: &str,
        _yaw: Option<f32>,
        _props: &[(String, String)],
    ) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
}

#[test]
fn only_volcanic_and_nether_biomes_count() {
    for id in [
        "minecraft:basalt_deltas",
        "minecraft:crimson_forest",
        "example:volcanic_peaks",
    ] {
        assert!(volcanic_biome(id), "{id}");
    }
    for id in ["minecraft:plains", "minecraft:river", "netherlands:meadow"] {
        assert!(!volcanic_biome(id), "{id}");
    }
}

#[test]
fn the_plan_is_capped_and_keeps_clear_of_builds_water_and_drops() {
    let camp = super::events_framework_tests::test_camp(2);
    let c = camp.center;
    let vent = [c[0] + 24, 64, c[2]];
    let mut w = Land::default();
    assert_eq!(plan_flow(&camp, &w, vent, 3).len(), MAX_SOURCES);
    for bad in [TORCH, WATER] {
        w.set(vent, bad);
        assert!(plan_flow(&camp, &w, vent, 3).is_empty());
    }
    w.blocks.clear();
    w.set([vent[0] + 1, 63, vent[2]], AIR);
    assert!(plan_flow(&camp, &w, vent, 3).is_empty());
    w.blocks.clear();
    let mut near = camp.clone();
    near.zones.push(Zone::new(1, ZoneKind::Farm, vent, vent));
    assert!(plan_flow(&near, &w, vent, 3).is_empty());
}

/// Four cells around a corner where four chunks meet.
const CELLS: [Pos; 4] = [[31, 64, 15], [32, 64, 15], [31, 64, 16], [32, 64, 16]];
/// When the last of [`CELLS`] is poured, and when a flow over them ends.
const LAST: u64 = WARNING_TICKS + 3 * STEP_TICKS;
const END: u64 = LAST + MOLTEN_TICKS;

fn flow(camp: &mut Camp, next: u64) {
    camp.trade.events.lava = vec![LavaFlow {
        next,
        cells: CELLS.to_vec(),
        placed: 0,
        cool_at: Some(end_of(next, CELLS.len())),
        reach: 3,
        home: Some(camp.center),
        old: Vec::new(),
        moved: BTreeMap::new(),
    }];
}

/// A flow over [`CELLS`] with all its lava poured.
fn molten(mut w: Land) -> (Land, Vec<Camp>) {
    let mut camps = vec![test_camp(2)];
    flow(&mut camps[0], WARNING_TICKS);
    w.run(&mut camps, 0..=LAST + 50);
    (w, camps)
}

fn stones(cells: &[Pos]) -> BTreeMap<Pos, &'static str> {
    cells.iter().map(|&p| (p, BASALT)).collect()
}

#[test]
fn it_warns_pours_slowly_cools_and_survives_a_save() {
    let mut camps = vec![test_camp(2)];
    let mut w = Land::default();
    assert!(camps[0].start_lava_flow(&mut w, 0, 7, None));
    assert!(!camps[0].start_lava_flow(&mut w, 0, 7, None));
    let plan = camps[0].trade.events.lava[0].cells.clone();
    w.tick(&mut camps, WARNING_TICKS - 1);
    assert!(w.poured.is_empty());
    w.tick(&mut camps, WARNING_TICKS);
    assert_eq!(w.poured.len(), 1);
    let saved = serde_json::to_string(&camps[0].trade.events).unwrap();
    camps[0].trade.events = serde_json::from_str(&saved).unwrap();
    let last = WARNING_TICKS + (plan.len() as u64 - 1) * STEP_TICKS;
    w.run(&mut camps, WARNING_TICKS..=last);
    assert_eq!(w.poured, plan);
    assert!(plan.len() <= MAX_SOURCES);
    w.tick(&mut camps, last + MOLTEN_TICKS - 1);
    assert_eq!(w.all(LAVA).len(), plan.len());
    w.tick(&mut camps, last + MOLTEN_TICKS);
    assert_eq!(w.blocks, stones(&plan));
    assert!(camps[0].trade.events.lava.is_empty() && w.records.is_empty());
}

#[test]
fn a_hole_dug_while_it_runs_cools_the_sources_that_reach_it() {
    let mut camps = vec![test_camp(2)];
    let mut w = Land::default();
    assert!(camps[0].start_lava_flow(&mut w, 0, 7, None));
    let mut now = WARNING_TICKS;
    for _ in 0..3 {
        w.tick(&mut camps, now);
        now += STEP_TICKS;
    }
    assert_eq!(w.poured.len(), 3);
    let reaches = |a: Pos, b: Pos| (a[0] - b[0]).abs() + (a[2] - b[2]).abs() <= 3;
    let near = w.poured[0];
    // Beside the vent, under a cell the flow has not poured yet.
    let hole = [near[0], near[1] - 1, near[2] + 1];
    assert!(!w.poured.contains(&[hole[0], near[1], hole[2]]));
    w.set(hole, AIR);
    // One of them is a player's by now.
    let own = w.poured[1];
    assert!(reaches(own, hole));
    w.pour(own);
    w.tick(&mut camps, now);
    for p in w.poured[..3].iter().filter(|&&p| reaches(p, hole)) {
        assert_eq!(w.at(*p), if *p == own { LAVA } else { BASALT }, "{p:?}");
    }
    for _ in 0..MAX_SOURCES {
        now += STEP_TICKS;
        w.tick(&mut camps, now);
    }
    // Nothing that can reach the hole was poured afterwards.
    assert!(w.poured[3..].iter().all(|&p| !reaches(p, hole)));
}

#[test]
fn lava_cools_without_the_trade_pass_the_events_or_a_camp() {
    use crate::core::prison;
    let (mut w, mut camps) = molten(Land::default());
    let mut gone = w.clone();
    let captive =
        prison::capture(7, 1, prison::Kind::Raider, true, false, Some([0, 0, 0])).unwrap();
    for c in &mut camps[0].colonists {
        c.prisoner = Some(captive.prisoner.clone());
    }
    camps[0].rt.rules.events_enabled = false;
    w.run(&mut camps, LAST + 100..=END);
    assert_eq!(w.blocks, stones(&CELLS));
    assert!(camps[0].trade.events.lava.is_empty());
    gone.run(&mut [], LAST + 100..=END);
    assert_eq!(gone.blocks, stones(&CELLS));
    assert!(gone.records.is_empty());
}

#[test]
fn a_players_own_lava_is_never_turned_to_stone() {
    let (mut w, mut camps) = molten(Land::default());
    let (taken, swapped, topped, beside) = (CELLS[0], CELLS[1], CELLS[2], [33, 64, 16]);
    w.set(taken, AIR);
    w.set(swapped, AIR);
    w.pour(swapped);
    w.pour(topped);
    w.pour(beside);
    w.run(&mut camps, LAST + 100..=END + 1000);
    let mut left = stones(&CELLS[3..]);
    left.extend([swapped, topped, beside].map(|p| (p, LAVA)));
    assert_eq!(w.blocks, left);
    assert!(w.records.is_empty());
    // Taken and poured again long after.
    w.pour(taken);
    w.reload();
    w.run(&mut camps, END + 1050..=END + 2000);
    assert_eq!(w.at(taken), LAVA);
}

#[test]
fn a_block_put_in_the_lava_stays() {
    let (mut w, mut camps) = molten(Land::default());
    w.set(CELLS[0], TORCH);
    w.set(CELLS[1], OBSIDIAN);
    w.run(&mut camps, LAST + 100..=END);
    let mut left = stones(&CELLS[2..]);
    left.extend([(CELLS[0], TORCH), (CELLS[1], OBSIDIAN)]);
    assert_eq!(w.blocks, left);
}

#[test]
fn lava_that_was_there_before_or_that_the_game_refused_is_not_the_events() {
    let mut w = Land::default();
    // Natural or a player's: on a planned cell and beside the flow.
    w.set(CELLS[1], LAVA);
    w.set([30, 64, 15], LAVA);
    w.refused.insert(CELLS[2]);
    let (mut w, mut camps) = molten(w);
    assert_eq!(w.poured, [CELLS[0], CELLS[3]]);
    w.pour(CELLS[2]);
    w.run(&mut camps, LAST + 100..=END);
    let mut left = stones(&[CELLS[0], CELLS[3]]);
    left.extend([CELLS[1], [30, 64, 15], CELLS[2]].map(|p| (p, LAVA)));
    assert_eq!(w.blocks, left);
}

#[test]
fn a_flow_does_not_cool_another_ones_lava() {
    let mut w = Land::default();
    let mut camps = vec![test_camp(2), test_camp(2)];
    camps[1].center = [0, 64, 20];
    flow(&mut camps[0], WARNING_TICKS);
    // The second one comes when the first two cells have the first one's lava.
    flow(&mut camps[1], WARNING_TICKS + STEP_TICKS + 50);
    camps[1].trade.events.lava[0].cells = vec![CELLS[0], CELLS[1], [33, 64, 15], [34, 64, 15]];
    w.run(&mut camps, 0..=END);
    assert_eq!(w.poured.len(), 6);
    let mut left = stones(&CELLS);
    left.extend([[33, 64, 15], [34, 64, 15]].map(|p| (p, LAVA)));
    assert_eq!(w.blocks, left);
    w.run(&mut camps, END + 50..=END + 500);
    assert!(w.all(LAVA).is_empty() && w.records.is_empty());
}

#[test]
fn lava_that_ran_from_the_sources_dries_and_leaves_no_stone() {
    let (mut w, mut camps) = molten(Land {
        runs: true,
        ..Land::default()
    });
    // The first source's lava covers the other cells, so they need none of their own.
    assert_eq!(w.poured, CELLS[..1]);
    assert_eq!(w.all(RUNNING).len(), 24);
    // Lava runs on from a player's source beside it.
    let own = [33, 64, 15];
    w.pour(own);
    w.run(&mut camps, LAST + 100..=END);
    let reach = |p: &Pos| (p[0] - own[0]).abs() + (p[2] - own[2]).abs() <= 3;
    assert!(!w.all(RUNNING).is_empty() && w.all(RUNNING).iter().all(reach));
    assert_eq!((w.all(LAVA), w.all(BASALT)), (vec![own], vec![CELLS[0]]));
    w.set(own, AIR);
    w.run(&mut camps, END + 50..=END + 100);
    assert_eq!(w.blocks, stones(&CELLS[..1]));
}

#[test]
fn unloaded_lava_cools_whenever_its_chunk_comes_back() {
    let (mut w, mut camps) = molten(Land::default());
    // A block put in just before the chunk goes, with no tick between.
    w.set(CELLS[3], OBSIDIAN);
    w.unloaded.extend([chunk_of(CELLS[1]), chunk_of(CELLS[3])]);
    w.run(&mut camps, LAST + 100..=END + 1000);
    assert!(camps[0].trade.events.lava.is_empty());
    assert_eq!(w.all(LAVA), [CELLS[1]]);
    w.reload();
    w.unloaded.clear();
    w.run(&mut [], 1_000_000..=1_000_050);
    let mut left = stones(&CELLS[..3]);
    left.insert(CELLS[3], OBSIDIAN);
    assert_eq!(w.blocks, left);
    assert!(w.records.is_empty());
}

/// Chunks and camps may all be on disk as of different ticks.
#[test]
fn a_crash_at_any_point_leaves_no_event_lava() {
    let mut w = Land::default();
    let mut camps = vec![test_camp(2)];
    flow(&mut camps[0], WARNING_TICKS);
    let mut ticks = vec![(0, w.clone(), camps.clone())];
    for now in (WARNING_TICKS..=END + STEP_TICKS).step_by(STEP_TICKS as usize) {
        w.tick(&mut camps, now);
        if now <= LAST + STEP_TICKS || now >= END - STEP_TICKS {
            ticks.push((now, w.clone(), camps.clone()));
        }
    }
    assert!(ticks.iter().any(|t| t.1.all(LAVA).len() == CELLS.len()));
    for (_, a, _) in &ticks {
        for (_, b, _) in &ticks {
            for (at, _, saved) in &ticks {
                let mut back = Land::default();
                for (from, west) in [(a, true), (b, false)] {
                    let side = |c: [i32; 2]| (c[0] < 2) == west;
                    let blocks = from.blocks.iter().filter(|(p, _)| side(chunk_of(**p)));
                    back.blocks.extend(blocks.map(|(p, id)| (*p, *id)));
                    let records = from.records.iter().filter(|(c, _)| side(**c));
                    back.records.extend(records.map(|(c, r)| (*c, r.clone())));
                }
                let mut camps = saved.clone();
                for now in (*at..=END + 4 * STEP_TICKS).step_by(STEP_TICKS as usize) {
                    back.tick(&mut camps, now);
                }
                assert!(back.all(LAVA).is_empty(), "tick {at}");
                assert!(back.blocks.keys().all(|p| CELLS.contains(p)));
                assert!(back.records.is_empty() && camps[0].trade.events.lava.is_empty());
            }
        }
    }
}

#[test]
fn a_change_in_the_last_tick_before_a_crash_still_wins() {
    let (mut w, mut camps) = molten(Land::default());
    w.set(CELLS[0], AIR);
    w.set(CELLS[1], OBSIDIAN);
    w.reload();
    w.run(&mut camps, LAST + 100..=LAST + 100);
    w.pour(CELLS[0]);
    w.run(&mut camps, LAST + 150..=END);
    let mut left = stones(&CELLS[2..]);
    left.extend([(CELLS[0], LAVA), (CELLS[1], OBSIDIAN)]);
    assert_eq!(w.blocks, left);
}

/// A flow as older saves have it, with `placed` of its cells counted as poured.
fn old_flow(placed: usize, cool_at: Option<u64>) -> (Land, Vec<Camp>) {
    let mut w = Land::default();
    for p in &CELLS[..placed] {
        w.set(*p, LAVA);
    }
    let mut camp = test_camp(2);
    camp.trade.events.lava = serde_json::from_value(serde_json::json!([{
        "next": 1000, "cells": CELLS, "placed": placed, "cool_at": cool_at, "reach": 3
    }]))
    .unwrap();
    (w, vec![camp])
}

#[test]
fn a_flow_from_an_older_save_goes_on_and_ends_safely() {
    let (mut w, mut camps) = old_flow(2, None);
    w.run(&mut camps, 1000..=1250);
    assert_eq!(w.poured, CELLS[2..]);
    w.run(&mut camps, 1300..=1250 + MOLTEN_TICKS);
    assert_eq!(w.blocks, stones(&CELLS));
    assert!(camps[0].trade.events.lava.is_empty() && w.records.is_empty());

    let (mut w, mut camps) = old_flow(4, Some(5000));
    // Lava that only ran into a cell, a block a player put in one, and a chunk that is far away.
    w.set(CELLS[0], RUNNING);
    w.set(CELLS[1], OBSIDIAN);
    w.unloaded.insert(chunk_of(CELLS[3]));
    w.run(&mut camps, 1000..=6000);
    assert_eq!(camps[0].trade.events.lava[0].old, CELLS[3..]);
    w.unloaded.clear();
    w.run(&mut camps, 6050..=6200);
    let mut left = stones(&CELLS[2..]);
    left.extend([(CELLS[0], RUNNING), (CELLS[1], OBSIDIAN)]);
    assert_eq!(w.blocks, left);
    assert!(camps[0].trade.events.lava.is_empty() && w.records.is_empty());
}

/// The camp and the chunks can be saved at different moments while an old flow is handed over.
#[test]
fn a_crash_during_the_hand_over_of_an_old_flow_leaves_no_lava() {
    let (mut w, mut camps) = old_flow(4, Some(5000));
    let mut ticks = vec![(w.clone(), camps[0].trade.events.clone())];
    for now in (1000..=1000 + SAVE_LEAD + 20).step_by(20) {
        w.tick(&mut camps, now);
        ticks.push((w.clone(), camps[0].trade.events.clone()));
    }
    assert!(camps[0].trade.events.lava[0].old.is_empty());
    for (i, (world, _)) in ticks.iter().enumerate() {
        for (_, events) in &ticks {
            // The save asked for on the first tick has run long before the camp forgets its sources.
            let forgot = events.lava[0].home.is_some() && events.lava[0].old.is_empty();
            if i == 0 && forgot {
                continue;
            }
            let saved = serde_json::to_string(events).unwrap();
            let mut back = world.clone();
            back.reload();
            let mut camps = vec![test_camp(2)];
            camps[0].trade.events = serde_json::from_str(&saved).unwrap();
            back.run(&mut camps, 1050..=5200);
            assert_eq!(back.blocks, stones(&CELLS));
            assert!(back.records.is_empty() && camps[0].trade.events.lava.is_empty());
        }
    }
}

#[test]
fn a_saved_flow_without_a_reach_watches_the_widest_one() {
    let old: crate::core::lava_flow::LavaFlow =
        serde_json::from_str(r#"{"next":1,"cells":[[0,64,0]],"placed":0}"#).unwrap();
    assert_eq!(old.reach, 7);
}

#[test]
fn old_saves_load_without_lava() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("lava");
    let loaded: EventState = serde_json::from_value(saved).unwrap();
    assert!(loaded.lava.is_empty());
}
