use super::events_framework_tests::test_camp;
use crate::core::camp::Camp;
use crate::core::events::EventState;
use crate::core::river_flood::{
    CELLS_PER_TICK, FLOOD_RADIUS, FloodCell, FloodEffect, FloodNote, FloodProbe, FloodRecord,
    FloodStage, MAX_FLOOD_CELLS, SAVE_LEAD, below, chunk_of, flood_step, plan_flood,
};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const AIR: &str = "minecraft:air";
const WATER: &str = "minecraft:water";
const STREAM: &str = "flowing";
const STONE: &str = "minecraft:stone";
const DIRT: &str = "minecraft:dirt";
const GRASS: &str = "minecraft:grass_block";
const PLANT: &str = "minecraft:short_grass";
const TORCH: &str = "minecraft:torch";
const FENCE: &str = "minecraft:oak_fence";
const WET_FENCE: &str = "minecraft:oak_fence[waterlogged=true]";
const ICE: &str = "minecraft:ice";

/// Flat ground at y 63 with a river along x = 0 whose surface is y 63.
#[derive(Clone, Default)]
struct River {
    /// Only blocks that differ from the ground, by id.
    blocks: BTreeMap<Pos, &'static str>,
    records: BTreeMap<[i32; 2], Arc<FloodRecord>>,
    unloaded: BTreeSet<[i32; 2]>,
    known: BTreeSet<[i32; 2]>,
    notes: Vec<FloodNote>,
    /// No flood further than this from the middle.
    bound: Option<i32>,
    /// The first x of another colony's land.
    foreign: Option<i32>,
    /// Cells the game refuses to fill.
    refused: BTreeSet<Pos>,
    writes: usize,
    /// Saves the mod asked for.
    saves: u32,
}

impl River {
    fn natural(p: Pos) -> &'static str {
        match p {
            [0, 63, _] => WATER,
            [_, y, _] if y <= 63 => STONE,
            _ => AIR,
        }
    }

    fn at(&self, p: Pos) -> &'static str {
        self.blocks.get(&p).copied().unwrap_or(River::natural(p))
    }

    fn holds(id: &str) -> bool {
        [WATER, WET_FENCE, ICE].contains(&id)
    }

    fn watched(&self, p: Pos, stage: Option<FloodStage>) -> bool {
        self.records.get(&chunk_of(p)).is_some_and(|r| {
            r.parts.iter().flat_map(|part| &part.cells).any(|c| match stage {
                Some(stage) => c.pos == p && c.stage == stage,
                None => c.pos == p || below(c.pos) == p,
            })
        })
    }

    /// Any change, told to the mod as the game tells it.
    fn set(&mut self, p: Pos, id: &'static str) {
        if self.at(p) == id {
            return;
        }
        if self.watched(p, None) {
            self.notes.push(FloodNote::Changed {
                pos: p,
                held: River::holds(id),
                block: id.to_owned(),
            });
        }
        if River::natural(p) == id {
            self.blocks.remove(&p);
        } else {
            self.blocks.insert(p, id);
        }
    }

    /// A player's bucket; into standing water it changes no block.
    fn pour(&mut self, p: Pos) {
        let flood = self.watched(p, Some(FloodStage::Wet));
        self.set(p, WATER);
        if flood {
            self.notes.push(FloodNote::Poured(p));
        }
    }

    /// Grass under water turns to dirt.
    fn decay(&mut self) {
        let grass: Vec<Pos> = self
            .blocks
            .iter()
            .filter(|&(p, id)| *id == GRASS && self.at([p[0], p[1] + 1, p[2]]) == WATER)
            .map(|(p, _)| *p)
            .collect();
        for p in grass {
            self.set(p, DIRT);
        }
    }

    fn cells(&self) -> Vec<FloodCell> {
        self.records
            .values()
            .flat_map(|r| &r.parts)
            .flat_map(|p| p.cells.clone())
            .collect()
    }

    /// Water above the river.
    fn risen(&self) -> usize {
        self.blocks
            .iter()
            .filter(|(p, id)| p[1] > 63 && River::holds(id))
            .count()
    }

    /// What a restart leaves of the world: nothing the mod kept in memory.
    fn reload(&mut self) {
        self.known.clear();
        self.notes.clear();
    }

    fn run(&mut self, camps: &mut [Camp], ticks: std::ops::RangeInclusive<u64>) {
        for now in ticks {
            flood_step(self, camps, now);
            self.decay();
        }
    }
}

