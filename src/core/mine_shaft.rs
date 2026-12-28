//! #687: the mine building's shaft with a ladder, its levels and their tunnels. The plan is derived
//! from the blocks each pass, so a save in the middle of a tunnel resumes where the blocks stand.
//!
//! Way out: a shaft cell is dug only from the ladder cell over it and gets its ladder in the same
//! trip; nothing under a cell without a ladder is planned.

use super::blueprint;
use super::camp::{BuildOrder, Camp, Workplace, ZoneKind};
use super::jobs::{Job, REACH2, Stage};
use super::mine_hazard::Hazard;
use super::mine_site::{self, SiteState, State, Stop, Want, push_dig, push_set};
use super::{BlockView, Counts, Pos, Reason, ToolKind, World};

/// Blocks between the floors of two levels.
pub const SPACING: i32 = 6;
/// Slices in a tunnel, each three wide and three high.
pub const TUNNEL: i32 = 12;
const FRAME_EVERY: i32 = 4;
const TORCH_EVERY: i32 = 6;
/// No level lies under this height.
pub const LOWEST: i32 = -59;
const MAX_LEVELS: u8 = 5;
const VEINS: usize = 32;
const DUG: usize = 1024;
/// Ticks before a level with nothing to do is looked at again.
const REVISIT: u64 = 6000;

type Dir = [i32; 2];

fn dir_of(name: &str) -> Option<Dir> {
    match name {
        "north" => Some([0, -1]),
        "east" => Some([1, 0]),
        "south" => Some([0, 1]),
        "west" => Some([-1, 0]),
        _ => None,
    }
}

fn right(d: Dir) -> Dir {
    [-d[1], d[0]]
}

fn left(d: Dir) -> Dir {
    [d[1], -d[0]]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaft {
    /// The shaft's x and z.
    pub col: [i32; 2],
    /// Where a miner stands to dig the first cell.
    pub head: i32,
    /// The side the ladder faces; the wall it hangs on is behind it.
    pub facing: Dir,
    pub levels: u8,
}

impl Shaft {
    pub fn at(&self, y: i32) -> Pos {
        [self.col[0], y, self.col[1]]
    }

    pub fn wall(&self, y: i32) -> Pos {
        [
            self.col[0] - self.facing[0],
            y,
            self.col[1] - self.facing[1],
        ]
    }

    /// The height a miner's feet have on `level`, counted from 1.
    pub fn level_y(&self, level: u8) -> i32 {
        self.head - i32::from(level) * SPACING
    }

    /// The three ways out of the shaft that leave the ladder's wall alone.
    pub fn tunnels(&self) -> [Dir; 3] {
        [self.facing, right(self.facing), left(self.facing)]
    }

    pub fn cell(&self, dir: Dir, slice: i32, side: i32, y: i32) -> Pos {
        let across = right(dir);
        [
            self.col[0] + slice * dir[0] + side * across[0],
            y,
            self.col[1] + slice * dir[1] + side * across[1],
        ]
    }

    /// The slice and side of `p` along `dir`.
    fn offset(&self, p: Pos, dir: Dir) -> (i32, i32) {
        let rel = [p[0] - self.col[0], p[2] - self.col[1]];
        let across = right(dir);
        (
            rel[0] * dir[0] + rel[1] * dir[1],
            rel[0] * across[0] + rel[1] * across[1],
        )
    }

    pub fn in_shaft(&self, p: Pos) -> bool {
        [p[0], p[2]] == self.col && p[1] < self.head && p[1] >= self.level_y(self.levels)
    }

    /// The level and tunnel cell stood on to dig `p`, if `p` is in a tunnel.
    fn tunnel_stand(&self, p: Pos) -> Option<Pos> {
        (1..=self.levels).find_map(|level| {
            let y = self.level_y(level);
            if !(y..=y + 2).contains(&p[1]) {
                return None;
            }
            self.tunnels().into_iter().find_map(|dir| {
                let (slice, side) = self.offset(p, dir);
                ((1..=TUNNEL).contains(&slice) && side.abs() <= 1)
                    .then(|| self.cell(dir, slice - 1, 0, y))
            })
        })
    }

    pub fn planned(&self, p: Pos) -> bool {
        self.tunnel_stand(p).is_some()
    }

    /// The cells of one slice, frame posts first and the beam last.
    pub fn slice(&self, level: u8, dir: Dir, slice: i32) -> [(Pos, Want); 9] {
        let y = self.level_y(level);
        let frame = slice % FRAME_EVERY == 0;
        let torch = slice % TORCH_EVERY == 1;
        [
            (-1, 0),
            (-1, 1),
            (-1, 2),
            (1, 0),
            (1, 1),
            (1, 2),
            (0, 2),
            (0, 0),
            (0, 1),
        ]
        .map(|(side, up)| {
            let want = if frame && (side != 0 || up == 2) {
                Want::Support
            } else if torch && side == -1 && up == 0 {
                Want::Torch
            } else {
                Want::Open
            };
            (self.cell(dir, slice, side, y + up), want)
        })
    }
}

fn mines(camp: &Camp) -> impl Iterator<Item = &Workplace> {
    camp.workplaces.iter().filter(|p| p.building_id() == "mine")
}

/// A mine building's own ladder going down into the ground: its lowest cell and the side it faces.
fn own_ladder(bp: &blueprint::Blueprint, origin: Pos, rot: u8) -> Option<(Pos, Dir)> {
    let at = |offset: Pos| {
        let r = blueprint::rotate(offset, rot);
        [origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]]
    };
    bp.parts
        .iter()
        .filter(|q| q.block == "minecraft:ladder" && q.at[1] < 0)
        .filter_map(|q| {
            let turned = blueprint::rotate_props(&q.props, rot);
            let facing = turned
                .iter()
                .find(|(k, _)| k == "facing")
                .and_then(|(_, v)| dir_of(v))?;
            Some((at(q.at), facing))
        })
        .min_by_key(|(p, _)| (p[1], p[0], p[2]))
        .filter(|(p, _)| {
            let under = [p[0], p[1] - 1, p[2]];
            !bp.parts
                .iter()
                .any(|q| q.block != "minecraft:ladder" && at(q.at) == under)
        })
}

