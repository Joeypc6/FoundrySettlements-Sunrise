use super::events_framework_tests::test_camp;
use crate::core::camp::Camp;
use crate::core::events::EventState;
use crate::core::river_flood::{
    CELLS_PER_TICK, FLOOD_RADIUS, FloodCell, FloodProbe, FloodRecord, Fluid, MAX_FLOOD_CELLS,
    RETRY_TICKS, chunk_of, fluid_step, plan_flood,
};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) const AIR: &str = "minecraft:air";
pub(super) const WATER: &str = "minecraft:water";
const STREAM: &str = "flowing water";
pub(super) const LAVA: &str = "minecraft:lava";
const FLOOD: &str = "foundry_settlements:flood_water";
pub(super) const EVENT_LAVA: &str = "foundry_settlements:event_lava";
/// Event lava that runs; the game gives it the same block id as a source.
pub(super) const RUNNING: &str = "running event lava";
pub(super) const STONE: &str = "minecraft:stone";
pub(super) const BASALT: &str = "minecraft:basalt";
const DIRT: &str = "minecraft:dirt";
const GRASS: &str = "minecraft:grass_block";
const PLANT: &str = "minecraft:short_grass";
pub(super) const TORCH: &str = "minecraft:torch";
const ICE: &str = "minecraft:ice";

/// Flat ground at y 63. Blocks and records are kept per chunk, as the game saves them.
#[derive(Clone, Default)]
pub(super) struct Land {
    /// Only blocks that differ from the ground, by id.
    pub blocks: BTreeMap<Pos, &'static str>,
    pub records: BTreeMap<[i32; 2], FloodRecord>,
    pub unloaded: BTreeSet<[i32; 2]>,
    /// A river runs along x = 0 with its surface at y 63.
    river: bool,
    /// Chunks whose record can't be read just now.
    unreadable: BTreeSet<[i32; 2]>,
    /// Cells the game refuses to change.
    refused: BTreeSet<Pos>,
    /// No flood further than this from the middle.
    bound: Option<i32>,
    /// The first x of another colony's land.
    pub foreign: Option<i32>,
    writes: usize,
    /// Fluid blocks still to report themselves.
    looks: VecDeque<Pos>,
}

impl Land {
    fn river() -> Land {
        Land {
            river: true,
            ..Land::default()
        }
    }

    fn natural(&self, p: Pos) -> &'static str {
        match p {
            [0, 63, _] if self.river => WATER,
            [_, y, _] if y <= 63 => STONE,
            _ => AIR,
        }
    }

    pub fn at(&self, p: Pos) -> &'static str {
        self.blocks.get(&p).copied().unwrap_or(self.natural(p))
    }

    pub fn set(&mut self, p: Pos, id: &'static str) {
        if self.natural(p) == id {
            self.blocks.remove(&p);
        } else {
            self.blocks.insert(p, id);
        }
    }

    /// A write by the mod; whether the game took it.
    fn write(&mut self, p: Pos, id: &'static str) -> bool {
        assert!(!self.unloaded.contains(&chunk_of(p)));
        if self.refused.contains(&p) {
            return false;
        }
        self.writes += 1;
        self.set(p, id);
        true
    }

    pub fn all(&self, id: &str) -> Vec<Pos> {
        let same = self.blocks.iter().filter(|(_, b)| **b == id);
        same.map(|(p, _)| *p).collect()
    }

    fn cells(&self) -> Vec<FloodCell> {
        let parts = self.records.values().flat_map(|r| &r.parts);
        parts.flat_map(|p| p.cells.clone()).collect()
    }

    /// What the game does in a tick: grass dies under water, lava runs three blocks and dries.
    fn game(&mut self) {
        for [x, y, z] in self.all(FLOOD) {
            if self.at([x, y - 1, z]) == GRASS {
                self.set([x, y - 1, z], DIRT);
            }
        }
        let mut fed = BTreeSet::new();
        for [x, y, z] in self.all(EVENT_LAVA) {
            for dx in -3_i32..=3 {
                let rest = 3 - dx.abs();
                fed.extend((-rest..=rest).map(|dz| [x + dx, y, z + dz]));
            }
        }
        for p in self.all(RUNNING) {
            if !fed.contains(&p) {
                self.set(p, AIR);
            }
        }
        for p in fed {
            if self.at(p) == AIR {
                self.set(p, RUNNING);
            }
        }
    }

    pub fn run(&mut self, camps: &mut [Camp], ticks: impl IntoIterator<Item = u64>) {
        for now in ticks {
            fluid_step(self, Some(&mut *camps), now);
            self.game();
        }
    }

    /// The same while the save of the camps can't be read.
    pub fn run_paused(&mut self, ticks: impl IntoIterator<Item = u64>) {
        for now in ticks {
            assert!(!fluid_step(self, None, now));
            self.game();
        }
    }

    /// The chunks of `a` that `side` picks and the others of `b`, as a crash can leave them.
    pub fn mixed(a: &Land, b: &Land, side: fn([i32; 2]) -> bool) -> Land {
        let mut out = Land {
            river: a.river,
            bound: a.bound,
            ..Land::default()
        };
        for (from, picked) in [(a, true), (b, false)] {
            let blocks = from.blocks.iter().filter(|(p, _)| side(chunk_of(**p)) == picked);
            out.blocks.extend(blocks.map(|(p, id)| (*p, *id)));
            let records = from.records.iter().filter(|(c, _)| side(**c) == picked);
            out.records.extend(records.map(|(c, r)| (*c, r.clone())));
        }
        out
    }
}