impl World for River {
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn block_id(&self, p: Pos) -> Option<String> {
        Some(self.at(p))
            .filter(|id| *id != AIR && !self.unloaded.contains(&chunk_of(p)))
            .map(str::to_owned)
    }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        assert_eq!(id, GRASS);
        self.set(at, GRASS);
        true
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool {
        self.foreign.is_some_and(|x| p[0] >= x)
    }
    fn persist_soon(&mut self) {
        self.saves += 1;
    }
    fn event_flood_river(&self, center: Pos, _radius: i32) -> Option<Pos> {
        Some([0, 63, center[2]])
    }
    fn event_flood_probe(&self, p: Pos) -> FloodProbe {
        let outside = |b: i32| p[0].abs() > b || p[2].abs() > b;
        if self.unloaded.contains(&chunk_of(p)) || self.bound.is_some_and(outside) {
            return FloodProbe::Keep;
        }
        match self.at(p) {
            AIR => FloodProbe::Air,
            WATER => FloodProbe::Water,
            STREAM => FloodProbe::Stream,
            PLANT => FloodProbe::Plant(PLANT.to_owned()),
            STONE | DIRT | GRASS => FloodProbe::Solid,
            _ => FloodProbe::Keep,
        }
    }
    fn event_flood_fill(&mut self, p: Pos) -> bool {
        if self.refused.contains(&p)
            || !matches!(
                self.event_flood_probe(p),
                FloodProbe::Air | FloodProbe::Plant(_)
            )
        {
            return false;
        }
        self.writes += 1;
        self.set(p, WATER);
        true
    }
    fn event_flood_drain(&mut self, p: Pos, plant: Option<&str>) -> bool {
        if self.unloaded.contains(&chunk_of(p)) {
            return false;
        }
        let dry = match self.at(p) {
            WATER | ICE if plant.is_some() => PLANT,
            WATER | ICE => AIR,
            WET_FENCE => FENCE,
            _ => return true,
        };
        self.writes += 1;
        self.set(p, dry);
        true
    }
    fn event_flood_held(&self, p: Pos) -> bool {
        !self.unloaded.contains(&chunk_of(p)) && River::holds(self.at(p))
    }
    fn event_flood_chunks(&mut self) -> Vec<([i32; 2], bool)> {
        let loaded: BTreeSet<[i32; 2]> = self
            .records
            .keys()
            .filter(|c| !self.unloaded.contains(*c))
            .copied()
            .collect();
        let known = std::mem::replace(&mut self.known, loaded.clone());
        loaded.into_iter().map(|c| (c, !known.contains(&c))).collect()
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
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded.contains(&chunk_of(p)) {
            return BlockView::Unloaded;
        }
        match self.at(p) {
            AIR => BlockView::Air,
            id => BlockView::Block {
                id: id.to_owned(),
                mature: false,
            },
        }
    }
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

const HOME: Pos = [0, 64, 0];

/// A small flood, started on tick 0 and filled, that ends on tick `until`.
fn flooded(mut w: River, until: u64) -> (River, Vec<Camp>) {
    w.bound = Some(15);
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, until));
    w.run(&mut camps, 1..=5);
    assert!(w.cells().iter().all(|c| c.stage == FloodStage::Wet));
    (w, camps)
}

#[test]
fn water_rises_one_block_within_bounds() {
    let wet = plan_flood(&River::default(), [0, 63, 0], &[], HOME);
    assert!(!wet.is_empty() && wet.len() <= MAX_FLOOD_CELLS);
    assert!(wet.iter().all(|c| c.pos[1] == 64
        && c.pos[0].abs() <= FLOOD_RADIUS
        && c.pos[2].abs() <= FLOOD_RADIUS));
}

