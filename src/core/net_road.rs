//! NET8: infrastructure cable one block below the colony's road paths, with a branch to under every hut terminal.

use super::camp::{Camp, ZoneKind, overlaps};
use super::claims::Claim;
use super::jobs::{Detail, Job, JobKey};
use super::net_cable::{CABLE_BLOCK, SIDES};
use super::{BlockView, ColonistId, Pos, Reason, ToolKind, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet};

/// Rows of the camp's square looked at for roads on each planning pass.
const ROWS_PER_PASS: i32 = 4;
/// Blocks above and below the centre that roads are looked for in.
const SURVEY_HEIGHT: i32 = 8;
/// Ticks between two route searches while the terminals stay where they are.
pub const REROUTE: u64 = 200;
/// Ticks until a run that could not reach everything is searched again, while nothing changed.
const RETRY: u64 = 6000;
/// How far a branch may go straight down through a building's own foundation.
pub(crate) const MAX_DROP: i32 = 8;
/// Starts tried when the first one is cut off.
const STARTS: usize = 4;
/// Cells one route search may open.
const SEARCH_LIMIT: usize = 30_000;
/// Cable jobs on the board at once.
const WINDOW: usize = 4;
/// A step under a road costs this much less than one under other ground.
const ROAD_STEP: u32 = 1;
const GROUND_STEP: u32 = 4;

/// A cable cell directly under a terminal: what stood there, and whose hut it serves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CableEnd {
    pub cell: Pos,
    pub was: String,
    pub hut: u32,
}

/// Saved: the cells the colony laid cable in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadCable {
    #[serde(default)]
    pub cells: BTreeSet<Pos>,
    #[serde(default)]
    pub ends: Vec<CableEnd>,
}

impl RoadCable {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.ends.is_empty()
    }
}

/// Runtime: the roads seen and the run planned for them.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub roads: BTreeSet<Pos>,
    pub next_row: i32,
    pub route: Vec<Pos>,
    pub routed: Option<u64>,
    pub routed_ends: Vec<Pos>,
    pub routed_roads: usize,
    /// The last search left something out.
    pub cut_off: bool,
    pub told_missing: bool,
    pub told_unreached: BTreeSet<Pos>,
}

fn add(p: Pos, d: Pos) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

fn up(p: Pos) -> Pos {
    [p[0], p[1] + 1, p[2]]
}

fn down(p: Pos) -> Pos {
    [p[0], p[1] - 1, p[2]]
}

/// Natural ground a cable may replace; anything built is left alone.
pub fn is_ground(id: &str) -> bool {
    id.strip_prefix("minecraft:").is_some_and(|path| {
        matches!(
            path,
            "dirt"
                | "grass_block"
                | "coarse_dirt"
                | "rooted_dirt"
                | "podzol"
                | "mycelium"
                | "mud"
                | "moss_block"
                | "sand"
                | "red_sand"
                | "gravel"
                | "clay"
                | "stone"
                | "deepslate"
                | "andesite"
                | "diorite"
                | "granite"
                | "tuff"
                | "calcite"
                | "sandstone"
                | "red_sandstone"
                | "terracotta"
                | "netherrack"
                | "snow_block"
        )
    })
}