impl World for Land {
    fn event_flood_river(&self, center: Pos, _radius: i32) -> Option<Pos> {
        Some([0, 63, center[2]])
    }
    fn event_volcanic(&self, _p: Pos) -> bool {
        true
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
            LAVA => FloodProbe::Lava,
            FLOOD => FloodProbe::Source(Fluid::Water),
            EVENT_LAVA => FloodProbe::Source(Fluid::Lava),
            RUNNING => FloodProbe::Running,
            PLANT => FloodProbe::Plant(PLANT.to_owned()),
            STONE | DIRT | GRASS | BASALT => FloodProbe::Solid,
            _ => FloodProbe::Keep,
        }
    }
    fn event_fluid_put(&mut self, p: Pos, fluid: Fluid) {
        let recorded = self.records[&chunk_of(p)].parts.iter();
        assert!(recorded.flat_map(|r| &r.cells).any(|c| c.pos == p));
        self.write(
            p,
            match fluid {
                Fluid::Water => FLOOD,
                Fluid::Lava => EVENT_LAVA,
            },
        );
    }
    fn event_fluid_clear(&mut self, p: Pos, leave: Option<&str>) -> bool {
        let left = [PLANT, BASALT].into_iter().find(|id| Some(*id) == leave);
        assert_eq!(left, leave);
        self.write(p, left.unwrap_or(AIR))
    }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        assert_eq!(id, GRASS);
        self.write(at, GRASS)
    }
    fn event_fluid_chunks(&mut self, now: u64) -> Vec<[i32; 2]> {
        let due = |(c, r): &(&[i32; 2], &FloodRecord)| !self.unloaded.contains(*c) && r.next() <= now;
        self.records.iter().filter(due).map(|(c, _)| *c).collect()
    }
    fn event_fluid_record(&mut self, chunk: [i32; 2]) -> Option<FloodRecord> {
        (!self.unloaded.contains(&chunk) && !self.unreadable.contains(&chunk))
            .then(|| self.records.get(&chunk).cloned().unwrap_or_default())
    }
    fn set_event_fluid_record(&mut self, chunk: [i32; 2], record: &FloodRecord) -> bool {
        assert!(!self.unloaded.contains(&chunk) && !self.unreadable.contains(&chunk));
        if record.parts.is_empty() {
            self.records.remove(&chunk);
        } else {
            let saved = serde_json::to_string(record).unwrap();
            let read = serde_json::from_str(&saved).unwrap();
            assert_eq!(*record, read);
            self.records.insert(chunk, read);
        }
        true
    }
    fn event_fluid_strays(&mut self, max: usize) -> Vec<Pos> {
        if self.looks.is_empty() {
            let mut all = [FLOOD, EVENT_LAVA, RUNNING].map(|id| self.all(id)).concat();
            all.retain(|p| !self.unloaded.contains(&chunk_of(*p)));
            self.looks.extend(all);
        }
        let n = self.looks.len().min(max);
        self.looks.drain(..n).collect()
    }
    fn block_id(&self, p: Pos) -> Option<String> {
        Some(self.at(p))
            .filter(|id| *id != AIR && !self.unloaded.contains(&chunk_of(p)))
            .map(str::to_owned)
    }
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded.contains(&chunk_of(p)) {
            return BlockView::Unloaded;
        }
        self.block_id(p)
            .map_or(BlockView::Air, |id| BlockView::Block { id, mature: false })
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool {
        self.foreign.is_some_and(|x| p[0] >= x)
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

const HOME: Pos = [0, 64, 0];

/// A small flood, started on tick 0, that ends on tick `until`.
fn planned(mut w: Land, until: u64) -> (Land, Vec<Camp>) {
    w.bound = Some(15);
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, until));
    (w, camps)
}

