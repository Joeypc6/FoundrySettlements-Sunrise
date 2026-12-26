//! #688: the quarry buildings' pit, taken down layer by layer. The pit is the blueprint's free ground in
//! front of the hut; the plan is derived from the blocks each pass, so a save in the middle resumes there.
//!
//! Way out: a ladder column on the pit's front wall gets each layer's ladder before the rest of the
//! layer is dug, and a layer is dug from the cells farthest from the ladder towards it.

use std::collections::{BTreeMap, HashSet, VecDeque};

use super::blueprint;
use super::camp::{Camp, Workplace, block_of, standable};
use super::jobs::{Job, Stage};
use super::mine_hazard::Hazard;
use super::mine_shaft::LOWEST;
use super::mine_site::{self, SiteState, State, Stop, Want, push_dig, push_set};
use super::{BlockView, ColonistId, Counts, Pos, Reason, World};
use crate::core::line::Line;
use crate::line;

/// Each quarry's building id and the most layers it takes down.
pub const KINDS: [(&str, u8); 3] = [("quarry", 24), ("mediumquarry", 48), ("largequarry", 64)];
/// Cells of one layer on the board at once.
const BATCH: usize = 16;
/// Open layers one pass moves down past.
const SKIP: u8 = 4;
/// No quarry reaches farther than this from its hut block.
const REACH: i32 = 80;

/// An x and z.
pub type Col = [i32; 2];

pub fn is_quarry(id: &str) -> bool {
    KINDS.iter().any(|k| k.0 == id)
}

fn sides([x, z]: Col) -> [Col; 4] {
    [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]]
}

fn at([x, z]: Col, y: i32) -> Pos {
    [x, y, z]
}

#[derive(Clone, Debug)]
pub struct Pit {
    /// The pit's columns, with their steps from the ladder.
    pub dist: BTreeMap<Col, u32>,
    /// The height of the top layer: the ground the hut stands on.
    pub top: i32,
    /// The layers this kind of quarry takes down.
    pub depth: u8,
    /// The ladder's column and the step from it into its wall.
    pub ladder: Col,
    pub out: Col,
    /// The gaps of the fence around the pit, each with the step from it into the pit.
    pub rim: Vec<(Col, Col)>,
}

impl Pit {
    pub fn contains(&self, p: Pos) -> bool {
        p[1] <= self.top
            && p[1] > self.top - i32::from(self.depth)
            && self.dist.contains_key(&[p[0], p[2]])
    }

    pub fn ladder_at(&self, layer: u8) -> Pos {
        at(self.ladder, self.top - i32::from(layer))
    }

    fn gap(&self, p: Pos) -> Option<Col> {
        (p[1] == self.top + 1)
            .then(|| self.rim.iter().find(|g| g.0 == [p[0], p[2]]))
            .flatten()
            .map(|g| g.1)
    }
}

fn quarries(camp: &Camp) -> impl Iterator<Item = &Workplace> {
    camp.workplaces
        .iter()
        .filter(|p| is_quarry(p.building_id()))
}

