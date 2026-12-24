//! EV10: the river flood.

use super::camp::Camp;
use super::event_structures::{self as es, Boxed};
use super::{Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

pub const RIVER_SEARCH: i32 = 48;
pub const FLOOD_RADIUS: i32 = 24;
pub const MAX_FLOOD_CELLS: usize = 1024;
/// Ticks between asking for a save and relying on it (the level is saved on the next tick).
pub const SAVE_LEAD: u64 = 40;
/// How far flowing water runs from a source.
const SPILL: i32 = 7;
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FloodProbe {
    Air,
    /// Natural ground cover that can be put back afterwards.
    Plant(String),
    Water,
    /// A full block that water cannot wash away.
    Solid,
    /// Anything water could destroy or change, and anything unloaded.
    Keep,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodCell {
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodEffect {
    pub until: u64,
    /// Cells filled with water, then the dry cells beside them that it may run into.
    pub cells: Vec<FloodCell>,
    /// Cells still to get their water, once this record has been saved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<Pos>,
    #[serde(default)]
    pub fill_at: u64,
    /// Restored cells, kept until the drained world has been saved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restored: Vec<FloodCell>,
    #[serde(default)]
    pub restored_at: u64,
}

/// The cells to fill (one above the river surface and any dip beside it) and the rim around them.
/// Water stays further than it can run from anything unsafe and from the colony's `protected` areas.
pub fn plan_flood(
    w: &dyn World,
    river: Pos,
    protected: &[Boxed],
) -> (Vec<FloodCell>, Vec<FloodCell>) {
    let [rx, level, rz] = river;
    let reach = FLOOD_RADIUS + SPILL;
    let mut keep = BTreeSet::new();
    for x in rx - reach..=rx + reach {
        for z in rz - reach..=rz + reach {
            let lower = w.event_flood_probe([x, level, z]);
            let drop = matches!(lower, FloodProbe::Air | FloodProbe::Plant(_))
                && !matches!(
                    w.event_flood_probe([x, level - 1, z]),
                    FloodProbe::Solid | FloodProbe::Water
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
            && !protected.iter().any(|(lo, hi)| {
                // Water never climbs, so an area wholly above the flood is out of reach.
                let dx = (lo[0] - x).max(x - hi[0]).max(0);
                let dz = (lo[2] - z).max(z - hi[2]).max(0);
                lo[1] <= level + 1 && dx + dz <= SPILL
            })
    };
    let cell = |p: Pos| match w.event_flood_probe(p) {
        FloodProbe::Air => Some(FloodCell {
            pos: p,
            plant: None,
        }),
        FloodProbe::Plant(id) => Some(FloodCell {
            pos: p,
            plant: Some(id),
        }),
        _ => None,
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
    let filled: BTreeSet<Pos> = wet.iter().map(|c| c.pos).collect();
    let mut edge = BTreeSet::new();
    for p in &filled {
        for [dx, dz] in SIDES {
            let n = [p[0] + dx, p[1], p[2] + dz];
            if !filled.contains(&n) {
                edge.insert(n);
            }
        }
    }
    let rim = edge.into_iter().filter_map(cell).collect();
    (wet, rim)
}

impl Camp {
    pub(crate) fn start_river_flood(&mut self, w: &mut dyn World, now: u64, span: u64) -> bool {
        if !self.trade.events.floods.is_empty() {
            return false;
        }
        let Some(river) = w.event_flood_river(self.center, RIVER_SEARCH) else {
            return false;
        };
        let (mut cells, rim) = plan_flood(w, river, &es::protected_boxes(self));
        if cells.is_empty() {
            return false;
        }
        let pending = cells.iter().map(|c| c.pos).collect();
        cells.extend(rim);
        self.trade.events.floods.push(FloodEffect {
            until: now.saturating_add(span),
            cells,
            pending,
            fill_at: now.saturating_add(SAVE_LEAD),
            restored: Vec::new(),
            restored_at: 0,
        });
        // No water goes into the world before the record of it is on disk.
        w.persist_soon();
        true
    }

    /// Fills saved floods and drains expired ones; cells that are not loaded stay until restored.
    pub(crate) fn river_flood_step(&mut self, w: &mut dyn World, now: u64) {
        let mut drained = false;
        for flood in &mut self.trade.events.floods {
            if flood.until > now {
                if now >= flood.fill_at {
                    fill(flood, w);
                }
                continue;
            }
            flood.pending.clear();
            for cell in std::mem::take(&mut flood.cells) {
                if w.event_flood_drain(cell.pos, cell.plant.as_deref()) {
                    flood.restored.push(cell);
                    flood.restored_at = now;
                    drained = true;
                } else {
                    flood.cells.push(cell);
                }
            }
            if now >= flood.restored_at.saturating_add(SAVE_LEAD) {
                // Once more: a world saved before the first pass still holds this water.
                flood
                    .restored
                    .retain(|c| !w.event_flood_drain(c.pos, c.plant.as_deref()));
            }
        }
        self.trade
            .events
            .floods
            .retain(|f| !f.cells.is_empty() || !f.restored.is_empty());
        if drained {
            w.persist_soon();
        }
    }
}

fn fill(flood: &mut FloodEffect, w: &mut dyn World) {
    if flood.pending.is_empty() {
        return;
    }
    let pending: BTreeSet<Pos> = std::mem::take(&mut flood.pending).into_iter().collect();
    for cell in flood.cells.iter_mut().filter(|c| pending.contains(&c.pos)) {
        // A cell that is water already was filled before a restart, and keeps its plant.
        let plant = match w.event_flood_probe(cell.pos) {
            FloodProbe::Air => None,
            FloodProbe::Plant(id) => Some(id),
            _ => continue,
        };
        cell.plant = plant;
        w.event_flood_fill(cell.pos);
    }
}