/// One connected run from `start` to every target it can reach, in the order to lay it (each cell
/// touches one before it). `open`: cells a cable may be in; `cost`: of a step into a cell.
pub fn route(
    start: Pos,
    targets: &BTreeSet<Pos>,
    open: impl Fn(Pos) -> bool,
    cost: impl Fn(Pos) -> u32,
) -> Vec<Pos> {
    let mut tree = BTreeSet::from([start]);
    let mut order = vec![start];
    let mut waiting: BTreeSet<Pos> = targets.iter().copied().filter(|&p| p != start).collect();
    let mut dist = BTreeMap::from([(start, 0u32)]);
    let mut parent = BTreeMap::<Pos, Pos>::new();
    let mut known = BTreeMap::<Pos, bool>::new();
    let mut heap = BinaryHeap::from([Reverse((0u32, start))]);
    let mut opened = 0;
    while !waiting.is_empty() && opened < SEARCH_LIMIT {
        let Some(Reverse((d, p))) = heap.pop() else {
            break;
        };
        if dist.get(&p).is_some_and(|&best| best < d) {
            continue;
        }
        if waiting.contains(&p) {
            let mut path = Vec::new();
            let mut at = p;
            while !tree.contains(&at) {
                path.push(at);
                let Some(&from) = parent.get(&at) else { break };
                at = from;
            }
            for cell in path.into_iter().rev() {
                tree.insert(cell);
                order.push(cell);
                waiting.remove(&cell);
                dist.insert(cell, 0);
                heap.push(Reverse((0, cell)));
            }
            continue;
        }
        opened += 1;
        for side in SIDES {
            let n = add(p, side);
            if tree.contains(&n) || !*known.entry(n).or_insert_with(|| open(n)) {
                continue;
            }
            let through = d.saturating_add(cost(n));
            if dist.get(&n).is_none_or(|&old| through < old) {
                dist.insert(n, through);
                parent.insert(n, p);
                heap.push(Reverse((through, n)));
            }
        }
    }
    order
}

/// Whether a cable can get from under a terminal to the ground outside its building.
pub(crate) struct WaysOut<'a> {
    around: Around<'a>,
    parts: &'a HashSet<Pos>,
    /// Corners of the building.
    low: Pos,
    high: Pos,
    /// Ground shut in by the building, such as earth behind a cellar wall.
    shut: HashSet<Pos>,
}

/// What a way out is read from: the standing world, or a blueprint nothing of which stands yet.
enum Around<'a> {
    World(&'a dyn World),
    Plan {
        full: &'a HashSet<Pos>,
        ground: &'a HashSet<Pos>,
        air: &'a HashSet<Pos>,
        /// The highest layer taken for natural ground where the blueprint says nothing.
        surface: i32,
    },
}

impl<'a> WaysOut<'a> {
    pub(crate) fn new(w: &'a dyn World, parts: &'a HashSet<Pos>) -> WaysOut<'a> {
        WaysOut::around(Around::World(w), parts)
    }

    /// The same question of a building still to be built.
    pub(crate) fn planned(
        parts: &'a HashSet<Pos>,
        full: &'a HashSet<Pos>,
        ground: &'a HashSet<Pos>,
        air: &'a HashSet<Pos>,
        surface: i32,
    ) -> WaysOut<'a> {
        WaysOut::around(
            Around::Plan {
                full,
                ground,
                air,
                surface,
            },
            parts,
        )
    }

    fn around(around: Around<'a>, parts: &'a HashSet<Pos>) -> WaysOut<'a> {
        let (mut low, mut high) = ([i32::MAX; 3], [i32::MIN; 3]);
        for p in parts {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        WaysOut {
            around,
            parts,
            low,
            high,
            shut: HashSet::new(),
        }
    }

    /// Down from `end` through the building's full blocks, and from there through natural ground.
    pub(crate) fn from(&mut self, end: Pos) -> bool {
        for k in 0..=MAX_DROP {
            let at = [end[0], end[1] - k, end[2]];
            if k > 0 && !(self.parts.contains(&at) && self.full(at)) {
                break;
            }
            if SIDES.iter().any(|&d| self.leads_out(add(at, d))) {
                return true;
            }
        }
        false
    }

    fn full(&self, p: Pos) -> bool {
        match &self.around {
            Around::World(w) => w.block(p).id().is_some_and(super::net_hub::full_block),
            Around::Plan { full, .. } => full.contains(&p),
        }
    }

    fn buried_ground(&self, p: Pos) -> bool {
        !self.parts.contains(&p)
            && match &self.around {
                Around::World(w) => {
                    w.block(p).id().is_some_and(is_ground)
                        && SIDES.iter().all(|&d| w.block(add(p, d)).id().is_some())
                }
                Around::Plan {
                    ground,
                    air,
                    surface,
                    ..
                } => !air.contains(&p) && (p[1] <= *surface || ground.contains(&p)),
            }
    }

    fn leads_out(&mut self, start: Pos) -> bool {
        let mut seen = HashSet::new();
        let mut open = vec![start];
        while let Some(p) = open.pop() {
            if self.shut.contains(&p) || seen.contains(&p) || !self.buried_ground(p) {
                continue;
            }
            if p[1] < self.low[1]
                || [0, 2]
                    .iter()
                    .any(|&i| p[i] < self.low[i] || p[i] > self.high[i])
            {
                return true;
            }
            seen.insert(p);
            // Down last, so it is looked at first: most buildings have no cellar.
            open.extend(SIDES.iter().rev().map(|&d| add(p, d)));
        }
        self.shut.extend(seen);
        false
    }
}