/// The column just behind the cells that reach `z` from the hut block, before the turn.
fn behind(origin: Pos, rot: u8, z: i32) -> [i32; 2] {
    let r = blueprint::rotate([0, 0, z - 1], rot);
    [origin[0] + r[0], origin[2] + r[2]]
}

/// The building's rearmost own block; a network terminal set behind it is not the building.
fn rearmost(bp: &blueprint::Blueprint) -> Option<i32> {
    let own = bp.parts.iter().filter(|q| q.block != super::net_hub::TERMINAL_BLOCK);
    own.map(|q| q.at[2]).min()
}

/// Where a mine without a ladder of its own sinks its shaft: behind every tier the built-in hut grows into, so no
/// upgrade covers it (#687). `None` for another building or one with a ladder.
pub fn back_column(bp: &blueprint::Blueprint, origin: Pos, rot: u8) -> Option<[i32; 2]> {
    if bp.building_id().as_deref() != Some("mine") || own_ladder(bp, origin, rot).is_some() {
        return None;
    }
    let own = rearmost(bp)?;
    let grown = if bp.style.is_none() {
        -blueprint::half_width(blueprint::MAX_TIER)
    } else {
        own
    };
    Some(behind(origin, rot, own.min(grown)))
}

/// The cells the site check reads for that shaft beside the building's own: the column down to the first level and
/// the wall its ladders hang on (#686). Empty for any other building.
pub fn shaft_cells(bp: &blueprint::Blueprint, origin: Pos, rot: u8) -> Vec<Pos> {
    let Some([x, z]) = back_column(bp, origin, rot) else {
        return Vec::new();
    };
    let back = blueprint::rotate([0, 0, -1], rot);
    let head = origin[1] + 1;
    (head - SPACING..=head)
        .flat_map(|y| [[x, y, z], [x - back[0], y, z - back[2]]])
        .collect()
}

/// `plot` widened to take in that shaft.
pub fn with_shaft(
    bp: &blueprint::Blueprint,
    origin: Pos,
    rot: u8,
    plot: (Pos, Pos),
) -> (Pos, Pos) {
    back_column(bp, origin, rot).map_or(plot, |[x, z]| {
        super::camp::union(plot, ([x, plot.0[1], z], [x, plot.0[1], z]))
    })
}

/// The newest finished building at `wp`'s hut; a repair's few cells are not one.
fn standing<'a>(camp: &'a Camp, wp: &Workplace) -> Option<&'a BuildOrder> {
    camp.orders
        .iter()
        .rev()
        .find(|o| o.done && !o.ghosts && o.origin == wp.origin)
}