/// The pit of the quarry building `wp`: the columns inside its fence that no block of the building
/// stands in, and that can be walked from the ladder.
pub fn geometry(camp: &Camp, wp: &Workplace) -> Option<Pit> {
    let depth = KINDS.iter().find(|k| k.0 == wp.building_id())?.1;
    let order = camp
        .orders
        .iter()
        .rev()
        .find(|o| o.done && o.origin == wp.origin)?;
    let parts = &order.blueprint.parts;
    let columns = |keep: fn(i32) -> bool| -> HashSet<Col> {
        parts
            .iter()
            .filter(|q| keep(q.at[1]))
            .map(|q| [q.at[0], q.at[2]])
            .collect()
    };
    let floor = columns(|y| y <= 0);
    let standing = columns(|y| y == 0 || y == 1);
    let west = floor.iter().map(|c| c[0]).min()?;
    let east = floor.iter().map(|c| c[0]).max()?;
    let back = floor.iter().map(|c| c[1]).min()?;
    // The fence between the pit and the hut: the nearest row of the building that is half built.
    let front = (back + 3..=-2)
        .rev()
        .find(|&z| {
            let built = (west..=east).filter(|&x| floor.contains(&[x, z])).count();
            2 * built as i32 > east - west
        })
        .unwrap_or(-2);
    let inside = |c: Col| c[0] > west && c[0] < east && c[1] > back && c[1] < front;
    let free: HashSet<Col> = (west + 1..east)
        .flat_map(|x| (back + 1..front).map(move |z| [x, z]))
        .filter(|c| !floor.contains(c))
        .collect();
    let ladder = free
        .iter()
        .copied()
        .filter(|c| !free.contains(&[c[0], c[1] + 1]))
        .min_by_key(|c| {
            let fenced = standing.contains(&[c[0], c[1] + 1]);
            (fenced, front - c[1], c[0].abs(), c[0])
        })?;
    let mut steps = BTreeMap::from([(ladder, 0u32)]);
    let mut open = VecDeque::from([ladder]);
    while let Some(c) = open.pop_front() {
        let next = steps[&c] + 1;
        for n in sides(c) {
            if free.contains(&n) && !steps.contains_key(&n) {
                steps.insert(n, next);
                open.push_back(n);
            }
        }
    }
    let turned = |[x, z]: Col| {
        let r = blueprint::rotate([x, 0, z], order.rot);
        [r[0], r[2]]
    };
    let world = |c: Col| {
        let r = turned(c);
        [order.origin[0] + r[0], order.origin[2] + r[1]]
    };
    let mut rim: BTreeMap<Col, Col> = BTreeMap::new();
    for &c in steps.keys() {
        for n in sides(c) {
            if !inside(n) && !standing.contains(&n) {
                rim.insert(world(n), turned([c[0] - n[0], c[1] - n[1]]));
            }
        }
    }
    let top = order.origin[1] - 1;
    Some(Pit {
        dist: steps.into_iter().map(|(c, d)| (world(c), d)).collect(),
        top,
        depth: (top - LOWEST + 1).clamp(0, i32::from(depth)) as u8,
        ladder: world(ladder),
        out: turned([0, 1]),
        rim: rim.into_iter().collect(),
    })
}

fn near(wp: &Workplace, p: Pos) -> bool {
    (p[0] - wp.origin[0]).abs() <= REACH && (p[2] - wp.origin[2]).abs() <= REACH
}

fn pits<'a>(camp: &'a Camp, p: Pos) -> impl Iterator<Item = (&'a Workplace, Pit)> {
    quarries(camp)
        .filter(move |wp| near(wp, p))
        .filter_map(move |wp| Some((wp, geometry(camp, wp)?)))
}

/// The layers the quarry is dug to: the player's choice within its kind's depth.
pub fn depth_of(pit: &Pit, site: &SiteState) -> u8 {
    if site.lowest == 0 {
        pit.depth
    } else {
        site.lowest.min(pit.depth)
    }
}

/// Cells dug and cells in all, down to the lowest layer.
pub fn progress(pit: &Pit, site: &SiteState) -> (u32, u32) {
    let layer = pit.dist.len() as u32;
    let depth = u32::from(depth_of(pit, site));
    let total = layer * depth;
    let dug = layer * u32::from(site.layer) + site.done;
    (dug.min(total), total)
}

/// Why a quarry can't be upgraded: it has no further level.
pub(crate) fn no_upgrade() -> Line {
    line!(
        "error.foundry_settlements.quarry_one_level",
        "a quarry has only one level"
    )
}

pub(crate) fn closed(camp: &Camp, workplace: u32) -> bool {
    mine_site::site(camp, workplace).is_some_and(|s| s.closed)
}