/// What decides whether a cable may go into a cell.
pub(crate) struct Ground<'a> {
    camp: &'a Camp,
    w: &'a dyn World,
    claim: Claim,
    ends: BTreeSet<Pos>,
    /// Foundation cells straight below a terminal's cable, down to natural ground.
    drops: BTreeSet<Pos>,
    /// Cells of the buildings' blueprints: never replaced, except under a terminal.
    parts: BTreeSet<Pos>,
    /// Plots being deconstructed.
    removing: Vec<(Pos, Pos)>,
}

impl<'a> Ground<'a> {
    pub(crate) fn new(camp: &'a Camp, w: &'a dyn World, ends: &[Pos]) -> Ground<'a> {
        let mut parts = BTreeSet::new();
        for o in &camp.orders {
            parts.extend((0..o.blueprint.parts.len()).map(|k| o.part_pos(k)));
        }
        let mut drops = BTreeSet::new();
        for &end in ends {
            let below = (1..=MAX_DROP).map(|k| [end[0], end[1] - k, end[2]]);
            drops.extend(below.take_while(|p| parts.contains(p)));
        }
        let removing = camp
            .orders
            .iter()
            .filter(|o| !o.done && o.kind == super::construction::Kind::Remove)
            .map(|o| o.plot())
            .collect();
        Ground {
            camp,
            w,
            claim: Claim::of(camp),
            ends: ends.iter().copied().collect(),
            drops,
            parts,
            removing,
        }
    }

    fn id(&self, p: Pos) -> Option<String> {
        self.w.block(p).id().map(str::to_owned)
    }

    /// Ours, and nothing that must stay whole or dry is here.
    fn allowed(&self, p: Pos) -> bool {
        let heart = self.claim.heart();
        let foreign = |q: Pos| self.w.foreign_claim(q, heart);
        let fluid = |q: Pos| {
            matches!(
                self.w.block(q).id(),
                Some("minecraft:water" | "minecraft:lava")
            )
        };
        self.claim.holds(p)
            && !foreign(p)
            && !SIDES
                .iter()
                .any(|&d| foreign(add(p, d)) || fluid(add(p, d)))
            && !fluid(p)
            && !self.removing.iter().any(|plot| overlaps(*plot, (p, p)))
            && !self
                .camp
                .zones
                .iter()
                .any(|z| z.kind == ZoneKind::Restricted && z.contains(p))
            && self.w.container(p).is_none()
            && self.camp.hall != Some(p)
            && !self
                .camp
                .workplaces
                .iter()
                .any(|wp| wp.origin == p || wp.station == p)
    }

    /// Whether a cable may lie at `p`, or already does.
    pub(crate) fn open(&self, p: Pos) -> bool {
        if self.w.block(p) == BlockView::Unloaded {
            return false;
        }
        if !self.allowed(p) {
            return false;
        }
        let id = self.id(p);
        if id.as_deref() == Some(CABLE_BLOCK) {
            return true;
        }
        if self.ends.contains(&p) {
            return id.is_none_or(|id| !super::site::is_protected(&id, false));
        }
        // Through the foundation, also where a cellar shows its wall: a cable is a full block too.
        if self.drops.contains(&p) {
            return id.is_some_and(|id| {
                super::net_hub::full_block(&id) && !super::site::is_protected(&id, false)
            });
        }
        // Buried on every side: a slab or stair on a wall or a roof counts as road, its wall must not.
        let bare = |d: Pos| {
            matches!(
                self.w.block(add(p, d)),
                BlockView::Air | BlockView::Unloaded
            )
        };
        if SIDES.into_iter().any(bare) {
            return false;
        }
        if self.parts.contains(&p) {
            return false;
        }
        match id {
            Some(id) => is_ground(&id),
            // A hole under a road, dug and not yet filled.
            None => self.camp.rt.road.roads.contains(&up(p)),
        }
    }
}