#[test]
fn player_blocks_are_neither_filled_nor_within_spill_reach() {
    let mut w = River::default();
    w.set([5, 64, 0], TORCH);
    let wet = plan_flood(&w, [0, 63, 0], &[], HOME);
    assert!(!wet.is_empty());
    assert!(
        wet.iter()
            .all(|c| (c.pos[0] - 5).abs() + c.pos[2].abs() > 7)
    );
}

#[test]
fn fields_and_huts_stay_out_of_spill_reach() {
    use crate::core::Work;
    use crate::core::camp::{Workplace, Zone, ZoneKind};
    let mut camp = test_camp(2);
    camp.zones
        .push(Zone::new(1, ZoneKind::Farm, [8, 63, -12], [10, 63, -10]));
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Farm,
        tier: 1,
        origin: [12, 64, 12],
        rot: 0,
        station: [12, 64, 12],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    let mut w = River::default();
    assert!(camp.start_river_flood(&mut w, 0, 10));
    let cells = w.cells();
    assert!(!cells.is_empty());
    for c in &cells {
        let [x, _, z] = c.pos;
        // The zone is padded one block, the hut four; water runs seven.
        let field = (7 - x).max(x - 11).max(0) + (-13 - z).max(z + 9).max(0);
        let hut = (8 - x).max(x - 16).max(0) + (8 - z).max(z - 16).max(0);
        assert!(field > 7 && hut > 7, "{:?}", c.pos);
    }
}

#[test]
fn a_tick_fills_and_drains_a_bounded_number_of_cells() {
    let mut w = River::default();
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 100));
    let planned = w.cells().len();
    assert!(planned > 4 * CELLS_PER_TICK);
    for now in 1..200 {
        w.writes = 0;
        flood_step(&mut w, &mut camps, now);
        assert!(w.writes <= CELLS_PER_TICK, "tick {now}: {}", w.writes);
        if now == 50 {
            assert_eq!(w.risen(), planned);
            assert_eq!(w.writes, 0);
        }
    }
    assert!(w.blocks.is_empty() && w.records.is_empty());
    assert!(camps[0].trade.events.floods.is_empty());
}

#[test]
fn plants_and_the_grass_below_are_put_back() {
    let mut w = River::default();
    w.set([3, 63, 3], GRASS);
    w.set([3, 64, 3], PLANT);
    w.set([4, 63, 3], GRASS);
    let before = w.blocks.clone();
    let (mut w, mut camps) = flooded(w, 50);
    assert_eq!((w.at([3, 64, 3]), w.at([3, 63, 3])), (WATER, DIRT));
    w.run(&mut camps, 6..=60);
    assert_eq!(w.blocks, before);
}

#[test]
fn grass_is_not_put_back_over_a_players_change() {
    let mut w = River::default();
    for x in 1..=5 {
        w.set([x, 63, 3], GRASS);
    }
    let (mut w, mut camps) = flooded(w, 50);
    // Replaced; dug and filled with dirt again; built over; only the water taken.
    w.set([1, 63, 3], STONE);
    w.set([2, 63, 3], AIR);
    w.run(&mut camps, 6..=6);
    w.set([2, 63, 3], DIRT);
    w.set([3, 64, 3], STONE);
    w.set([4, 64, 3], AIR);
    w.run(&mut camps, 7..=60);
    let ground = [1, 2, 3, 4, 5].map(|x| w.at([x, 63, 3]));
    assert_eq!(ground, [STONE, DIRT, DIRT, GRASS, GRASS]);
    assert!(w.records.is_empty());
}

#[test]
fn a_players_water_beside_the_flood_is_never_touched() {
    let mut w = River::default();
    w.set([4, 64, 0], WATER);
    w.set([-4, 64, 0], STREAM);
    let (mut w, mut camps) = flooded(w, 50);
    let cells: BTreeSet<Pos> = w.cells().iter().map(|c| c.pos).collect();
    for p in [[4, 64, 0], [5, 64, 0], [3, 64, 0], [-4, 64, 0], [-3, 64, 0]] {
        assert!(!cells.contains(&p), "{p:?}");
    }
    // A dry cell on the rim that gets a player's source while the water is up.
    let rim = [9, 64, 5];
    assert!(cells.contains(&[8, 64, 5]) && !cells.contains(&rim));
    w.pour(rim);
    w.run(&mut camps, 6..=60);
    let left: Vec<Pos> = w.blocks.keys().copied().collect();
    assert_eq!(left, [[-4, 64, 0], [4, 64, 0], rim]);
}