/// Whether the quarry `wp` has no more stone to give: closed, or dug out.
pub(crate) fn spent(camp: &Camp, wp: &Workplace) -> bool {
    if !is_quarry(wp.building_id()) {
        return false;
    }
    let Some(site) = mine_site::site(camp, wp.id) else {
        return false;
    };
    site.closed || geometry(camp, wp).is_some_and(|pit| site.layer >= depth_of(&pit, site))
}

pub(crate) fn plan(camp: &mut Camp, w: &dyn World, board: &mut Vec<Job>) {
    let sites: Vec<Workplace> = quarries(camp).cloned().collect();
    for wp in sites {
        mine_site::plan_hauls(camp, w, &wp, board);
        let Some(pit) = geometry(camp, &wp) else {
            continue;
        };
        let mut site = mine_site::load(camp, wp.id);
        let fenced = fence(camp, w, &wp, &pit, site.closed, board);
        if site.closed {
            if fenced {
                release(camp, wp.id);
            }
        } else if !site.paused
            && !camp
                .mining
                .satisfied(camp.stock_and_packs(w, "minecraft:cobblestone"))
        {
            plan_layer(camp, w, &wp, &pit, &mut site, board);
        }
        mine_site::store(camp, site);
    }
}

fn release(camp: &mut Camp, workplace: u32) {
    let staff: Vec<ColonistId> = camp
        .colonists
        .iter()
        .filter(|c| c.workplace == Some(workplace))
        .map(|c| c.id)
        .collect();
    for id in staff {
        super::modules::unassign(camp, id);
    }
}

/// Gates in the fence's gaps while the pit is worked, fence once it is closed (with nobody left in
/// it). True when every gap with ground under it is as wanted.
fn fence(
    camp: &Camp,
    w: &dyn World,
    wp: &Workplace,
    pit: &Pit,
    closed: bool,
    board: &mut Vec<Job>,
) -> bool {
    let inside = |id: ColonistId| {
        w.colonist_pos(id)
            .map(block_of)
            .is_some_and(|b| b[1] <= pit.top && pit.dist.contains_key(&[b[0], b[2]]))
    };
    if closed && camp.colonists.iter().any(|c| inside(c.id)) {
        return false;
    }
    let want = if closed { Want::Fence } else { Want::Gate };
    let mut done = true;
    for &(gap, _) in &pit.rim {
        let p = at(gap, pit.top + 1);
        if w.block(at(gap, pit.top)).id().is_none() {
            continue;
        }
        match mine_site::state(w, p, want) {
            State::Done => {}
            State::Unloaded => done = false,
            State::Place => {
                done = false;
                if !mine_site::barred(camp, w, p, wp.origin) {
                    push_set(board, p, want);
                }
            }
            // Only our own gate is taken down to make room for the fence.
            State::Dig => {
                if closed && w.block(p).id().is_some_and(|i| i.ends_with("_fence_gate")) {
                    done = false;
                    push_dig(w, board, p);
                }
            }
        }
    }
    done
}

/// The ladder of the layer at `foot`, then its digging: no ladder, no layer.
#[allow(clippy::too_many_arguments)]
fn plan_ladder(
    camp: &mut Camp,
    w: &dyn World,
    wp: &Workplace,
    pit: &Pit,
    site: &mut SiteState,
    foot: Pos,
    state: State,
    board: &mut Vec<Job>,
) {
    let level = site.layer + 1;
    if let Some(hazard) = mine_site::fluid_hazard(w, foot) {
        return site.stop(camp, level, foot, Stop::Hazard(hazard));
    }
    let wall = [foot[0] + pit.out[0], foot[1], foot[2] + pit.out[1]];
    match w.block(wall) {
        BlockView::Unloaded => return,
        BlockView::Air => {
            return site.stop(camp, level, wall, Stop::Hazard(Hazard::Cave));
        }
        BlockView::Block { .. } => {
            if let Some(hazard) = mine_site::fluid_hazard(w, wall) {
                return site.stop(camp, level, wall, Stop::Hazard(hazard));
            }
        }
    }
    if state == State::Place {
        return push_set(board, foot, Want::Ladder);
    }
    let ours = |q: Pos| q[1] >= foot[1] && pit.dist.contains_key(&[q[0], q[2]]);
    if let Some((found, stop)) = mine_site::blocked(camp, w, foot, wp.origin, pit.top + 1, &ours) {
        return site.stop(camp, level, found, stop);
    }
    push_dig(w, board, foot);
}

