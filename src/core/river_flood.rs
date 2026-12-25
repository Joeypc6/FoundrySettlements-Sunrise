//! EV10: the river flood. Every chunk keeps its own list of event water and lava, saved together with its blocks.

use super::camp::Camp;
use super::claims::Claim;
use super::event_structures::{self as es, Boxed};
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const RIVER_SEARCH: i32 = 48;
pub const FLOOD_RADIUS: i32 = 24;
pub const MAX_FLOOD_CELLS: usize = 1024;
/// Flood cells filled or drained per tick, all floods together.
pub const CELLS_PER_TICK: usize = 128;
/// Ticks between asking for a save and relying on it (the level is saved on the next tick).
pub const SAVE_LEAD: u64 = 40;
/// How far flowing water runs from a source.
const SPILL: i32 = 7;
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const DIRT: &str = "minecraft:dirt";
/// Ground that turns to dirt under water.
const LIVING_GROUND: [&str; 2] = ["minecraft:grass_block", "minecraft:mycelium"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FloodProbe {
    Air,
    /// Natural ground cover that can be put back afterwards.
    Plant(String),
    /// A water source block.
    Water,
    /// Flowing water.
    Stream,
    /// A full block that water cannot wash away.
    Solid,
    /// Anything water could destroy or change, and anything unloaded.
    Keep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FloodStage {
    /// Not filled yet.
    #[default]
    Planned,
    /// Holds water the flood put there.
    Wet,
    /// A player took the water or the cell; only the ground below is still the flood's to restore.
    Soil,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodCell {
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant: Option<String>,
    /// The living ground below, as it was before the water.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    #[serde(default)]
    pub stage: FloodStage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fluid {
    #[default]
    Water,
    /// A lava flow's sources (`lava_flow`): they run, and turn to stone at the end.
    Lava,
}

impl Fluid {
    fn is_water(&self) -> bool {
        *self == Fluid::Water
    }

    fn held(self, w: &dyn World, p: Pos) -> bool {
        match self {
            Fluid::Water => w.event_flood_held(p),
            Fluid::Lava => w.event_lava_held(p),
        }
    }
}

/// The cells one flood or lava flow has in one chunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodPart {
    pub until: u64,
    /// The claim centre of the colony it started from.
    pub home: Pos,
    #[serde(default, skip_serializing_if = "Fluid::is_water")]
    pub fluid: Fluid,
    pub cells: Vec<FloodCell>,
}

/// All event water and lava of one chunk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodRecord {
    pub parts: Vec<FloodPart>,
}

/// A change the game made to a recorded cell or to the block below one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FloodNote {
    /// `held`: the new state still holds the cell's water or lava source.
    Changed {
        pos: Pos,
        held: bool,
        block: String,
    },
    /// Someone poured or placed their own fluid here.
    Poured(Pos),
}

/// A camp's running flood. The water itself is recorded in the chunks ([`FloodRecord`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodEffect {
    pub until: u64,
    /// Only floods from saves before the chunk records: filled cells, then the dry rim beside them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<FloodCell>,
    /// The rim is cut off `cells`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rim_cut: bool,
    /// Chunks whose cells were copied into the chunk record, and when the copy here may go.
    #[serde(skip)]
    pub moved: BTreeMap<[i32; 2], u64>,
}

pub fn chunk_of(p: Pos) -> [i32; 2] {
    [p[0] >> 4, p[2] >> 4]
}

pub fn below(p: Pos) -> Pos {
    [p[0], p[1] - 1, p[2]]
}

/// Whether water at (`x`, `z`) could run into an area that reaches down to `top` or lower.
fn near_protected(x: i32, z: i32, top: i32, protected: &[Boxed]) -> bool {
    protected.iter().any(|(lo, hi)| {
        // Water never climbs, so an area wholly above the flood is out of reach.
        let dx = (lo[0] - x).max(x - hi[0]).max(0);
        let dz = (lo[2] - z).max(z - hi[2]).max(0);
        lo[1] <= top && dx + dz <= SPILL
    })
}

/// Whether water at `p` could run onto the land of a colony other than `home`.
fn near_foreign(w: &dyn World, p: Pos, home: Pos) -> bool {
    [-SPILL, 0, SPILL].iter().any(|dx| {
        [-SPILL, 0, SPILL]
            .iter()
            .any(|dz| w.foreign_claim([p[0] + dx, p[1], p[2] + dz], home))
    })
}

