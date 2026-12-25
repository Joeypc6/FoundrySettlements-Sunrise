//! EV10: the river flood, and the chunk records that end every event's fluid.
//! Events place fluids of their own, so a block's id alone says that it is an event's.

use super::camp::Camp;
use super::claims::Claim;
use super::event_structures::{self as es, Boxed};
use super::lava_flow;
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const RIVER_SEARCH: i32 = 48;
pub const FLOOD_RADIUS: i32 = 24;
pub const MAX_FLOOD_CELLS: usize = 1024;
/// Event fluid cells handled per tick, all events together.
pub const CELLS_PER_TICK: usize = 128;
/// The part of them that only blocks without a record may use.
const FOR_STRAYS: usize = 32;
/// Ticks until writes the game refused are tried again.
pub const RETRY_TICKS: u64 = 100;
/// The distance kept from anything flowing water could reach.
const SPILL: i32 = 7;
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const DIRT: &str = "minecraft:dirt";
const BASALT: &str = "minecraft:basalt";
/// Ground that turns to dirt under a fluid.
const LIVING_GROUND: [&str; 2] = ["minecraft:grass_block", "minecraft:mycelium"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FloodProbe {
    Air,
    /// Natural ground cover that can be put back afterwards.
    Plant(String),
    /// A bare source of the game's water.
    Water,
    /// The game's flowing water.
    Stream,
    /// A bare source of the game's lava.
    Lava,
    /// A source of an event's own fluid.
    Source(Fluid),
    /// Event lava that ran from a source.
    Running,
    /// A full block that water cannot wash away.
    Solid,
    /// Anything a fluid could destroy or change, and anything unloaded.
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fluid {
    Water,
    Lava,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodCell {
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant: Option<String>,
    /// The living ground below, as it was before the water.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// When its fluid comes, at the earliest; None once it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<u64>,
}

/// The cells one event has in one chunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodPart {
    pub until: u64,
    /// The `colony_id` of the camp it started from.
    #[serde(default)]
    pub camp: u32,
    /// That camp's claim centre when it started.
    pub home: Pos,
    pub fluid: Fluid,
    pub cells: Vec<FloodCell>,
}

/// The event fluids of one chunk, saved with its blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodRecord {
    pub parts: Vec<FloodPart>,
}

/// A camp's running flood; its cells are in the chunk records.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodEffect {
    pub until: u64,
    /// Only in older saves, whose floods used the game's own water.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<FloodCell>,
}

pub fn chunk_of(p: Pos) -> [i32; 2] {
    [p[0] >> 4, p[2] >> 4]
}