/// The same with all its water in place.
fn flooded(w: Land, until: u64) -> (Land, Vec<Camp>) {
    let (mut w, mut camps) = planned(w, until);
    w.run(&mut camps, 1..=5);
    assert_eq!(w.all(FLOOD).len(), w.cells().len());
    assert!(w.cells().iter().all(|c| c.due.is_none()));
    (w, camps)
}

#[test]
fn water_rises_one_block_within_bounds() {
    let wet = plan_flood(&Land::river(), [0, 63, 0], &[], HOME);
    assert!(!wet.is_empty() && wet.len() <= MAX_FLOOD_CELLS);
    assert!(wet.iter().all(|c| c.pos[1] == 64
        && c.pos[0].abs() <= FLOOD_RADIUS
        && c.pos[2].abs() <= FLOOD_RADIUS));
}

#[test]
fn player_blocks_are_neither_filled_nor_within_spill_reach() {
    for id in [TORCH, LAVA, EVENT_LAVA] {
        let mut w = Land::river();
        w.set([5, 64, 0], id);
        let wet = plan_flood(&w, [0, 63, 0], &[], HOME);
        assert!(!wet.is_empty());
        let reach = |c: &FloodCell| (c.pos[0] - 5).abs() + c.pos[2].abs();
        assert!(wet.iter().all(|c| reach(c) > 7), "{id}");
    }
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
    let mut w = Land::river();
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
    let mut w = Land::river();
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 100));
    let planned = w.cells().len();
    assert!(planned > 4 * CELLS_PER_TICK);
    for now in 1..200 {
        w.writes = 0;
        w.run(&mut camps, [now]);
        assert!(w.writes <= CELLS_PER_TICK, "tick {now}: {}", w.writes);
        if now == 50 {
            assert_eq!((w.all(FLOOD).len(), w.writes), (planned, 0));
        }
    }
    assert!(w.blocks.is_empty() && w.records.is_empty());
    assert!(camps[0].trade.events.floods.is_empty());
}

#[test]
fn a_dip_fills_below_the_water_that_stands_on_it() {
    let mut w = Land::river();
    let dip = [3, 63, 3];
    w.set(dip, AIR);
    let before = w.blocks.clone();
    let (mut w, mut camps) = flooded(w, 50);
    assert_eq!((w.at(dip), w.at([3, 64, 3])), (FLOOD, FLOOD));
    w.run(&mut camps, 6..=60);
    assert_eq!(w.blocks, before);
}

#[test]
fn plants_and_the_grass_below_are_put_back_even_if_refused_at_first() {
    let mut w = Land::river();
    for x in 1..=3 {
        w.set([x, 63, 3], GRASS);
        w.set([x, 64, 3], PLANT);
    }
    let before = w.blocks.clone();
    let (mut w, mut camps) = flooded(w, 50);
    assert_eq!((w.at([3, 64, 3]), w.at([3, 63, 3])), (FLOOD, DIRT));
    // The game takes neither the ground of one cell nor the plant of another.
    w.refused.extend([[1, 63, 3], [2, 64, 3]]);
    w.run(&mut camps, 6..=60);
    assert_eq!((w.at([1, 63, 3]), w.at([2, 64, 3])), (DIRT, FLOOD));
    w.refused.clear();
    w.run(&mut camps, 61..=60 + RETRY_TICKS);
    assert_eq!(w.blocks, before);
    assert!(w.records.is_empty());
}

