//! EV30: the lava flow. Its sources are kept in the chunk records of `river_flood`.

use super::camp::Camp;
use super::claims::Claim;
use super::event_structures as es;
use super::river_flood::{
    FloodCell, FloodPart, FloodProbe, FloodStage, Fluid, add_part, chunk_of, hand_over,
};
use super::traders::SCAN;
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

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
    /// When the sources turn to stone; older saves only know it after the last source.
    #[serde(default)]
    pub cool_at: Option<u64>,
    /// Blocks its lava runs, as planned.
    #[serde(default = "widest_reach")]
    pub reach: u8,
    /// The camp's claim centre at the start; None in saves from before the chunk records.
    #[serde(default)]
    pub home: Option<Pos>,
    /// Sources from such a save that no chunk record has taken over yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub old: Vec<Pos>,
    /// Chunks that took their old sources over, and when the copy here may go.
    #[serde(skip)]
    pub moved: BTreeMap<[i32; 2], u64>,
}

/// When a flow ends whose next of `left` sources comes at `next`.
pub fn end_of(next: u64, left: usize) -> u64 {
    let steps = left.saturating_sub(1) as u64;
    next.saturating_add(steps * STEP_TICKS)
        .saturating_add(MOLTEN_TICKS)
}

impl LavaFlow {
    fn end(&self) -> u64 {
        let left = self.cells.len().saturating_sub(self.placed);
        self.cool_at.unwrap_or_else(|| end_of(self.next, left))
    }

    /// This flow's part of a chunk record, with `cells` as its sources.
    fn part(&self, cells: &[Pos]) -> FloodPart {
        FloodPart {
            until: self.end(),
            home: self.home.unwrap_or_default(),
            fluid: Fluid::Lava,
            cells: cells
                .iter()
                .map(|&pos| FloodCell {
                    pos,
                    plant: None,
                    ground: None,
                    stage: FloodStage::Wet,
                })
                .collect(),
        }
    }

    /// Puts a source in the world, recorded first; whether it stands.
    fn pour(&self, w: &mut dyn World, p: Pos) -> bool {
        if !add_part(w, chunk_of(p), self.part(&[p])) {
            return false;
        }
        let poured = w.event_lava_pour(p);
        if !poured {
            self.forget(w, p);
        }
        poured
    }

    /// Whether the source at `p` is still this flow's own.
    fn owns(&self, w: &dyn World, p: Pos) -> bool {
        let part = self.part(&[]);
        w.event_flood_record(chunk_of(p)).is_some_and(|r| {
            r.parts
                .iter()
                .any(|q| q.same_event(&part) && q.cells.iter().any(|c| c.pos == p))
        })
    }

    fn forget(&self, w: &mut dyn World, p: Pos) {
        let part = self.part(&[]);
        let Some(saved) = w.event_flood_record(chunk_of(p)) else {
            return;
        };
        let mut record = (*saved).clone();
        for q in record.parts.iter_mut().filter(|q| q.same_event(&part)) {
            q.cells.retain(|c| c.pos != p);
        }
        record.parts.retain(|q| !q.cells.is_empty());
        w.set_event_flood_record(chunk_of(p), record);
    }

    /// Turns the source at `p` to stone if it is this flow's; false when it has to be tried again.
    fn cool_now(&self, w: &mut dyn World, p: Pos) -> bool {
        if w.block(p) == BlockView::Unloaded {
            return false;
        }
        if self.owns(w, p) {
            if !w.event_lava_cool(p) {
                return false;
            }
            self.forget(w, p);
        }
        true
    }

    /// Hands the sources of a flow from an older save over to the chunk records.
    fn take_over(&mut self, w: &mut dyn World, home: Pos, now: u64) {
        if self.home.is_none() {
            self.home = Some(home);
            self.next = self.next.max(now);
            self.cool_at = Some(self.end());
            self.old = self.cells[..self.placed.min(self.cells.len())].to_vec();
        }
        let chunks: BTreeSet<[i32; 2]> = self.old.iter().map(|&p| chunk_of(p)).collect();
        for chunk in chunks {
            let mine = |p: &Pos| chunk_of(*p) == chunk;
            let cells: Vec<Pos> = self.old.iter().copied().filter(mine).collect();
            let part = self.part(&cells);
            if hand_over(w, &mut self.moved, chunk, part, now) {
                self.old.retain(|p| !mine(p));
            }
        }
    }
}

/// Runs the lava flows of all camps, whatever their people or their trade do; whether `camps` changed.
pub fn lava_step(w: &mut dyn World, camps: &mut [Camp], now: u64) -> bool {
    let mut dirty = false;
    for camp in camps {
        let due = |f: &LavaFlow| {
            f.home.is_none() || f.end() <= now || (f.placed < f.cells.len() && f.next <= now)
        };
        let lava = &camp.trade.events.lava;
        if lava.is_empty() || (now % SCAN != 0 && !lava.iter().any(due)) {
            continue;
        }
        let before = lava.clone();
        camp.lava_flow_step(w, now);
        dirty |= camp.trade.events.lava != before;
    }
    dirty
}

/// Old saves didn't store the reach: watch the widest one.
fn widest_reach() -> u8 {
    7
}