/// Whether a building at `wp`'s hut, standing or ordered, covers the column.
fn covered(camp: &Camp, wp: &Workplace, [x, z]: [i32; 2]) -> bool {
    camp.orders
        .iter()
        .filter(|o| !o.ghosts && o.origin == wp.origin && !o.blueprint.parts.is_empty())
        .any(|o| {
            let (lo, hi) = o.bounds();
            (lo[0]..=hi[0]).contains(&x) && (lo[2]..=hi[2]).contains(&z)
        })
}

/// A mine dug when its shaft sat just behind its own tier stays there until a building covers it. Decided at the
/// first look; `false` while that column is unloaded.
fn settle(camp: &mut Camp, w: &dyn World, wp: &Workplace) -> bool {
    let mut site = mine_site::load(camp, wp.id);
    if site.column.is_some() {
        return true;
    }
    let Some(order) = standing(camp, wp) else {
        return true;
    };
    let bp = &order.blueprint;
    let (Some(lasting), Some(own)) = (
        back_column(bp, order.origin, order.rot),
        rearmost(bp),
    ) else {
        return true;
    };
    let old = behind(order.origin, order.rot, own);
    let mut dug = false;
    if old != lasting {
        for y in wp.origin[1] + 1 - SPACING..=wp.origin[1] {
            match w.block([old[0], y, old[1]]) {
                BlockView::Unloaded => return false,
                view => dug |= view.id() == Some("minecraft:ladder"),
            }
        }
    }
    site.column = Some(if dug { old } else { lasting });
    mine_site::store(camp, site);
    true
}

/// The shaft of the mine building `wp`: under its own ladder where that goes down into the ground, else behind
/// every tier of the building.
pub fn geometry(camp: &Camp, wp: &Workplace) -> Option<Shaft> {
    if wp.building_id() != "mine" {
        return None;
    }
    let order = standing(camp, wp)?;
    let (col, head, facing) = match own_ladder(&order.blueprint, order.origin, order.rot) {
        Some((p, facing)) => ([p[0], p[2]], p[1], facing),
        None => {
            let back = blueprint::rotate([0, 0, -1], order.rot);
            let kept = mine_site::site(camp, wp.id)
                .and_then(|s| s.column)
                .filter(|&c| !covered(camp, wp, c));
            let col = kept.or_else(|| back_column(&order.blueprint, order.origin, order.rot))?;
            (col, wp.origin[1] + 1, [back[0], back[2]])
        }
    };
    let levels = (1..=wp.tier.clamp(1, MAX_LEVELS))
        .take_while(|&l| head - i32::from(l) * SPACING >= LOWEST)
        .count() as u8;
    (levels > 0).then_some(Shaft {
        col,
        head,
        facing,
        levels,
    })
}

fn ore(id: &str) -> bool {
    super::ores::is_ore_block(id) || super::work::is_ore(id)
}

/// Boxes whose air is the colony's own: the mine building and marked mines.
fn boxes(camp: &Camp, wp: &Workplace) -> Vec<(Pos, Pos)> {
    let home = camp
        .orders
        .iter()
        .filter(|o| o.done && o.origin == wp.origin && !o.blueprint.parts.is_empty())
        .map(|o| o.bounds());
    home.chain(
        camp.zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Mine)
            .map(|z| (z.min, z.max)),
    )
    .collect()
}

fn within(boxes: &[(Pos, Pos)], p: Pos) -> bool {
    boxes
        .iter()
        .any(|(lo, hi)| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]))
}

pub(crate) fn plan(camp: &mut Camp, w: &dyn World, board: &mut Vec<Job>) {
    let sites: Vec<Workplace> = mines(camp).cloned().collect();
    let dug: Vec<u32> = camp
        .workplaces
        .iter()
        .filter(|p| mine_site::digs(p.building_id()))
        .map(|p| p.id)
        .collect();
    camp.mine_sites.retain(|s| dug.contains(&s.workplace));
    for wp in sites {
        mine_site::plan_hauls(camp, w, &wp, board);
        if camp.stone_target_met(w) {
            continue;
        }
        if !settle(camp, w, &wp) {
            continue;
        }
        let Some(shaft) = geometry(camp, &wp) else {
            continue;
        };
        let mut site = mine_site::load(camp, wp.id);
        plan_site(camp, w, &wp, &shaft, &mut site, board);
        mine_site::store(camp, site);
    }
}

fn rest(site: &mut SiteState, level: u8) {
    site.resting |= 1 << (level - 1);
}