fn plan_layer(
    camp: &mut Camp,
    w: &dyn World,
    wp: &Workplace,
    pit: &Pit,
    site: &mut SiteState,
    board: &mut Vec<Job>,
) {
    let depth = depth_of(pit, site);
    // A ladder missing above the worked layer is put back first.
    for layer in 0..site.layer.min(depth) {
        match mine_site::state(w, pit.ladder_at(layer), Want::Ladder) {
            State::Done => {}
            State::Unloaded => return,
            State::Dig | State::Place => {
                site.layer = layer;
                break;
            }
        }
    }
    site.stops.clear();
    if site.layer >= depth {
        return;
    }
    let own = camp
        .orders
        .iter()
        .rev()
        .find(|o| o.done && o.origin == wp.origin)
        .map(|o| o.bounds());
    for _ in 0..=SKIP {
        let y = pit.top - i32::from(site.layer);
        let foot = pit.ladder_at(site.layer);
        match mine_site::state(w, foot, Want::Ladder) {
            State::Unloaded => return,
            State::Done => {}
            state => {
                site.done = 0;
                return plan_ladder(camp, w, wp, pit, site, foot, state, board);
            }
        }
        let mut left: Vec<(u32, Pos)> = Vec::new();
        for (&col, &steps) in &pit.dist {
            if col == pit.ladder {
                continue;
            }
            let p = at(col, y);
            match mine_site::state(w, p, Want::Open) {
                State::Unloaded => return,
                State::Done if !mine_site::fluid(w, p) => {}
                _ => left.push((steps, p)),
            }
        }
        site.done = (pit.dist.len() - left.len()) as u32;
        if left.is_empty() {
            site.layer += 1;
            site.done = 0;
            if site.layer >= depth {
                let [x, y, z] = wp.origin;
                camp.rt.notices.push(line!(
                    "message.foundry_settlements.quarry_done",
                    "The quarry is dug out (%s %s %s)",
                    x,
                    y,
                    z
                ));
                return;
            }
            continue;
        }
        left.sort_by_key(|&(steps, p)| (std::cmp::Reverse(steps), p));
        // Open cells of this layer and the ones over it are the quarry's own, not a cave.
        let ours = |q: Pos| {
            q[1] >= y && pit.dist.contains_key(&[q[0], q[2]])
                || own.is_some_and(|(lo, hi)| (0..3).all(|i| q[i] >= lo[i] && q[i] <= hi[i]))
        };
        let level = site.layer + 1;
        // Only one ring at a time: the miners stand on the next one in, which stays solid.
        let mut ring = None;
        let mut posted = 0;
        for (steps, p) in left {
            if posted == BATCH || ring.is_some_and(|r| steps < r) {
                break;
            }
            if let Some(hazard) = mine_site::fluid_hazard(w, p) {
                site.stop(camp, level, p, Stop::Hazard(hazard));
                continue;
            }
            if let Some((found, stop)) =
                mine_site::blocked(camp, w, p, wp.origin, pit.top + 1, &ours)
            {
                site.stop(camp, level, found, stop);
                continue;
            }
            push_dig(w, board, p);
            ring = Some(steps);
            posted += 1;
        }
        return;
    }
}