#[test]
fn grass_is_not_put_back_over_a_players_change() {
    let mut w = Land::river();
    for x in 1..=4 {
        w.set([x, 63, 3], GRASS);
    }
    let (mut w, mut camps) = flooded(w, 50);
    // Replaced; built over; the water taken away.
    w.set([1, 63, 3], STONE);
    w.set([2, 64, 3], STONE);
    w.set([3, 64, 3], AIR);
    w.run(&mut camps, 6..=60);
    let ground = [1, 2, 3, 4].map(|x| w.at([x, 63, 3]));
    assert_eq!(ground, [STONE, DIRT, DIRT, GRASS]);
    assert!(w.records.is_empty());
}

#[test]
fn other_water_beside_the_flood_is_never_touched() {
    let mut w = Land::river();
    w.set([4, 64, 0], WATER);
    w.set([-4, 64, 0], STREAM);
    let (mut w, mut camps) = flooded(w, 50);
    for p in [[5, 64, 0], [3, 64, 0], [-3, 64, 0]] {
        assert_eq!(w.at(p), AIR, "{p:?}");
    }
    // A dry cell on the rim that gets a player's source while the water is up.
    let rim = [9, 64, 5];
    assert_eq!((w.at([8, 64, 5]), w.at(rim)), (FLOOD, AIR));
    w.set(rim, WATER);
    w.run(&mut camps, 6..=60);
    let left: Vec<Pos> = w.blocks.keys().copied().collect();
    assert_eq!(left, [[-4, 64, 0], [4, 64, 0], rim]);
}

#[test]
fn edits_before_the_fill_win() {
    let mut w = Land::river();
    w.set([3, 64, 3], PLANT);
    let (mut w, mut camps) = planned(w, 50);
    w.set([3, 64, 3], AIR);
    w.set([5, 64, 5], TORCH);
    w.set([6, 64, -6], WATER);
    w.run(&mut camps, 1..=5);
    assert!(w.all(FLOOD).len() > 100);
    w.run(&mut camps, 6..=60);
    let left = [([5, 64, 5], TORCH), ([6, 64, -6], WATER)];
    assert_eq!(w.blocks, BTreeMap::from(left));
}

#[test]
fn whatever_replaces_the_fluid_stays() {
    let mut w = Land::river();
    w.set([2, 64, 2], PLANT);
    let (mut w, mut camps) = flooded(w, 50);
    w.set([2, 64, 2], AIR);
    let own = [
        ([3, 64, 3], WATER),
        ([4, 64, 4], STONE),
        ([5, 64, 5], ICE),
        ([6, 64, 6], TORCH),
    ];
    for (p, id) in own {
        w.set(p, id);
    }
    w.run(&mut camps, 6..=60);
    assert_eq!(w.blocks, BTreeMap::from(own));
    assert!(w.records.is_empty());
}

