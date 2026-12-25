//! EV30: the lava flow. Its sources are kept in the chunk records of `river_flood`.

use super::camp::Camp;
use super::claims::Claim;
use super::event_structures as es;
use super::river_flood::{FloodCell, FloodPart, FloodProbe, Fluid, plan_event};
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
/// Blocks the lava runs from a source, as `event_lava.json` has it.
pub const REACH: i32 = 3;
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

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

/// A camp's running flow; its sources are in the chunk records.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LavaFlow {
    #[serde(default)]
    pub until: u64,
    /// Only in older saves, whose flows used the game's own lava: the sources, `placed` of them poured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Pos>,
    #[serde(default)]
    pub placed: usize,
}

/// Whether lava at `p` stays put: level or walled ground and nothing it could ruin.
fn contained(w: &dyn World, p: Pos) -> bool {
    (-REACH..=REACH).all(|dx| {
        let rest = REACH - dx.abs();
        (-rest..=rest).all(|dz| {
            let at = [p[0] + dx, p[1], p[2] + dz];
            match w.event_flood_probe(at) {
                FloodProbe::Solid => true,
                FloodProbe::Air
                | FloodProbe::Plant(_)
                | FloodProbe::Running
                | FloodProbe::Source(Fluid::Lava) => {
                    w.event_flood_probe([at[0], at[1] - 1, at[2]]) == FloodProbe::Solid
                }
                _ => false,
            }
        })
    })
}

/// Whether a source may stand at `p`: inside a claim, clear of the colony and contained.
pub(crate) fn fits(camps: &[Camp], w: &dyn World, p: Pos, protected: &[es::Boxed]) -> bool {
    let size = [2 * REACH + 1, 1, 2 * REACH + 1];
    let corner = [p[0] - REACH, p[1], p[2] - REACH];
    camps.iter().any(|camp| es::in_claim(camp, corner, size))
        && es::safe_volume(corner, size, p, REACH, protected, |_| true)
        && contained(w, p)
}

/// The source cells spreading from `vent`, at most [`MAX_SOURCES`].
pub fn plan_flow(camp: &Camp, w: &dyn World, vent: Pos) -> Vec<Pos> {
    let protected = es::protected_boxes(camp);
    let usable = |p: Pos| {
        matches!(
            w.event_flood_probe(p),
            FloodProbe::Air | FloodProbe::Plant(_)
        ) && fits(std::slice::from_ref(camp), w, p, &protected)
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
        if !w.event_volcanic(center) {
            return false;
        }
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, n);
            let Some(vent) = super::traders::ground(w, col[0], col[2], center[1]) else {
                continue;
            };
            let cells = plan_flow(self, w, vent);
            if cells.len() < MIN_SOURCES {
                continue;
            }
            let first = now.saturating_add(WARNING_TICKS);
            let step = |i: usize| first.saturating_add(i as u64 * STEP_TICKS);
            let until = step(cells.len() - 1).saturating_add(MOLTEN_TICKS);
            let cells = cells
                .into_iter()
                .enumerate()
                .map(|(i, pos)| FloodCell {
                    pos,
                    plant: None,
                    ground: None,
                    due: Some(step(i)),
                })
                .collect();
            let planned = plan_event(
                w,
                FloodPart {
                    until,
                    home: Claim::of(self).heart(),
                    fluid: Fluid::Lava,
                    cells,
                },
            );
            if planned {
                self.trade.events.lava.push(LavaFlow {
                    until,
                    ..LavaFlow::default()
                });
            }
            return planned;
        }
        false
    }
}