impl Camp {
    /// Whether the block `id` at `pos` is the colony's own cable, which fills whatever a blueprint wants there.
    pub(crate) fn cable_here(&self, pos: Pos, id: &str) -> bool {
        id == CABLE_BLOCK && self.road_cable.cells.contains(&pos)
    }

    /// The cells directly under the huts' terminals.
    pub(crate) fn cable_ends(&self) -> Vec<Pos> {
        let mut ends: Vec<Pos> = self
            .workplaces
            .iter()
            .filter_map(|wp| self.network_terminal(wp.station))
            .map(down)
            .collect();
        ends.sort_unstable();
        ends.dedup();
        ends
    }

    fn survey_roads(&mut self, w: &dyn World) {
        let (c, r) = (self.center, self.radius);
        let width = 2 * r + 1;
        for _ in 0..ROWS_PER_PASS.min(width) {
            let x = c[0] - r + self.rt.road.next_row.rem_euclid(width);
            self.rt.road.next_row = (self.rt.road.next_row + 1).rem_euclid(width);
            for y in c[1] - SURVEY_HEIGHT..=c[1] + SURVEY_HEIGHT {
                for z in c[2] - r..=c[2] + r {
                    let p = [x, y, z];
                    let road = match w.block(p) {
                        BlockView::Unloaded => continue,
                        BlockView::Block { id, .. } => {
                            w.block_tagged(&id, super::roads::TAG)
                                && w.block(up(p)) == BlockView::Air
                        }
                        BlockView::Air => false,
                    };
                    if road {
                        self.rt.road.roads.insert(p);
                    } else {
                        self.rt.road.roads.remove(&p);
                    }
                }
            }
        }
    }

    /// Cable ends whose hut's terminal now stands somewhere else.
    fn moved_ends(&self) -> Vec<CableEnd> {
        self.road_cable
            .ends
            .iter()
            .filter(|e| {
                let terminal = self
                    .workplaces
                    .iter()
                    .find(|wp| wp.id == e.hut)
                    .and_then(|wp| self.network_terminal(wp.station));
                terminal.is_some_and(|t| down(t) != e.cell)
            })
            .cloned()
            .collect()
    }