#[test]
fn unloaded_cells_fill_only_while_the_flood_lasts() {
    let (mut w, mut camps) = planned(Land::river(), 50);
    let (late, never) = ([0, 0], [-1, -1]);
    w.unloaded.extend([late, never]);
    w.run(&mut camps, 1..=20);
    let wet = |w: &Land, c: [i32; 2]| w.all(FLOOD).iter().any(|p| chunk_of(*p) == c);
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
    let (mut w, mut camps) = flooded(Land::river(), 50);
    w.unloaded.insert([0, 0]);
    w.run(&mut camps, 6..=300);
    assert!(camps[0].trade.events.floods.is_empty());
    assert!(!w.all(FLOOD).is_empty());
    w.unloaded.clear();
    w.run(&mut [], 1_000_000..=1_000_005);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn fluid_of_no_event_is_removed_but_never_on_a_guess() {
    let (mut w, mut camps) = flooded(Land::river(), 50);
    let wet = w.all(FLOOD);
    let strays = [([14, 64, 14], FLOOD), ([-14, 64, 14], EVENT_LAVA)];
    for (p, id) in strays {
        w.set(p, id);
    }
    w.unreadable.extend([[0, 0], [-1, 0]]);
    w.run(&mut camps, 6..=20);
    assert!(strays.iter().all(|(p, id)| w.at(*p) == *id));
    w.unreadable.clear();
    w.run(&mut camps, 21..=40);
    assert_eq!(w.blocks.keys().copied().collect::<Vec<_>>(), wet);
    // Without any record at all.
    w.records.clear();
    w.run(&mut [], 41..=50);
    assert!(w.blocks.is_empty());
}

#[test]
fn cells_that_refuse_do_not_hold_up_other_chunks_or_strays() {
    let mut w = Land::river();
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 100));
    w.run(&mut camps, 1..=20);
    let west = |p: &Pos| chunk_of(*p)[0] < 0;
    let (stuck, free): (Vec<Pos>, Vec<Pos>) = w.all(FLOOD).into_iter().partition(west);
    assert!(stuck.len() > CELLS_PER_TICK && free.len() > CELLS_PER_TICK);
    w.refused.extend(stuck.iter().copied());
    w.set([40, 64, 0], FLOOD);
    w.run(&mut camps, 100..=160);
    assert_eq!(w.all(FLOOD), stuck);
    w.refused.clear();
    w.run(&mut camps, 161..=160 + 3 * RETRY_TICKS);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn an_unreadable_record_is_not_written_over() {
    let (mut w, _) = flooded(Land::river(), 50);
    let first = w.records.clone();
    w.unreadable.insert([0, 0]);
    w.bound = None;
    let mut other = test_camp(2);
    other.center = [0, 64, 20];
    assert!(other.start_river_flood(&mut w, 0, 100));
    assert_eq!(w.records[&[0, 0]], first[&[0, 0]]);
    assert!(w.records.len() > first.len());
}

#[test]
fn another_colonys_land_is_out_of_reach() {
    let mut w = Land::river();
    w.foreign = Some(17);
    let mut camps = vec![test_camp(2)];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    let east = |w: &Land| w.cells().iter().map(|c| c.pos[0]).max();
    assert_eq!(east(&w), Some(9));
    // A colony founded nearer, between the plan and the water.
    w.foreign = Some(12);
    w.run(&mut camps, 1..=20);
    assert_eq!(east(&w), Some(4));
    assert!(!w.blocks.is_empty() && w.blocks.keys().all(|p| p[0] <= 4));
}