fn plan_site(
    camp: &mut Camp,
    w: &dyn World,
    wp: &Workplace,
    shaft: &Shaft,
    site: &mut SiteState,
    board: &mut Vec<Job>,
) {
    let now = camp.rt.last_tick.unwrap_or(0);
    if now >= site.revisit {
        site.resting = 0;
        site.revisit = now + REVISIT;
    }
    site.reached.resize(usize::from(shaft.levels), 0);
    let own = boxes(camp, wp);
    if !camp.mining.skip_ores {
        plan_veins(camp, w, wp, shaft, site, &own, board);
    }
    let chosen = (1..=shaft.levels)
        .contains(&site.chosen)
        .then_some(site.chosen);
    let Some(level) =
        chosen.or_else(|| (1..=shaft.levels).find(|l| site.resting & (1 << (l - 1)) == 0))
    else {
        return;
    };
    site.stops.retain(|s| s.0 != level);
    let y = shaft.level_y(level);
    let ceiling = shaft.head - 1;
    let dug = site.dug.clone();
    let column =
        |q: Pos| [q[0], q[2]] == shaft.col && q[1] >= y || dug.contains(&q) || within(&own, q);

    for cy in (y..shaft.head).rev() {
        let p = shaft.at(cy);
        let state = mine_site::state(w, p, Want::Ladder);
        match state {
            State::Unloaded => return,
            State::Done => continue,
            State::Dig | State::Place => {}
        }
        // With open ground on either side the cell at floor height is the way out: nothing hangs there.
        let beside = [p[0] + shaft.facing[0], cy, p[2] + shaft.facing[1]];
        let wall = shaft.wall(cy);
        let on_top = cy >= wp.origin[1];
        let open = |q: Pos| w.block(q) == BlockView::Air;
        if state == State::Place && on_top && (open(beside) || open(wall)) {
            continue;
        }
        if let Some(hazard) = mine_site::fluid_hazard(w, p) {
            site.stop(camp, level, p, Stop::Hazard(hazard));
            return rest(site, level);
        }
        match w.block(wall) {
            BlockView::Unloaded => return,
            // The yard between the hut and the shaft is no cave.
            BlockView::Air if on_top => {}
            BlockView::Air => {
                let hazard = mine_site::fluid_hazard(w, wall).unwrap_or(Hazard::Cave);
                site.stop(camp, level, wall, Stop::Hazard(hazard));
                return rest(site, level);
            }
            BlockView::Block { .. } => {}
        }
        if state == State::Place {
            return push_set(board, p, Want::Ladder);
        }
        if let Some((at, stop)) = mine_site::blocked(camp, w, p, wp.origin, ceiling, &column) {
            site.stop(camp, level, at, stop);
            return rest(site, level);
        }
        return push_dig(w, board, p);
    }

    // A torch stands on a floor; over a hole it is left out.
    let cells = |dir: Dir, slice: i32| {
        shaft.slice(level, dir, slice).map(|(p, want)| {
            let held = want != Want::Torch
                || matches!(w.block([p[0], p[1] - 1, p[2]]), BlockView::Block { .. });
            (p, if held { want } else { Want::Open })
        })
    };
    let mut fronts = [1; 3];
    for (front, dir) in fronts.iter_mut().zip(shaft.tunnels()) {
        while *front <= TUNNEL {
            let mut done = true;
            for (p, want) in cells(dir, *front) {
                match mine_site::state(w, p, want) {
                    State::Unloaded => return,
                    state => done &= state == State::Done && !mine_site::fluid(w, p),
                }
            }
            if !done {
                break;
            }
            *front += 1;
        }
    }
    site.reached[usize::from(level - 1)] = fronts.iter().map(|f| f - 1).sum::<i32>() as u8;
    let ours = |q: Pos| {
        column(q)
            || (y..=y + 2).contains(&q[1])
                && shaft.tunnels().into_iter().zip(fronts).any(|(dir, front)| {
                    let (slice, side) = shaft.offset(q, dir);
                    slice >= 1 && slice <= front.min(TUNNEL) && side.abs() <= 1
                })
    };

    let mut busy = false;
    for (dir, front) in shaft.tunnels().into_iter().zip(fronts) {
        if front > TUNNEL {
            continue;
        }
        let floor = shaft.cell(dir, front, 0, y - 1);
        match w.block(floor) {
            BlockView::Unloaded => continue,
            BlockView::Air => {
                let hazard = mine_site::fluid_hazard(w, floor).unwrap_or(Hazard::Cave);
                site.stop(camp, level, floor, Stop::Hazard(hazard));
                continue;
            }
            BlockView::Block { .. } => {}
        }
        let slice = cells(dir, front);
        if let Some((p, hazard)) = slice
            .iter()
            .find_map(|(p, _)| mine_site::fluid_hazard(w, *p).map(|h| (*p, h)))
        {
            site.stop(camp, level, p, Stop::Hazard(hazard));
            continue;
        }
        let digs: Vec<Pos> = slice
            .iter()
            .filter(|(p, want)| mine_site::state(w, *p, *want) == State::Dig)
            .map(|c| c.0)
            .collect();
        if !digs.is_empty() {
            if let Some((at, stop)) = digs
                .iter()
                .find_map(|&p| mine_site::blocked(camp, w, p, wp.origin, ceiling, &ours))
            {
                site.stop(camp, level, at, stop);
                continue;
            }
            for p in digs {
                push_dig(w, board, p);
            }
            busy = true;
        } else if let Some(&(p, want)) = slice
            .iter()
            .find(|(p, want)| mine_site::state(w, *p, *want) == State::Place)
        {
            if mine_site::barred(camp, w, p, wp.origin) {
                site.stop(camp, level, p, Stop::Built);
                continue;
            }
            push_set(board, p, want);
            busy = true;
        }
    }
    if !busy {
        rest(site, level);
    }
}