/// The cells within `reach` blocks of `p` at its height.
fn around(p: Pos, reach: i32) -> impl Iterator<Item = Pos> {
    (-reach..=reach).flat_map(move |dx| {
        let rest = reach - dx.abs();
        (-rest..=rest).map(move |dz| [p[0] + dx, p[1], p[2] + dz])
    })
}

/// Whether lava at `p` stays put within `reach` blocks: level or walled ground and nothing it could ruin.
fn contained(w: &dyn World, p: Pos, reach: i32) -> bool {
    around(p, reach).all(|at| match w.event_flood_probe(at) {
        FloodProbe::Solid => true,
        FloodProbe::Air | FloodProbe::Plant(_) => {
            w.event_flood_probe([at[0], at[1] - 1, at[2]]) == FloodProbe::Solid
        }
        // The flow's own lava, poured earlier.
        FloodProbe::Keep if w.block_id(at).as_deref() == Some(LAVA) => {
            w.event_flood_probe([at[0], at[1] - 1, at[2]]) == FloodProbe::Solid
        }
        FloodProbe::Water | FloodProbe::Stream | FloodProbe::Keep => false,
    })
}

/// Whether lava entering `at` could now drop below the flow's level and run past its plan.
fn leaks(w: &dyn World, at: Pos) -> bool {
    let floor = [at[0], at[1] - 1, at[2]];
    w.block(floor) != BlockView::Unloaded
        && w.event_flood_probe(at) != FloodProbe::Solid
        && !matches!(
            w.event_flood_probe(floor),
            FloodProbe::Solid | FloodProbe::Water | FloodProbe::Stream
        )
}

/// Cools every poured source that can reach a hole that opened since the plan, so the lava drains.
fn hold_limit(w: &mut dyn World, flow: &mut LavaFlow) {
    let reach = i32::from(flow.reach);
    let poured = &flow.cells[..flow.placed.min(flow.cells.len())];
    let footprint: BTreeSet<Pos> = poured.iter().flat_map(|&p| around(p, reach)).collect();
    let holes: Vec<Pos> = footprint.into_iter().filter(|&at| leaks(w, at)).collect();
    if holes.is_empty() {
        return;
    }
    let mut i = 0;
    while i < flow.placed.min(flow.cells.len()) {
        let p = flow.cells[i];
        let fed = holes
            .iter()
            .any(|h| (h[0] - p[0]).abs() + (h[2] - p[2]).abs() <= reach);
        if fed && flow.cool_now(w, p) {
            flow.cells.remove(i);
            flow.placed -= 1;
        } else {
            i += 1;
        }
    }
}

/// Whether a source may stand at `p`: inside the claim, clear of the colony and contained.
fn fits(camp: &Camp, w: &dyn World, p: Pos, reach: i32, protected: &[es::Boxed]) -> bool {
    let span = 2 * reach + 1;
    let corner = [p[0] - reach, p[1], p[2] - reach];
    es::in_claim(camp, corner, [span, 1, span])
        && es::safe_volume(corner, [span, 1, span], p, reach, protected, |_| true)
        && contained(w, p, reach)
}

/// The source cells spreading from `vent`, at most [`MAX_SOURCES`].
pub fn plan_flow(camp: &Camp, w: &dyn World, vent: Pos, reach: i32) -> Vec<Pos> {
    let protected = es::protected_boxes(camp);
    let usable = |p: Pos| {
        matches!(
            w.event_flood_probe(p),
            FloodProbe::Air | FloodProbe::Plant(_)
        ) && fits(camp, w, p, reach, &protected)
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
                let next = now.saturating_add(WARNING_TICKS);
                self.trade.events.lava.push(LavaFlow {
                    next,
                    cool_at: Some(end_of(next, cells.len())),
                    cells,
                    placed: 0,
                    reach,
                    home: Some(Claim::of(self).heart()),
                    old: Vec::new(),
                    moved: BTreeMap::new(),
                });
                return true;
            }
        }
        false
    }

    /// Pours one source per step; the chunk records turn them to stone at the end.
    pub(crate) fn lava_flow_step(&mut self, w: &mut dyn World, now: u64) {
        let protected = es::protected_boxes(self);
        let home = Claim::of(self).heart();
        let mut flows = std::mem::take(&mut self.trade.events.lava);
        for flow in &mut flows {
            flow.take_over(w, home, now);
            hold_limit(w, flow);
            if now < flow.next || now >= flow.end() {
                continue;
            }
            if let Some(&p) = flow.cells.get(flow.placed) {
                // Someone may have built or dug here since the warning.
                let safe = fits(self, w, p, i32::from(flow.reach), &protected);
                let open = matches!(
                    w.event_flood_probe(p),
                    FloodProbe::Air | FloodProbe::Plant(_)
                );
                // Lava that runs or stands here already is not poured again, and not the flow's own source.
                if safe && (open && flow.pour(w, p) || w.block_id(p).as_deref() == Some(LAVA)) {
                    flow.placed += 1;
                } else {
                    flow.cells.remove(flow.placed);
                }
                flow.next = now.saturating_add(STEP_TICKS);
            }
        }
        flows.retain(|f| !f.old.is_empty() || (!f.cells.is_empty() && now < f.end()));
        self.trade.events.lava = flows;
    }
}