fn below(p: Pos) -> Pos {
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

/// The free cells one above the river and in dips beside it, out of water's reach of anything unsafe.
pub fn plan_flood(w: &dyn World, river: Pos, protected: &[Boxed], home: Pos) -> Vec<FloodCell> {
    let [rx, level, rz] = river;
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
            let unsafe_cell = |probe: &FloodProbe| {
                matches!(
                    probe,
                    FloodProbe::Keep
                        | FloodProbe::Lava
                        | FloodProbe::Running
                        | FloodProbe::Source(Fluid::Lava)
                )
            };
            if drop || unsafe_cell(&lower) || unsafe_cell(&w.event_flood_probe([x, level + 1, z])) {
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
                FloodProbe::Water | FloodProbe::Stream | FloodProbe::Source(_)
            )
        });
        (!joins_water).then_some(FloodCell {
            pos: p,
            plant,
            ground: None,
            due: None,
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

impl FloodRecord {
    /// The next tick on which something has to be done here.
    pub fn next(&self) -> u64 {
        let due = |p: &FloodPart| p.cells.iter().filter_map(|c| c.due).min();
        self.parts
            .iter()
            .map(|p| due(p).unwrap_or(p.until).min(p.until))
            .min()
            .unwrap_or(0)
    }

    /// Whether `fluid` at `p` belongs to an event that has not ended it yet.
    fn holds(&self, p: Pos, fluid: Fluid) -> bool {
        self.parts
            .iter()
            .filter(|part| part.fluid == fluid)
            .flat_map(|part| &part.cells)
            .any(|c| c.pos == p && c.due.is_none())
    }
}

impl FloodCell {
    /// Fits a planned cell to the world of now; false when its fluid may no longer go there.
    fn prepare(
        &mut self,
        w: &dyn World,
        part: &FloodPart,
        camps: &mut [Camp],
        protected: &[Boxed],
        puts: &BTreeMap<Pos, Fluid>,
        now: u64,
    ) -> bool {
        self.plant = match w.event_flood_probe(self.pos) {
            FloodProbe::Air => None,
            FloodProbe::Plant(id) => Some(id),
            FloodProbe::Running if part.fluid == Fluid::Lava => None,
            _ => return false,
        };
        self.due = None;
        if puts.contains_key(&self.pos) {
            return false;
        }
        if part.fluid == Fluid::Lava {
            let at = lava_flow::pour_at(camps, w, part, self.pos, protected, now);
            self.due = at.filter(|&at| at > now);
            return at.is_some();
        }
        let floor = below(self.pos);
        self.ground = w
            .block_id(floor)
            .filter(|id| LIVING_GROUND.contains(&id.as_str()));
        let [x, y, z] = self.pos;
        (puts.contains_key(&floor)
            || matches!(
                w.event_flood_probe(floor),
                FloodProbe::Solid | FloodProbe::Water | FloodProbe::Source(Fluid::Water)
            ))
            && !near_protected(x, z, y + 1, protected)
            && !near_foreign(w, self.pos, part.home)
    }

    /// Takes the event's fluid out of a cell that still has it; false when it has to be tried again.
    fn end(&self, w: &mut dyn World, fluid: Fluid) -> bool {
        if w.event_flood_probe(self.pos) != FloodProbe::Source(fluid) {
            return true;
        }
        if fluid == Fluid::Lava {
            return w.event_fluid_clear(self.pos, Some(BASALT));
        }
        let floor = below(self.pos);
        if let Some(ground) = &self.ground
            && w.block_id(floor).as_deref() == Some(DIRT)
            && !w.event_set_block(floor, ground)
        {
            return false;
        }
        w.event_fluid_clear(self.pos, self.plant.as_deref())
    }
}

/// Ends as many cells as `budget` has, and moves those that refuse behind the others; whether any did.
fn end_cells<T>(cells: &mut Vec<T>, budget: &mut usize, mut end: impl FnMut(&T) -> bool) -> bool {
    let n = cells.len().min(*budget);
    *budget -= n;
    let mut again: Vec<T> = cells.drain(..n).collect();
    again.retain(|c| !end(c));
    let refused = !again.is_empty();
    cells.append(&mut again);
    refused
}

/// Places and ends the event fluids of all loaded chunks, camp or not; whether `camps` changed.
/// `camps` is None while they can't be read: then events only end.
pub fn fluid_step(w: &mut dyn World, mut camps: Option<&mut [Camp]>, now: u64) -> bool {
    let mut dirty = false;
    let mut budget = CELLS_PER_TICK - FOR_STRAYS;
    let mut protected: Option<Vec<Boxed>> = None;
    let mut chunks = w.event_fluid_chunks(now);
    if !chunks.is_empty() {
        // Every chunk gets its turn to be the first.
        let first = now % chunks.len() as u64;
        chunks.rotate_left(first as usize);
    }
    for chunk in chunks {
        if budget == 0 {
            break;
        }
        let Some(mut record) = w.event_fluid_record(chunk) else {
            continue;
        };
        let before = record.clone();
        let mut puts = BTreeMap::new();
        for part in &mut record.parts {
            let fluid = part.fluid;
            if part.until <= now {
                part.cells.retain(|c| c.due.is_none());
                if end_cells(&mut part.cells, &mut budget, |c| c.end(w, fluid)) {
                    part.until = now + RETRY_TICKS;
                }
                continue;
            }
            let Some(camps) = camps.as_deref_mut() else {
                continue;
            };
            let protected = protected
                .get_or_insert_with(|| camps.iter().flat_map(es::protected_boxes).collect());
            let mut cells = std::mem::take(&mut part.cells);
            cells.retain_mut(|c| {
                if budget == 0 || c.due.is_none_or(|due| due > now) {
                    return true;
                }
                budget -= 1;
                let fits = c.prepare(w, part, camps, protected, &puts, now);
                if fits && c.due.is_none() {
                    puts.insert(c.pos, fluid);
                }
                fits
            });
            part.cells = cells;
        }
        // The camp keeps when its lava was poured last.
        dirty |= puts.values().any(|&fluid| fluid == Fluid::Lava);
        record.parts.retain(|p| !p.cells.is_empty());
        if record == before && !record.parts.is_empty() {
            continue;
        }
        if w.set_event_fluid_record(chunk, &record) {
            for (p, fluid) in puts {
                w.event_fluid_put(p, fluid);
            }
        }
    }
    for camp in camps.into_iter().flatten() {
        dirty |= camp.forget_fluids(w, now, &mut budget);
    }
    clear_strays(w, budget + FOR_STRAYS);
    dirty
}

/// Removes event fluid that no event has in its chunk's record.
fn clear_strays(w: &mut dyn World, budget: usize) {
    let mut records = BTreeMap::new();
    for p in w.event_fluid_strays(budget) {
        let FloodProbe::Source(fluid) = w.event_flood_probe(p) else {
            continue;
        };
        let record = records
            .entry(chunk_of(p))
            .or_insert_with(|| w.event_fluid_record(chunk_of(p)));
        // No answer is not the same as an empty record: the cell reports itself again.
        if record.as_ref().is_some_and(|r| !r.holds(p, fluid)) {
            w.event_fluid_clear(p, None);
        }
    }
}

/// Adds an event's planned cells to the records of their chunks; whether any chunk took them.
pub(crate) fn plan_event(w: &mut dyn World, event: FloodPart) -> bool {
    let mut by_chunk: BTreeMap<[i32; 2], Vec<FloodCell>> = BTreeMap::new();
    for cell in event.cells {
        by_chunk.entry(chunk_of(cell.pos)).or_default().push(cell);
    }
    let mut planned = false;
    for (chunk, cells) in by_chunk {
        // A record that can't be read may hold another event's cells.
        let Some(mut record) = w.event_fluid_record(chunk) else {
            continue;
        };
        record.parts.push(FloodPart { cells, ..event });
        planned |= w.set_event_fluid_record(chunk, &record);
    }
    planned
}

/// Whether a cell of an older save is done with: its bare source is gone.
fn end_old(w: &mut dyn World, p: Pos, source: FloodProbe, leave: Option<&str>) -> bool {
    w.block(p) != BlockView::Unloaded
        && (w.event_flood_probe(p) != source || w.event_fluid_clear(p, leave))
}

impl Camp {
    pub(crate) fn start_river_flood(&mut self, w: &mut dyn World, now: u64, span: u64) -> bool {
        if !self.trade.events.floods.is_empty() {
            return false;
        }
        let Some(river) = w.event_flood_river(self.center, RIVER_SEARCH) else {
            return false;
        };
        let (camp, home) = (self.colony_id, Claim::of(self).heart());
        let until = now.saturating_add(span);
        let mut cells = plan_flood(w, river, &es::protected_boxes(self), home);
        // A dip fills before the water that stands on it.
        cells.sort_by_key(|c| c.pos[1]);
        for c in &mut cells {
            c.due = Some(now);
        }
        let fluid = Fluid::Water;
        let started = plan_event(
            w,
            FloodPart {
                until,
                camp,
                home,
                fluid,
                cells,
            },
        );
        if started {
            let cells = Vec::new();
            self.trade.events.floods.push(FloodEffect { until, cells });
        }
        started
    }

    /// Drops ended events, and ends those of older saves at once; whether anything changed.
    fn forget_fluids(&mut self, w: &mut dyn World, now: u64, budget: &mut usize) -> bool {
        let events = &mut self.trade.events;
        let count = |floods: &[FloodEffect], lava: &[lava_flow::LavaFlow]| {
            let cells = floods.iter().map(|f| f.cells.len()).sum::<usize>();
            floods.len() + cells + lava.len() + lava.iter().map(|f| f.cells.len()).sum::<usize>()
        };
        let before = count(&events.floods, &events.lava);
        events.floods.retain_mut(|f| {
            if f.cells.is_empty() {
                return f.until > now;
            }
            end_cells(&mut f.cells, budget, |c| {
                end_old(w, c.pos, FloodProbe::Water, c.plant.as_deref())
            });
            !f.cells.is_empty()
        });
        events.lava.retain_mut(|f| {
            if f.cells.is_empty() {
                return f.until > now;
            }
            f.cells.truncate(f.placed);
            end_cells(&mut f.cells, budget, |&p| {
                end_old(w, p, FloodProbe::Lava, Some(BASALT))
            });
            f.placed = f.cells.len();
            !f.cells.is_empty()
        });
        count(&events.floods, &events.lava) != before
    }
}