#[test]
fn edits_before_the_fill_win() {
    let mut w = River {
        bound: Some(15),
        ..River::default()
    };
    w.set([3, 64, 3], PLANT);
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    w.set([3, 64, 3], AIR);
    w.set([5, 64, 5], FENCE);
    w.pour([6, 64, -6]);
    w.run(&mut camps, 1..=5);
    assert!(w.risen() > 100);
    assert_eq!(w.at([5, 64, 5]), FENCE);
    w.run(&mut camps, 6..=60);
    assert_eq!(
        w.blocks,
        BTreeMap::from([([5, 64, 5], FENCE), ([6, 64, -6], WATER)])
    );
}

#[test]
fn edits_during_the_flood_win() {
    let mut w = River::default();
    w.set([2, 64, 2], PLANT);
    let (mut w, mut camps) = flooded(w, 50);
    // The water is taken with a bucket, once for good and once to pour own water there later.
    w.set([2, 64, 2], AIR);
    w.set([3, 64, 3], AIR);
    w.run(&mut camps, 6..=6);
    w.pour([3, 64, 3]);
    // Own water into the flood's, blocks in it, and a block that keeps the flood's water inside.
    w.pour([4, 64, 4]);
    w.set([5, 64, 5], STONE);
    w.set([6, 64, 6], WET_FENCE);
    w.set([7, 64, 7], ICE);
    w.run(&mut camps, 7..=60);
    assert_eq!(
        w.blocks,
        BTreeMap::from([
            ([3, 64, 3], WATER),
            ([4, 64, 4], WATER),
            ([5, 64, 5], STONE),
            ([6, 64, 6], FENCE),
        ])
    );
}

#[test]
fn a_source_placed_after_the_water_went_stays() {
    let (mut w, mut camps) = flooded(River::default(), 50);
    w.run(&mut camps, 6..=60);
    assert!(w.blocks.is_empty());
    w.pour([1, 64, 1]);
    w.run(&mut camps, 61..=61 + 3 * SAVE_LEAD);
    w.reload();
    w.run(&mut camps, 200..=300);
    assert_eq!(w.blocks, BTreeMap::from([([1, 64, 1], WATER)]));
}

#[test]
fn a_cell_the_game_did_not_fill_is_not_the_floods() {
    let refused = [2, 64, 2];
    let mut w = River::default();
    w.refused.insert(refused);
    let (mut w, mut camps) = flooded(w, 50);
    assert!(w.risen() > 100 && w.cells().iter().all(|c| c.pos != refused));
    w.pour(refused);
    w.run(&mut camps, 6..=60);
    assert_eq!(w.blocks, BTreeMap::from([(refused, WATER)]));
}