/// Whether `item` is a pickaxe that gets something out of `id`.
pub(crate) fn good_pick(w: &dyn World, id: &str, item: &str) -> bool {
    let tier = super::dig_time::break_rule(w, id).drop_tier;
    ToolKind::Pickaxe.matches(item) && tier.is_none_or(|t| super::dig_time::harvests(w, item, id, t))
}

/// Whether some colonist can get a pickaxe that takes `id`.
pub(crate) fn pick_for(camp: &Camp, w: &dyn World, id: &str) -> bool {
    let good = |item: &str| good_pick(w, id, item);
    camp.colonists.iter().any(|c| {
        w.cargo(c.id).keys().any(|k| good(k)) || w.equipment(c.id).values().any(|k| good(k))
    }) || camp.source_where(w, camp.center, good).is_some()
}

/// A floor cell of the mine within reach of the ore at `p`.
fn stand_beside(w: &dyn World, shaft: &Shaft, p: Pos) -> Option<Pos> {
    let mut best: Option<(f64, Pos)> = None;
    for dy in [0, -1, -2] {
        for dx in -2..=2 {
            for dz in -2..=2 {
                let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                let distance = super::dist2(
                    [
                        f64::from(q[0]) + 0.5,
                        f64::from(q[1]),
                        f64::from(q[2]) + 0.5,
                    ],
                    p,
                );
                if distance <= REACH2
                    && best.is_none_or(|(d, _)| distance < d)
                    && shaft.planned(q)
                    && super::camp::standable(w, q)
                {
                    best = Some((distance, q));
                }
            }
        }
    }
    best.map(|(_, q)| q)
}

fn plan_veins(
    camp: &Camp,
    w: &dyn World,
    wp: &Workplace,
    shaft: &Shaft,
    site: &mut SiteState,
    own: &[(Pos, Pos)],
    board: &mut Vec<Job>,
) {
    site.veins.retain(|&p| match w.block(p) {
        BlockView::Unloaded => true,
        BlockView::Air => false,
        BlockView::Block { id, .. } => ore(&id),
    });
    let dug = &site.dug;
    let ours = |q: Pos| {
        [q[0], q[2]] == shaft.col || dug.contains(&q) || within(own, q) || shaft.planned(q)
    };
    for &p in &site.veins {
        let block = w.block(p);
        let Some(id) = block.id() else { continue };
        if stand_beside(w, shaft, p).is_some()
            && pick_for(camp, w, id)
            && mine_site::blocked(camp, w, p, wp.origin, shaft.head - 1, &ours).is_none()
        {
            push_dig(w, board, p);
        }
    }
}

fn shaft_of(camp: &Camp, p: Pos) -> Option<Shaft> {
    mines(camp)
        .filter_map(|wp| geometry(camp, wp))
        .find(|s| s.in_shaft(p) || s.planned(p))
}