/// Cells of the area that already belong to a flood.
fn taken(w: &dyn World, river: Pos) -> BTreeSet<Pos> {
    let [lx, lz] = chunk_of([river[0] - FLOOD_RADIUS, 0, river[2] - FLOOD_RADIUS]);
    let [hx, hz] = chunk_of([river[0] + FLOOD_RADIUS, 0, river[2] + FLOOD_RADIUS]);
    let mut out = BTreeSet::new();
    for cx in lx..=hx {
        for cz in lz..=hz {
            if let Some(record) = w.event_flood_record([cx, cz]) {
                out.extend(record.parts.iter().flat_map(|p| &p.cells).map(|c| c.pos));
            }
        }
    }
    out
}

/// The free cells one above the river and in dips beside it, out of water's reach of anything unsafe.
pub fn plan_flood(w: &dyn World, river: Pos, protected: &[Boxed], home: Pos) -> Vec<FloodCell> {
    let [rx, level, rz] = river;
    let taken = taken(w, river);
    if taken.contains(&river) {
        return Vec::new();
    }
    let reach = FLOOD_RADIUS + SPILL;
    let mut keep = BTreeSet::new();
    for x in rx - reach..=rx + reach {
        for z in rz - reach..=rz + reach {
            let lower = w.event_flood_probe([x, level, z]);
            let drop = matches!(lower, FloodProbe::Air | FloodProbe::Plant(_))
                && !matches!(
                    w.event_flood_probe([x, level - 1, z]),
                    FloodProbe::Solid | FloodProbe::Water | FloodProbe::Stream
                );
            if drop
                || lower == FloodProbe::Keep
                || w.event_flood_probe([x, level + 1, z]) == FloodProbe::Keep
            {
                keep.insert((x, z));
            }
        }
    }
    let safe = |x: i32, z: i32| {
        (x - rx).abs() <= FLOOD_RADIUS
            && (z - rz).abs() <= FLOOD_RADIUS
            && !keep
                .iter()
                .any(|&(kx, kz): &(i32, i32)| (kx - x).abs() + (kz - z).abs() <= SPILL)
            && !near_protected(x, z, level + 1, protected)
            && !near_foreign(w, [x, level + 1, z], home)
    };
    let cell = |p: Pos| {
        let plant = match w.event_flood_probe(p) {
            FloodProbe::Air => None,
            FloodProbe::Plant(id) => Some(id),
            _ => return None,
        };
        let joins_water = SIDES.iter().any(|[dx, dz]| {
            matches!(
                w.event_flood_probe([p[0] + dx, p[1], p[2] + dz]),
                FloodProbe::Water | FloodProbe::Stream
            )
        });
        (!joins_water && !taken.contains(&p)).then_some(FloodCell {
            pos: p,
            plant,
            ground: None,
            stage: FloodStage::Planned,
        })
    };
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    for x in rx - FLOOD_RADIUS..=rx + FLOOD_RADIUS {
        for z in rz - FLOOD_RADIUS..=rz + FLOOD_RADIUS {
            let p = [x, level + 1, z];
            if w.event_flood_probe([x, level, z]) == FloodProbe::Water
                && safe(x, z)
                && cell(p).is_some()
                && seen.insert(p)
            {
                queue.push_back(p);
            }
        }
    }
    let mut wet = Vec::new();
    while let Some(p) = queue.pop_front() {
        if wet.len() >= MAX_FLOOD_CELLS {
            break;
        }
        let Some(found) = cell(p) else { continue };
        wet.push(found);
        let mut next: Vec<Pos> = SIDES
            .iter()
            .map(|[dx, dz]| [p[0] + dx, p[1], p[2] + dz])
            .collect();
        if p[1] > level {
            next.push([p[0], level, p[2]]);
        }
        for n in next {
            if safe(n[0], n[2]) && cell(n).is_some() && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    wet
}

impl FloodPart {
    fn unfilled(&self) -> bool {
        self.cells.iter().any(|c| c.stage == FloodStage::Planned)
    }

    /// Whether both belong to the same flood or lava flow.
    pub(crate) fn same_event(&self, other: &FloodPart) -> bool {
        (self.until, self.home, self.fluid) == (other.until, other.home, other.fluid)
    }
}

impl FloodCell {
    /// Takes in a change to the cell or the block below it; false when nothing is left to restore.
    fn note(&mut self, note: &FloodNote) -> bool {
        match note {
            FloodNote::Poured(p) => self.stage != FloodStage::Wet || self.pos != *p,
            FloodNote::Changed { pos, held, .. } if *pos == self.pos => {
                if self.stage == FloodStage::Wet && !held {
                    self.give_up();
                }
                self.stage != FloodStage::Soil || self.ground.is_some()
            }
            FloodNote::Changed { pos, block, .. } if *pos == below(self.pos) => {
                self.ground_now(Some(block.as_str()))
            }
            FloodNote::Changed { .. } => true,
        }
    }

    /// The fluid is no longer the event's.
    fn give_up(&mut self) {
        self.stage = FloodStage::Soil;
        self.plant = None;
    }

    fn ground_now(&mut self, block: Option<&str>) -> bool {
        if block != Some(DIRT) && block != self.ground.as_deref() {
            self.ground = None;
        }
        self.stage != FloodStage::Soil || self.ground.is_some()
    }

    /// Compares a cell with the world, for changes made while nobody listened.
    fn recheck(&mut self, w: &dyn World, fluid: Fluid) -> bool {
        if self.stage == FloodStage::Wet && !fluid.held(w, self.pos) {
            self.give_up();
        }
        self.ground_now(w.block_id(below(self.pos)).as_deref())
    }

    /// Fits a planned cell to the world of now; false when water may no longer go there.
    fn prepare(&mut self, w: &dyn World, home: Pos, protected: &[Boxed]) -> bool {
        let [x, y, z] = self.pos;
        self.plant = match w.event_flood_probe(self.pos) {
            FloodProbe::Air => None,
            FloodProbe::Plant(id) => Some(id),
            _ => return false,
        };
        if !matches!(
            w.event_flood_probe(below(self.pos)),
            FloodProbe::Solid | FloodProbe::Water
        ) || near_protected(x, z, y + 1, protected)
            || near_foreign(w, self.pos, home)
        {
            return false;
        }
        self.ground = w
            .block_id(below(self.pos))
            .filter(|id| LIVING_GROUND.contains(&id.as_str()));
        self.stage = FloodStage::Wet;
        true
    }

    /// Ends the cell; false when it has to be tried again.
    fn restore(&self, w: &mut dyn World, fluid: Fluid) -> bool {
        if fluid == Fluid::Lava {
            return self.stage != FloodStage::Wet || w.event_lava_cool(self.pos);
        }
        if self.stage == FloodStage::Wet && !w.event_flood_drain(self.pos, self.plant.as_deref()) {
            return false;
        }
        let covered = matches!(
            w.event_flood_probe(self.pos),
            FloodProbe::Solid | FloodProbe::Water | FloodProbe::Stream
        );
        if let Some(ground) = self.ground.as_deref().filter(|_| !covered)
            && w.block_id(below(self.pos)).as_deref() == Some(DIRT)
        {
            w.event_set_block(below(self.pos), ground);
        }
        true
    }
}

/// Fills, watches and ends the event water and lava of all loaded chunks; whether `camps` changed.
pub fn flood_step(w: &mut dyn World, camps: &mut [Camp], now: u64) -> bool {
    let mut notes: BTreeMap<[i32; 2], Vec<FloodNote>> = BTreeMap::new();
    for note in w.event_flood_notes() {
        let (FloodNote::Changed { pos, .. } | FloodNote::Poured(pos)) = &note;
        notes.entry(chunk_of(*pos)).or_default().push(note);
    }
    let mut budget = CELLS_PER_TICK;
    let mut protected: Option<Vec<Boxed>> = None;
    for (chunk, fresh) in w.event_flood_chunks() {
        let Some(saved) = w.event_flood_record(chunk) else {
            continue;
        };
        let notes = notes.remove(&chunk).unwrap_or_default();
        let due = |p: &FloodPart| p.until <= now || p.unfilled();
        if !fresh && notes.is_empty() && !saved.parts.iter().any(due) {
            continue;
        }
        let mut record = (*saved).clone();
        let mut filled = BTreeSet::new();
        for part in &mut record.parts {
            let fluid = part.fluid;
            if fresh {
                part.cells.retain_mut(|c| c.recheck(w, fluid));
            }
            for note in &notes {
                part.cells.retain_mut(|c| c.note(note));
            }
            let over = part.until <= now;
            if over {
                part.cells.retain(|c| c.stage != FloodStage::Planned);
            } else if !part.unfilled() {
                continue;
            }
            let protected = protected
                .get_or_insert_with(|| camps.iter().flat_map(es::protected_boxes).collect());
            let home = part.home;
            part.cells.retain_mut(|c| {
                if budget == 0 || (!over && c.stage != FloodStage::Planned) {
                    return true;
                }
                budget -= 1;
                if over {
                    return !c.restore(w, fluid);
                }
                let fits = c.prepare(w, home, protected);
                if fits {
                    filled.insert(c.pos);
                }
                fits
            });
        }
        record.parts.retain(|p| !p.cells.is_empty());
        if record != *saved && !w.set_event_flood_record(chunk, record.clone()) {
            continue;
        }
        // The record is in place first: the water must never be without one.
        filled.retain(|&p| !w.event_flood_fill(p));
        if !filled.is_empty() {
            for part in &mut record.parts {
                part.cells.retain(|c| !filled.contains(&c.pos));
            }
            record.parts.retain(|p| !p.cells.is_empty());
            w.set_event_flood_record(chunk, record);
        }
    }
    let mut dirty = false;
    for camp in camps {
        dirty |= camp.old_floods_step(w, now);
        let before = camp.trade.events.floods.len();
        camp.trade
            .events
            .floods
            .retain(|f| f.until > now || !f.cells.is_empty());
        dirty |= camp.trade.events.floods.len() != before;
    }
    dirty
}

impl Camp {
    pub(crate) fn start_river_flood(&mut self, w: &mut dyn World, now: u64, span: u64) -> bool {
        if !self.trade.events.floods.is_empty() {
            return false;
        }
        let Some(river) = w.event_flood_river(self.center, RIVER_SEARCH) else {
            return false;
        };
        let home = Claim::of(self).heart();
        let until = now.saturating_add(span);
        let mut by_chunk: BTreeMap<[i32; 2], Vec<FloodCell>> = BTreeMap::new();
        for cell in plan_flood(w, river, &es::protected_boxes(self), home) {
            by_chunk.entry(chunk_of(cell.pos)).or_default().push(cell);
        }
        let mut started = false;
        for (chunk, mut cells) in by_chunk {
            // A dip fills before the water that stands on it.
            cells.sort_by_key(|c| [c.pos[1], c.pos[0], c.pos[2]]);
            let part = FloodPart {
                until,
                home,
                fluid: Fluid::Water,
                cells,
            };
            started |= add_part(w, chunk, part);
        }
        if started {
            self.trade.events.floods.push(FloodEffect {
                until,
                ..FloodEffect::default()
            });
        }
        started
    }

    /// Hands the water of floods from older saves over to the chunk records; whether anything changed.
    fn old_floods_step(&mut self, w: &mut dyn World, now: u64) -> bool {
        let home = Claim::of(self).heart();
        let mut changed = false;
        for flood in &mut self.trade.events.floods {
            if flood.cells.is_empty() {
                continue;
            }
            if !flood.rim_cut {
                cut_rim(&mut flood.cells);
                flood.rim_cut = true;
                changed = true;
            }
            let chunks: BTreeSet<[i32; 2]> = flood.cells.iter().map(|c| chunk_of(c.pos)).collect();
            for chunk in chunks {
                let part = FloodPart {
                    until: flood.until,
                    home,
                    fluid: Fluid::Water,
                    cells: flood
                        .cells
                        .iter()
                        .filter(|c| chunk_of(c.pos) == chunk)
                        .cloned()
                        .collect(),
                };
                if hand_over(w, &mut flood.moved, chunk, part, now) {
                    flood.cells.retain(|c| chunk_of(c.pos) != chunk);
                    changed = true;
                }
            }
        }
        changed
    }
}

/// Copies cells an older save kept in the camp to their chunk; whether the camp may forget them.
pub(crate) fn hand_over(
    w: &mut dyn World,
    moved: &mut BTreeMap<[i32; 2], u64>,
    chunk: [i32; 2],
    mut part: FloodPart,
    now: u64,
) -> bool {
    if let Some(&at) = moved.get(&chunk) {
        return now >= at;
    }
    let first = part.cells.first().map(|c| c.pos);
    if first.is_some_and(|p| w.block(p) == BlockView::Unloaded) {
        return false;
    }
    // Loaded with this event in its record: the hand-over was saved before.
    let saved = w.event_flood_record(chunk);
    if saved.is_some_and(|r| r.parts.iter().any(|p| p.same_event(&part))) {
        return true;
    }
    let fluid = part.fluid;
    part.cells.retain(|c| fluid.held(w, c.pos));
    if part.cells.is_empty() {
        return true;
    }
    for c in &mut part.cells {
        c.stage = FloodStage::Wet;
    }
    if add_part(w, chunk, part) {
        moved.insert(chunk, now.saturating_add(SAVE_LEAD));
        w.persist_soon();
    }
    false
}

/// Adds cells to a chunk's record; whether they are recorded.
pub(crate) fn add_part(w: &mut dyn World, chunk: [i32; 2], part: FloodPart) -> bool {
    let mut record = w
        .event_flood_record(chunk)
        .map(|r| (*r).clone())
        .unwrap_or_default();
    match record.parts.iter_mut().find(|p| p.same_event(&part)) {
        Some(same) => same.cells.extend(part.cells),
        None => record.parts.push(part),
    }
    w.set_event_flood_record(chunk, record)
}

/// Old floods listed the filled cells outward from the river, then the rim in ascending order.
fn cut_rim(cells: &mut Vec<FloodCell>) {
    let rim = (1..cells.len())
        .rev()
        .take_while(|&i| cells[i - 1].pos < cells[i].pos)
        .last()
        .map_or(cells.len(), |i| i - 1);
    // One unbroken run has no rim that could be told apart.
    if rim > 0 {
        cells.truncate(rim);
    }
}