#[test]
fn unloaded_cells_fill_only_while_the_flood_lasts() {
    let mut w = River {
        bound: Some(15),
        ..River::default()
    };
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    let (late, never) = ([0, 0], [-1, -1]);
    w.unloaded.extend([late, never]);
    w.run(&mut camps, 1..=20);
    let wet = |w: &River, c: [i32; 2]| {
        let filled = |(p, id): (&Pos, &&str)| chunk_of(*p) == c && *id == WATER;
        w.blocks.iter().any(filled)
    };
    assert!(wet(&w, [0, -1]) && !wet(&w, late) && !wet(&w, never));
    w.unloaded.remove(&late);
    w.run(&mut camps, 21..=30);
    assert!(wet(&w, late));
    w.run(&mut camps, 31..=60);
    w.unloaded.clear();
    w.run(&mut camps, 61..=70);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn unloaded_water_drains_whenever_its_chunk_comes_back() {
    let (mut w, mut camps) = flooded(River::default(), 50);
    w.unloaded.insert([0, 0]);
    w.run(&mut camps, 6..=300);
    assert!(camps[0].trade.events.floods.is_empty());
    assert!(w.risen() > 0);
    w.reload();
    w.unloaded.clear();
    w.run(&mut [], 1_000_000..=1_000_005);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn another_colonys_land_is_out_of_reach() {
    let mut w = River {
        foreign: Some(17),
        ..River::default()
    };
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    let east = |w: &River| w.cells().iter().map(|c| c.pos[0]).max();
    assert_eq!(east(&w), Some(9));
    // A colony founded nearer, between the plan and the water.
    w.foreign = Some(12);
    w.run(&mut camps, 1..=20);
    assert_eq!(east(&w), Some(4));
    assert!(w.risen() > 0 && w.blocks.keys().all(|p| p[0] <= 4));
}

#[test]
fn two_camps_never_share_a_cell() {
    let mut w = River::default();
    let mut camps = vec![test_camp(2), test_camp(2)];
    camps[1].center = [0, 64, 20];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    let first: BTreeSet<Pos> = w.cells().iter().map(|c| c.pos).collect();
    assert!(camps[1].start_river_flood(&mut w, 0, 100));
    let all = w.cells();
    let unique: BTreeSet<Pos> = all.iter().map(|c| c.pos).collect();
    assert!(unique.len() > first.len());
    assert_eq!(unique.len(), all.len());
    w.run(&mut camps, 1..=80);
    assert_eq!(w.risen(), all.len() - first.len());
    assert!(first.iter().all(|&p| w.at(p) == AIR));
    w.run(&mut camps, 81..=120);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn a_flood_ends_without_the_trade_pass_or_a_camp() {
    use crate::core::prison;
    use crate::core::traders::SCAN;
    let (mut w, mut camps) = flooded(River::default(), 50);
    let captive = prison::capture(7, 1, prison::Kind::Raider, true, false, Some([0, 0, 0])).unwrap();
    for c in &mut camps[0].colonists {
        c.prisoner = Some(captive.prisoner.clone());
    }
    let mut gone = w.clone();
    for now in 6..=60 + SCAN {
        camps[0].trade_tick(&mut w, now);
        flood_step(&mut w, &mut camps, now);
    }
    assert!(w.blocks.is_empty() && camps[0].trade.events.floods.is_empty());
    gone.run(&mut [], 6..=60);
    assert!(gone.blocks.is_empty() && gone.records.is_empty());
}

/// Every chunk may be on disk as of another tick than its neighbour and than the camps.
#[test]
fn a_crash_at_any_point_leaves_no_water_and_loses_nothing() {
    const UNTIL: u64 = 8;
    let mut w = River {
        bound: Some(15),
        ..River::default()
    };
    for x in -5..6 {
        w.set([x, 63, 4], if x == 0 { WATER } else { GRASS });
        w.set([x, 64, 4], PLANT);
    }
    w.set([8, 64, -8], TORCH);
    let pristine = w.blocks.clone();
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, UNTIL));
    let mut ticks = vec![w.clone()];
    for now in 1..=UNTIL + 6 {
        w.run(&mut camps, now..=now);
        ticks.push(w.clone());
    }
    assert_eq!(w.blocks, pristine);
    assert!(ticks.iter().any(|t| t.risen() > CELLS_PER_TICK));

    let even = |c: [i32; 2]| (c[0] + c[1]).rem_euclid(2) == 0;
    for a in &ticks {
        for b in &ticks {
            for start in [1, UNTIL + 1] {
                let mut back = River {
                    bound: Some(15),
                    ..River::default()
                };
                for (from, side) in [(a, true), (b, false)] {
                    let blocks = from.blocks.iter().filter(|(p, _)| even(chunk_of(**p)) == side);
                    back.blocks.extend(blocks.map(|(p, id)| (*p, *id)));
                    let records = from.records.iter().filter(|(c, _)| even(**c) == side);
                    back.records.extend(records.map(|(c, r)| (*c, r.clone())));
                }
                back.run(&mut [], start..=start + UNTIL + 6);
                assert_eq!(back.blocks, pristine);
                assert!(back.records.is_empty());
            }
        }
    }
}

#[test]
fn a_change_in_the_last_tick_before_a_crash_still_wins() {
    let (mut w, mut camps) = flooded(River::default(), 50);
    w.set([2, 64, 2], AIR);
    w.set([3, 64, 3], STONE);
    w.reload();
    w.run(&mut camps, 6..=6);
    w.pour([2, 64, 2]);
    w.run(&mut camps, 7..=60);
    assert_eq!(
        w.blocks,
        BTreeMap::from([([2, 64, 2], WATER), ([3, 64, 3], STONE)])
    );
}

#[test]
fn old_saves_load_without_floods() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("floods");
    let old: EventState = serde_json::from_value(saved).unwrap();
    assert_eq!(old.floods, Vec::<FloodEffect>::new());
    let _: FloodCell = serde_json::from_str(r#"{"pos":[0,64,0]}"#).unwrap();
}

/// A flood as older saves have it: filled cells outward from the river, then the rim in order.
fn old_flood(until: u64) -> (River, Camp) {
    let mut w = River::default();
    let wet = [[0, 64, 0], [0, 64, 1], [1, 64, 0], [-1, 64, 0], [1, 64, 1]];
    let rim = [[-2, 64, 0], [-1, 64, 1], [0, 64, -1], [2, 64, 0], [2, 64, 1]];
    for p in wet {
        w.set(p, WATER);
    }
    let cells: Vec<_> = wet
        .iter()
        .chain(&rim)
        .map(|p| match p {
            [1, 64, 0] => serde_json::json!({"pos": p, "plant": PLANT}),
            _ => serde_json::json!({"pos": p}),
        })
        .collect();
    let mut camp = test_camp(2);
    camp.trade.events.floods = serde_json::from_value(serde_json::json!([{
        "until": until, "cells": cells, "fill_at": 40, "restored_at": 0
    }]))
    .unwrap();
    (w, camp)
}

#[test]
fn a_flood_from_an_older_save_ends_safely() {
    let (mut w, camp) = old_flood(200);
    // A player's source on its rim, and a cell whose water they took.
    w.pour([2, 64, 0]);
    w.set([0, 64, 1], AIR);
    let mut camps = vec![camp];
    w.unloaded.insert([-1, 0]);
    w.run(&mut camps, 100..=150);
    assert!(w.saves > 0);
    assert_eq!(camps[0].trade.events.floods[0].cells.len(), 1);
    w.pour([0, 64, 1]);
    w.unloaded.clear();
    w.run(&mut camps, 151..=300);
    assert!(camps[0].trade.events.floods.is_empty() && w.records.is_empty());
    assert_eq!(
        w.blocks,
        BTreeMap::from([
            ([0, 64, 1], WATER),
            ([1, 64, 0], PLANT),
            ([2, 64, 0], WATER)
        ])
    );
}

/// The camp and the chunks can be saved at different moments while an old flood is handed over.
#[test]
fn a_crash_during_the_hand_over_of_an_old_flood_leaves_no_water() {
    let (mut w, camp) = old_flood(200);
    let mut camps = vec![camp];
    let encode = |camps: &[Camp]| serde_json::to_string(&camps[0].trade.events).unwrap();
    let mut ticks = vec![(w.clone(), encode(&camps))];
    for now in 100..=100 + SAVE_LEAD + 5 {
        w.run(&mut camps, now..=now);
        ticks.push((w.clone(), encode(&camps)));
    }
    assert!(camps[0].trade.events.floods.iter().all(|f| f.cells.is_empty()));
    // The save asked for on the first tick has run long before the camp forgets its cells.
    let handed = |saved: &str| {
        let events: EventState = serde_json::from_str(saved).unwrap();
        events.floods.iter().all(|f| f.cells.is_empty())
    };
    for (world_at, (world, _)) in ticks.iter().enumerate() {
        for (_, saved) in &ticks {
            if world_at == 0 && handed(saved) {
                continue;
            }
            let mut back = world.clone();
            back.reload();
            let mut camps = vec![test_camp(2)];
            camps[0].trade.events = serde_json::from_str(saved).unwrap();
            back.run(&mut camps, 150..=300);
            assert_eq!(back.blocks, BTreeMap::from([([1, 64, 0], PLANT)]));
            assert!(back.records.is_empty());
            assert!(camps[0].trade.events.floods.is_empty());
        }
    }
}