/// Where a miner stands to work the mine cell `p`; `None` for any other block.
pub(crate) fn dig_stand(camp: &Camp, w: &dyn World, p: Pos) -> Option<Pos> {
    mines(camp).find_map(|wp| {
        let shaft = geometry(camp, wp)?;
        if shaft.in_shaft(p) {
            let above = [p[0], p[1] + 1, p[2]];
            // The top cell has no ladder over it to hang on: it is worked from the ground beside.
            return Some(if w.block(above).id() == Some("minecraft:ladder") {
                above
            } else {
                [p[0] + shaft.facing[0], p[1] + 1, p[2] + shaft.facing[1]]
            });
        }
        if let Some(stand) = shaft.tunnel_stand(p) {
            return Some(stand);
        }
        mine_site::site(camp, wp.id)
            .filter(|s| s.veins.contains(&p))
            .and_then(|_| stand_beside(w, &shaft, p))
    })
}

/// The ladder that goes up in the same trip as the dig of the shaft cell `p`; its supply stage
/// is added to `stages`, so a mine without ladders is not dug.
pub(crate) fn ladder_for(
    camp: &Camp,
    w: &dyn World,
    p: Pos,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<Option<Stage>, Reason> {
    let (Some(shaft), Some(stand)) = (
        shaft_of(camp, p).filter(|s| s.in_shaft(p)),
        dig_stand(camp, w, p),
    ) else {
        return Ok(None);
    };
    if w.block(shaft.wall(p[1])) == BlockView::Air {
        return Ok(None);
    }
    let item = mine_site::supply(camp, w, Want::Ladder, p, cargo, stages, reserved)?;
    Ok(Some(mine_site::set_stage(
        p,
        stand,
        item,
        Some(shaft.facing),
    )))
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
    let (Some(shaft), Some(stand)) = (shaft_of(camp, p), dig_stand(camp, w, p)) else {
        return Err(Reason::Refused("not a mine cell".into()));
    };
    let item = mine_site::supply(camp, w, want, p, cargo, stages, reserved)?;
    let facing = (want == Want::Ladder).then_some(shaft.facing);
    stages.push(mine_site::set_stage(p, stand, item, facing));
    Ok(())
}

/// Ore seen beside a cell just dug is followed: not the floor, the ladder's wall or a planned cell.
fn beside(shaft: &Shaft, q: Pos) -> bool {
    let above = [q[0], q[1] + 1, q[2]];
    !shaft.in_shaft(q)
        && !shaft.planned(q)
        && !shaft.planned(above)
        && q != shaft.wall(q[1])
        && (1..=shaft.levels).any(|level| {
            let y = shaft.level_y(level);
            (y..=y + 3).contains(&q[1])
                && shaft.tunnels().into_iter().any(|dir| {
                    let (slice, side) = shaft.offset(q, dir);
                    (0..=TUNNEL + 2).contains(&slice) && side.abs() <= 3
                })
        })
}

/// A miner broke `before` at `p`: note the find and the ore next to it.
pub(crate) fn dug(camp: &mut Camp, w: &dyn World, p: Pos, before: &str) {
    let Some((workplace, shaft)) = mines(camp).find_map(|wp| {
        let shaft = geometry(camp, wp)?;
        let known = shaft.in_shaft(p)
            || shaft.planned(p)
            || mine_site::site(camp, wp.id).is_some_and(|s| s.veins.contains(&p));
        known.then_some((wp.id, shaft))
    }) else {
        return;
    };
    let mut site = mine_site::load(camp, workplace);
    if ore(before) {
        *site.finds.entry(before.to_owned()).or_default() += 1;
    }
    if site.veins.contains(&p) {
        site.veins.retain(|&v| v != p);
        // Forgets the oldest: a vein cell nobody remembers looks like a cave to a tunnel beside it.
        if site.dug.len() >= DUG {
            site.dug.remove(0);
        }
        site.dug.push(p);
    }
    for d in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
        [0, 1, 0],
        [0, -1, 0],
    ] {
        let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        if w.block(q).id().is_some_and(ore)
            && beside(&shaft, q)
            && !site.veins.contains(&q)
            && site.veins.len() < VEINS
        {
            site.veins.push(q);
        }
    }
    mine_site::store(camp, site);
}

/// Sets the level the miners work; 0 works them in order.
pub(crate) fn choose_level(camp: &mut Camp, workplace: u32, level: u8) {
    let mut site = mine_site::load(camp, workplace);
    site.chosen = level;
    site.resting = 0;
    mine_site::store(camp, site);
}
