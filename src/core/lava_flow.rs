//! EV30: the lava flow.

use super::camp::Camp;
use super::event_structures as es;
use super::river_flood::FloodProbe;
use super::{Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

/// Ticks between the warning letter and the first lava.
pub const WARNING_TICKS: u64 = 2_000;
/// Ticks between two lava sources.
pub const STEP_TICKS: u64 = 250;
/// Ticks the flow stays molten after its last source.
pub const MOLTEN_TICKS: u64 = 6_000;
/// Hard limit on lava sources per flow.
pub const MAX_SOURCES: usize = 24;
pub const MIN_SOURCES: usize = 4;
pub const MIN_DISTANCE: u32 = 20;
pub const MAX_DISTANCE: u32 = 48;
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const LAVA: &str = "minecraft:lava";

/// Whether a biome is volcanic or nether-like.
pub fn volcanic_biome(id: &str) -> bool {
    let path = id.split_once(':').map_or(id, |(_, path)| path);
    [
        "volcan",
        "basalt",
        "magma",
        "caldera",
        "lava",
        "nether",
        "crimson",
        "warped",
        "soul_sand",
    ]
    .iter()
    .any(|word| path.contains(word))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LavaFlow {
    pub next: u64,
    /// Planned source cells, vent first.
    pub cells: Vec<Pos>,
    pub placed: usize,
    #[serde(default)]
    pub cool_at: Option<u64>,
}

/// Whether lava at `p` stays put within `reach` blocks: level or walled ground and nothing it could ruin.
fn contained(w: &dyn World, p: Pos, reach: i32) -> bool {
    (-reach..=reach).all(|dx| {
        let rest = reach - dx.abs();
        (-rest..=rest).all(|dz| {
            let at = [p[0] + dx, p[1], p[2] + dz];
            match w.event_flood_probe(at) {
                FloodProbe::Solid => true,
                FloodProbe::Air | FloodProbe::Plant(_) => {
                    w.event_flood_probe([at[0], at[1] - 1, at[2]]) == FloodProbe::Solid
                }
                FloodProbe::Water | FloodProbe::Keep => false,
            }
        })
    })
}

/// The source cells spreading from `vent`, at most [`MAX_SOURCES`].
pub fn plan_flow(camp: &Camp, w: &dyn World, vent: Pos, reach: i32) -> Vec<Pos> {
    let protected = es::protected_boxes(camp);
    let span = 2 * reach + 1;
    let usable = |p: Pos| {
        let corner = [p[0] - reach, p[1], p[2] - reach];
        matches!(
            w.event_flood_probe(p),
            FloodProbe::Air | FloodProbe::Plant(_)
        ) && es::in_claim(camp, corner, [span, 1, span])
            && es::safe_volume(corner, [span, 1, span], p, reach, &protected, |_| true)
            && contained(w, p, reach)
    };
    let mut cells = Vec::new();
    let mut seen = BTreeSet::from([vent]);
    let mut queue = VecDeque::from([vent]);
    while let Some(p) = queue.pop_front() {
        if cells.len() >= MAX_SOURCES {
            break;
        }
        if !usable(p) {
            continue;
        }
        cells.push(p);
        for [dx, dz] in SIDES {
            let n = [p[0] + dx, p[1], p[2] + dz];
            if seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    cells
}

impl Camp {
    /// Plans a flow on safe ground away from the colony; false where there is no volcanic ground for one.
    pub(crate) fn start_lava_flow(
        &mut self,
        w: &mut dyn World,
        now: u64,
        seed: u64,
        at: Option<Pos>,
    ) -> bool {
        if !self.trade.events.lava.is_empty() {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let Some(reach) = w.event_lava_reach(center) else {
            return false;
        };
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, n);
            let Some(vent) = super::traders::ground(w, col[0], col[2], center[1]) else {
                continue;
            };
            let cells = plan_flow(self, w, vent, i32::from(reach));
            if cells.len() >= MIN_SOURCES {
                self.trade.events.lava.push(LavaFlow {
                    next: now.saturating_add(WARNING_TICKS),
                    cells,
                    placed: 0,
                    cool_at: None,
                });
                return true;
            }
        }
        false
    }

    /// Pours one source per step, then turns the sources to stone; unloaded cells wait.
    pub(crate) fn lava_flow_step(&mut self, w: &mut dyn World, now: u64) {
        let protected = es::protected_boxes(self);
        for flow in &mut self.trade.events.lava {
            if let Some(cool_at) = flow.cool_at {
                if cool_at <= now {
                    flow.cells.retain(|&p| !w.event_lava_cool(p));
                }
                continue;
            }
            if now < flow.next {
                continue;
            }
            if let Some(&p) = flow.cells.get(flow.placed) {
                // Someone may have built here since the warning.
                let built = !es::safe_volume(p, [1, 1, 1], p, 0, &protected, |_| true);
                let open = matches!(
                    w.event_flood_probe(p),
                    FloodProbe::Air | FloodProbe::Plant(_)
                );
                if !built
                    && (open && w.event_lava_pour(p) || w.block_id(p).as_deref() == Some(LAVA))
                {
                    flow.placed += 1;
                } else {
                    flow.cells.remove(flow.placed);
                }
                flow.next = now.saturating_add(STEP_TICKS);
            }
            if flow.placed >= flow.cells.len() {
                flow.cool_at = Some(now.saturating_add(MOLTEN_TICKS));
            }
        }
        self.trade.events.lava.retain(|f| !f.cells.is_empty());
    }
}