#[test]
fn two_camps_never_share_a_cell() {
    let mut w = Land::river();
    let mut camps = vec![test_camp(2), test_camp(2)];
    camps[1].center = [0, 64, 20];
    assert!(camps[0].start_river_flood(&mut w, 0, 50));
    let first: BTreeSet<Pos> = w.cells().iter().map(|c| c.pos).collect();
    assert!(camps[1].start_river_flood(&mut w, 0, 100));
    w.run(&mut camps, 1..=40);
    let all = w.cells();
    let unique: BTreeSet<Pos> = all.iter().map(|c| c.pos).collect();
    assert!(unique.len() > first.len());
    assert_eq!(unique.len(), all.len());
    w.run(&mut camps, 41..=80);
    assert!(first.iter().all(|&p| w.at(p) == AIR));
    assert_eq!(w.all(FLOOD).len(), unique.len() - first.len());
    w.run(&mut camps, 81..=120);
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn a_flood_ends_without_the_trade_pass_the_events_or_a_camp() {
    use crate::core::prison;
    use crate::core::traders::SCAN;
    let (mut w, mut camps) = flooded(Land::river(), 50);
    let mut gone = w.clone();
    let captive = prison::capture(7, 1, prison::Kind::Raider, true, false, Some([0, 0, 0])).unwrap();
    for c in &mut camps[0].colonists {
        c.prisoner = Some(captive.prisoner.clone());
    }
    camps[0].rt.rules.events_enabled = false;
    for now in 6..=60 + SCAN {
        camps[0].trade_tick(&mut w, now);
        w.run(&mut camps, [now]);
    }
    assert!(w.blocks.is_empty() && camps[0].trade.events.floods.is_empty());
    gone.run(&mut [], 6..=60);
    assert!(gone.blocks.is_empty() && gone.records.is_empty());
}

/// Every chunk may be on disk as of another tick than its neighbour and than the camps.
#[test]
fn a_crash_at_any_point_leaves_no_water_and_loses_nothing() {
    const UNTIL: u64 = 8;
    let mut w = Land::river();
    for x in -5..6 {
        w.set([x, 63, 4], if x == 0 { WATER } else { GRASS });
        w.set([x, 64, 4], PLANT);
    }
    w.set([8, 64, -8], TORCH);
    let pristine = w.blocks.clone();
    let (mut w, mut camps) = planned(w, UNTIL);
    let mut ticks = vec![w.clone()];
    for now in 1..=UNTIL + 6 {
        w.run(&mut camps, [now]);
        ticks.push(w.clone());
    }
    assert_eq!(w.blocks, pristine);
    assert!(ticks.iter().any(|t| t.all(FLOOD).len() > CELLS_PER_TICK));
    for a in &ticks {
        for b in &ticks {
            for start in [1, UNTIL + 1] {
                let mut back = Land::mixed(a, b, |c| (c[0] + c[1]).rem_euclid(2) == 0);
                back.run(&mut [], start..=start + UNTIL + 6);
                assert_eq!(back.blocks, pristine);
                assert!(back.records.is_empty());
            }
        }
    }
}

#[test]
fn a_flood_from_an_older_save_ends_at_once() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("floods");
    let without: EventState = serde_json::from_value(saved).unwrap();
    assert!(without.floods.is_empty());

    let (gone, kept, dry) = ([1, 64, 0], [-1, 64, 0], [2, 64, 0]);
    let mut w = Land::river();
    for p in [[0, 64, 0], gone, kept] {
        w.set(p, WATER);
    }
    w.set([0, 64, 1], ICE);
    w.set([1, 64, 1], STONE);
    let mut camps = vec![test_camp(2)];
    camps[0].trade.events.floods = serde_json::from_value(serde_json::json!([{
        "until": 90_000,
        "cells": [
            {"pos": [0, 64, 0]}, {"pos": gone, "plant": PLANT}, {"pos": kept},
            {"pos": [0, 64, 1]}, {"pos": [1, 64, 1]}, {"pos": dry}
        ],
        "pending": [dry], "fill_at": 40, "restored": [], "restored_at": 0
    }]))
    .unwrap();
    w.unloaded.insert(chunk_of(kept));
    w.run(&mut camps, 100..=110);
    assert_eq!(camps[0].trade.events.floods[0].cells.len(), 1);
    let mut left = BTreeMap::from([(gone, PLANT), ([0, 64, 1], ICE), ([1, 64, 1], STONE)]);
    left.insert(kept, WATER);
    assert_eq!(w.blocks, left);
    w.unloaded.clear();
    w.run(&mut camps, 111..=112);
    left.remove(&kept);
    assert_eq!(w.blocks, left);
    assert!(camps[0].trade.events.floods.is_empty());
}

#[test]
fn the_event_fluids_have_no_bucket_and_make_no_sources() {
    use crate::core::lava_flow::REACH;
    let water = include_str!("../../../data/foundry_settlements/sunrise/fluid/flood_water.json");
    let lava = include_str!("../../../data/foundry_settlements/sunrise/fluid/event_lava.json");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, text) in [("flood_water", water), ("event_lava", lava)] {
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(file.get("bucket_item").is_none());
        for rule in ["bucket", "source_conversion"] {
            assert_eq!(file["world"][rule], false, "{name} {rule}");
        }
        for item in [name.to_owned(), format!("{name}_bucket")] {
            let path = format!("data/foundry_settlements/sunrise/item/{item}.json");
            assert!(!root.join(path).exists());
        }
        for tag in ["fluid/water", "fluid/lava"] {
            let path = root.join(format!("data/minecraft/tags/{tag}.json"));
            let tagged = std::fs::read_to_string(path).unwrap_or_default();
            assert!(!tagged.contains(name), "{name} in {tag}");
        }
    }
    let runs = |text: &str| {
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        7 / file["world"]["drop_off"].as_i64().unwrap()
    };
    assert_eq!((runs(water), runs(lava)), (0, i64::from(REACH)));
}