    fn reroute(&mut self, w: &dyn World, ends: &[Pos], moved: &[CableEnd]) {
        let is_cable = |p: Pos| w.block(p).id() == Some(CABLE_BLOCK);
        let under: BTreeSet<Pos> = self.rt.road.roads.iter().copied().map(down).collect();
        let laid: Vec<Pos> = self
            .road_cable
            .cells
            .iter()
            .copied()
            .filter(|&p| is_cable(p) && !moved.iter().any(|e| e.cell == p))
            .collect();
        // Branches start at a road: with none, and nothing laid, there is no run to plan.
        if under.is_empty() && laid.is_empty() {
            self.rt.road.route.clear();
            return;
        }
        let ground = Ground::new(self, w, ends);
        // A moved terminal's old cell is coming out, so no run goes through it.
        let open = |p: Pos| !moved.iter().any(|e| e.cell == p) && ground.open(p);
        let targets: BTreeSet<Pos> = laid
            .iter()
            .chain(ends)
            .chain(&under)
            .copied()
            .filter(|&p| open(p))
            .collect();
        let cost = |p: Pos| {
            if is_cable(p) {
                0
            } else if under.contains(&p) {
                ROAD_STEP
            } else {
                GROUND_STEP
            }
        };
        // The network's power comes from the hub, so its run wins; one that is cut off must not stop the rest.
        let hub = self.hub_terminal().map(down);
        let starts = hub.iter().chain(ends).chain(&laid).chain(&under);
        let mut tried = BTreeSet::new();
        let mut best = ((false, 0, 0), Vec::new());
        let mut searches = 0;
        for &start in starts {
            if searches == STARTS || !targets.contains(&start) || tried.contains(&start) {
                continue;
            }
            searches += 1;
            let run = route(start, &targets, &open, cost);
            tried.extend(run.iter().copied());
            let met = ends.iter().filter(|e| run.contains(e)).count();
            let score = (
                run.len() > 1 && hub.is_some_and(|h| run.contains(&h)),
                met,
                run.len(),
            );
            if score > best.0 {
                best = (score, run);
            }
            if best.0.0 || targets.is_subset(&tried) {
                break;
            }
        }
        let run = best.1;
        let reached: BTreeSet<Pos> = run.iter().copied().collect();
        let cut_off = !targets.is_subset(&reached) || ends.iter().any(|e| !reached.contains(e));
        let unreached: Vec<Pos> = ends
            .iter()
            .copied()
            .filter(|p| !reached.contains(p))
            .collect();
        let standing: Vec<Pos> = run.iter().copied().filter(|&p| is_cable(p)).collect();
        // Cells no longer cable and no longer wanted are forgotten.
        let gone: Vec<Pos> = self
            .road_cable
            .cells
            .iter()
            .copied()
            .filter(|&p| !reached.contains(&p) && w.block(p) != BlockView::Unloaded && !is_cable(p))
            .collect();
        for p in gone {
            self.road_cable.cells.remove(&p);
            self.road_cable.ends.retain(|e| e.cell != p);
        }
        self.road_cable.cells.extend(standing);
        for p in &unreached {
            if self.rt.road.told_unreached.insert(*p) {
                self.rt.notices.push(line!(
                    "message.foundry_settlements.cable_no_way",
                    "No safe way to lay cable to the terminal at %s.",
                    super::line::coords(up(*p))
                ));
            }
        }
        self.rt
            .road
            .told_unreached
            .retain(|p| unreached.contains(p));
        self.rt.road.route = run;
        self.rt.road.cut_off = cut_off;
    }

    /// The block to put back where a terminal used to stand: the building's own, else what was there.
    fn floor_at(&self, end: &CableEnd) -> Option<Detail> {
        let part = self
            .orders
            .iter()
            .rev()
            .filter(|o| o.kind != super::construction::Kind::Remove)
            .find_map(|o| {
                (0..o.blueprint.parts.len())
                    .find(|&k| o.part_pos(k) == end.cell)
                    .map(|k| (&o.blueprint.parts[k], o.rot))
            });
        let tool = super::site::dug_with(CABLE_BLOCK);
        match part {
            Some((part, rot)) => Some(Detail::Cable {
                item: part.item.clone(),
                block: part.block.clone(),
                yaw: part.yaw(rot),
                props: super::blueprint::rotate_props(&part.props, rot),
                tool,
            }),
            None => (!end.was.is_empty()).then(|| Detail::Cable {
                item: super::site::dug_item(&end.was),
                block: end.was.clone(),
                yaw: None,
                props: Vec::new(),
                tool,
            }),
        }
    }