/// Where a miner stands to work the quarry cell `p` or the fence gap at `p`; `None` for another block.
pub(crate) fn dig_stand(camp: &Camp, w: &dyn World, p: Pos) -> Option<Pos> {
    pits(camp, p).find_map(|(_, pit)| {
        let col = [p[0], p[2]];
        if let Some(into) = pit.gap(p) {
            let outer = [p[0] - into[0], p[1], p[2] - into[1]];
            return sides(col)
                .into_iter()
                .filter(|n| !pit.dist.contains_key(n))
                .map(|n| at(n, p[1]))
                .find(|&q| standable(w, q))
                .or(Some(outer));
        }
        if !pit.contains(p) {
            return None;
        }
        if col == pit.ladder {
            let above = [p[0], p[1] + 1, p[2]];
            // The top cell has no ladder over it to hang on: it is worked from the wall's side.
            return Some(if w.block(above).id() == Some("minecraft:ladder") {
                above
            } else {
                [p[0] + pit.out[0], p[1] + 1, p[2] + pit.out[1]]
            });
        }
        let here = pit.dist[&col];
        let on = |n: Col| {
            (pit.dist.contains_key(&n) && matches!(w.block(at(n, p[1])), BlockView::Block { .. }))
                .then(|| at(n, p[1] + 1))
        };
        sides(col)
            .into_iter()
            .filter(|n| pit.dist.get(n).is_some_and(|&d| d < here))
            .find_map(on)
            .or_else(|| sides(col).into_iter().find_map(on))
            .or(Some([p[0], p[1] + 1, p[2]]))
    })
}

/// The ladder that goes up in the same trip as the dig of the ladder cell `p`.
pub(crate) fn ladder_for(
    camp: &Camp,
    w: &dyn World,
    p: Pos,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<Option<Stage>, Reason> {
    let Some((_, pit)) =
        pits(camp, p).find(|(_, pit)| pit.contains(p) && [p[0], p[2]] == pit.ladder)
    else {
        return Ok(None);
    };
    let Some(stand) = dig_stand(camp, w, p) else {
        return Ok(None);
    };
    let item = mine_site::supply(camp, w, Want::Ladder, p, cargo, stages, reserved)?;
    let facing = [-pit.out[0], -pit.out[1]];
    Ok(Some(mine_site::set_stage(p, stand, item, Some(facing))))
}

/// Whether `p` is a cell or a fence gap of a quarry.
pub(crate) fn sets(camp: &Camp, p: Pos) -> bool {
    pits(camp, p).any(|(_, pit)| pit.contains(p) || pit.gap(p).is_some())
}

pub(crate) fn stage_set(
    camp: &Camp,
    w: &dyn World,
    p: Pos,
    want: Want,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let found = pits(camp, p).find(|(_, pit)| pit.contains(p) || pit.gap(p).is_some());
    let (Some((_, pit)), Some(stand)) = (found, dig_stand(camp, w, p)) else {
        return Err(Reason::Refused("not a quarry cell".into()));
    };
    let item = mine_site::supply(camp, w, want, p, cargo, stages, reserved)?;
    let facing = match want {
        Want::Ladder => Some([-pit.out[0], -pit.out[1]]),
        Want::Gate => pit.gap(p),
        _ => None,
    };
    stages.push(mine_site::set_stage(p, stand, item, facing));
    Ok(())
}

/// A miner broke `before` at `p`: note an ore found in the pit.
pub(crate) fn dug(camp: &mut Camp, p: Pos, before: &str) {
    if !(super::ores::is_ore_block(before) || super::work::is_ore(before)) {
        return;
    }
    let found = pits(camp, p)
        .find(|(_, pit)| pit.contains(p))
        .map(|(wp, _)| wp.id);
    if let Some(workplace) = found {
        let mut site = mine_site::load(camp, workplace);
        *site.finds.entry(before.to_owned()).or_default() += 1;
        mine_site::store(camp, site);
    }
}