    /// Cable to lay and floors to restore, once the colony is networked.
    pub(crate) fn plan_road_cable(&mut self, w: &dyn World, board: &mut Vec<Job>, now: u64) {
        if !super::research_tree::networked_unlocked(self) {
            return;
        }
        self.survey_roads(w);
        let ends = self.cable_ends();
        let moved = self.moved_ends();
        for end in &moved {
            if w.block(end.cell).id() != Some(CABLE_BLOCK) {
                self.road_cable.ends.retain(|e| e.cell != end.cell);
            } else if let Some(detail) = self.floor_at(end) {
                board.push(Job {
                    key: JobKey::Cable { pos: end.cell },
                    at: end.cell,
                    urgent: false,
                    detail,
                });
            }
        }
        let road = &self.rt.road;
        let pause = if road.cut_off { RETRY } else { REROUTE };
        if road.routed.is_none_or(|t| now >= t + pause || now < t)
            || road.routed_ends != ends
            || (road.routed_roads != road.roads.len()
                && road.routed.is_none_or(|t| now >= t + REROUTE))
        {
            self.reroute(w, &ends, &moved);
            self.rt.road.routed = Some(now);
            self.rt.road.routed_ends = ends;
            self.rt.road.routed_roads = self.rt.road.roads.len();
        }
        let mut open = 0;
        let mut standing = Vec::new();
        for &pos in &self.rt.road.route {
            if open == WINDOW {
                break;
            }
            let tool = match w.block(pos) {
                BlockView::Unloaded => continue,
                BlockView::Block { id, .. } if id == CABLE_BLOCK => {
                    standing.push(pos);
                    continue;
                }
                view => view.id().and_then(super::site::dug_with),
            };
            if moved.iter().any(|e| e.cell == pos) {
                continue;
            }
            let key = JobKey::Cable { pos };
            open += usize::from(!self.rt.backoff.contains_key(&key));
            let detail = Detail::Cable {
                item: CABLE_BLOCK.to_owned(),
                block: CABLE_BLOCK.to_owned(),
                yaw: None,
                props: Vec::new(),
                tool,
            };
            board.push(Job {
                key,
                at: pos,
                urgent: false,
                detail,
            });
        }
        self.road_cable.cells.extend(standing);
        self.tell_missing_cable(w, open > 0);
    }

    fn tell_missing_cable(&mut self, w: &dyn World, wanted: bool) {
        // `stock` leaves out what a builder has reserved and not yet taken.
        let missing = wanted
            && self.stock(w, CABLE_BLOCK) == 0
            && !self.rt.reserved.keys().any(|(_, item)| item == CABLE_BLOCK)
            && !self
                .colonists
                .iter()
                .any(|c| w.cargo(c.id).contains_key(CABLE_BLOCK));
        if missing && !self.rt.road.told_missing {
            self.rt.notices.push(line!(
                "message.foundry_settlements.cable_missing",
                "The builders need infrastructure cable to wire the roads."
            ));
        }
        self.rt.road.told_missing = missing;
    }

    /// Takes out what stands at `pos` and puts `block` there for one `item`, in one go, so nothing
    /// falls into the hole.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn swap_block(
        &mut self,
        i: usize,
        w: &mut dyn World,
        pos: Pos,
        item: &str,
        block: &str,
        yaw: Option<f32>,
        props: &[(String, String)],
        tool: Option<ToolKind>,
    ) -> Result<bool, Reason> {
        let id: ColonistId = self.colonists[i].id;
        let before = w.block(pos).id().map(str::to_owned);
        if before.as_deref() == Some(block) {
            return Ok(true);
        }
        if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        let ends = self.cable_ends();
        if block == CABLE_BLOCK && !Ground::new(self, &*w, &ends).open(pos) {
            return Err(Reason::Refused("no cable may go there".into()));
        }
        if let Some(standing) = before.as_deref() {
            let held = match tool {
                Some(kind) => Some(self.ready_break_tool(i, w, kind, Some(standing))?),
                None => None,
            };
            w.break_with(id, pos, held.as_deref())?;
        }
        w.set_exact(id, pos, item, block, yaw, props)?;
        self.road_cable.ends.retain(|e| e.cell != pos);
        if block == CABLE_BLOCK {
            self.road_cable.cells.insert(pos);
            let hut = self
                .workplaces
                .iter()
                .find(|wp| self.network_terminal(wp.station) == Some(up(pos)))
                .map(|wp| wp.id);
            if let Some(hut) = hut {
                self.road_cable.ends.push(CableEnd {
                    cell: pos,
                    was: before.unwrap_or_default(),
                    hut,
                });
            }
        } else {
            self.road_cable.cells.remove(&pos);
            self.rt.road.routed = None;
        }
        Ok(true)
    }
}
