//! RAID2-1 (#889): sapper raids. Their way keeps out of reach of guard towers and turrets, a few breachers dig
//! through what stands in it, and the others cover them. They dig on the raided settlement's own land only, a
//! limited number of blocks per raid (`raid_breach_blocks`).

use super::camp::Camp;
use super::claims::Claim;
use super::construction::{Class, classify};
use super::raids::{self, Active, Point, Role};
use super::{BlockView, Pos, Vec3, Work, World, raid_move};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// How far a guard tower's archers are taken to shoot.
pub const TOWER_REACH: f64 = 28.0;
/// What a block right under a tower costs on top of its length; it falls to [`EDGE`] where the reach ends.
const DANGER: f64 = 8.0;
const EDGE: f64 = 2.0;
/// The route is searched on a grid this wide, this far beyond the straight way.
const GRID: i32 = 4;
const MARGIN: i32 = 48;
/// Grid steps from one waypoint to the next.
const LEG: usize = 4;
/// How far ahead a breacher looks for a wall.
const LOOK: i32 = 12;
/// Breachers never dig what is harder than this (obsidian and the like).
const TOO_HARD: f32 = 25.0;
pub const TOOL: &str = "minecraft:iron_pickaxe";

/// A place that shoots at raiders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gun {
    pub at: Pos,
    pub reach: f64,
}

/// What covers the settlement's ground.
pub fn guns(camp: &Camp) -> Vec<Gun> {
    let towers = camp.workplaces.iter().filter(|w| w.tier > 0 && w.work == Work::Guard).map(|w| Gun { at: w.origin, reach: TOWER_REACH });
    towers.chain(camp.live_turrets().map(|t| Gun { at: t.pos, reach: t.kind.gun().range })).collect()
}

/// What passing a block at `p` costs: 1 out of every gun's reach.
pub fn danger(guns: &[Gun], p: Pos) -> f64 {
    let under = |g: &Gun| {
        let d = f64::from(g.at[0] - p[0]).hypot(f64::from(g.at[2] - p[2]));
        if d < g.reach { EDGE + (DANGER - EDGE) * (1.0 - d / g.reach) } else { 0.0 }
    };
    1.0 + guns.iter().map(under).sum::<f64>()
}

/// The cheapest way from `from` to `to` that never enters a `closed` place, as points about 16 blocks apart;
/// walls do not count, they are dug through. Empty when there is none.
pub fn route(from: Pos, to: Pos, guns: &[Gun], closed: impl Fn(Pos) -> bool) -> Vec<Pos> {
    let cell = |p: Pos| [p[0].div_euclid(GRID), p[2].div_euclid(GRID)];
    let at = |c: [i32; 2]| [c[0] * GRID + GRID / 2, from[1], c[1] * GRID + GRID / 2];
    let (start, end) = (cell(from), cell(to));
    let wide = MARGIN / GRID;
    let inside = |c: [i32; 2]| (0..2).all(|i| (start[i].min(end[i]) - wide..=start[i].max(end[i]) + wide).contains(&c[i]));
    let mut best: HashMap<[i32; 2], (u64, [i32; 2])> = HashMap::from([(start, (0, start))]);
    let mut open = BinaryHeap::from([Reverse((0u64, start))]);
    while let Some(Reverse((spent, c))) = open.pop() {
        if c == end {
            break;
        }
        if spent > best[&c].0 {
            continue;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = [c[0] + dx, c[1] + dz];
            if !inside(n) || (n != end && closed(at(n))) {
                continue;
            }
            let length = f64::from(dx * dx + dz * dz).sqrt();
            let cost = spent + (length * danger(guns, at(n)) * 100.0) as u64;
            if best.get(&n).is_none_or(|b| cost < b.0) {
                best.insert(n, (cost, c));
                open.push(Reverse((cost, n)));
            }
        }
    }
    if start == end || !best.contains_key(&end) {
        return Vec::new();
    }
    let mut way = vec![end];
    while let Some(&last) = way.last().filter(|c| **c != start) {
        way.push(best[&last].1);
    }
    way.reverse();
    let mut out: Vec<Pos> = way.iter().skip(LEG).step_by(LEG).filter(|c| **c != end).map(|&c| at(c)).collect();
    out.push(to);
    out
}

/// The sappers' waypoints from `spawn` to the town hall, or to the nearest building without one.
pub(super) fn waypoints(camp: &Camp, w: &dyn World, spawn: Pos) -> Vec<Pos> {
    let own = camp.hall.unwrap_or(camp.center);
    let nearest = || raids::buildings(camp).iter().map(|s| s.at).min_by_key(|&p| super::manhattan(p, spawn));
    let to = camp.hall.or_else(nearest).unwrap_or(own);
    let way = route(spawn, to, &guns(camp), |p| w.foreign_claim(p, own));
    let n = way.len() as i32;
    let rise = |i: i32| spawn[1] + (to[1] - spawn[1]) * i / n;
    (1..).zip(way).filter_map(|(i, p)| raids::floor_near(w, [p[0], rise(i), p[2]], 2, 16)).collect()
}

/// Who digs at a point: its first few common melee raiders, those `busy` left out. When one falls the next takes over.
pub(super) fn breachers(point: &Point, busy: impl Fn(u128) -> bool) -> Vec<u128> {
    let digs = |m: &&raids::Member| !m.elite && matches!(raids::member(&m.kind), Some((_, Role::Melee))) && !busy(m.uuid);
    point.members.iter().filter(digs).take((point.members.len() / 8 + 1).min(3)).map(|m| m.uuid).collect()
}

/// A wall in the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    /// Where to stand before it.
    pub stand: Pos,
    pub wall: Vec<Pos>,
}

fn blocked(w: &dyn World, p: Pos) -> bool {
    let BlockView::Block { id, .. } = w.block(p) else { return false };
    if w.filth_at(p).is_some() {
        return false;
    }
    let gate = id.ends_with("_door") || id.ends_with("_fence_gate");
    if gate { w.property(p, "open").as_deref() != Some("true") } else { classify(&id) != Class::NonSolid }
}

fn too_tall(w: &dyn World, p: Pos) -> bool {
    w.block(p).id().is_some_and(|id| ["_fence", "_wall", "_fence_gate", "_door"].iter().any(|end| id.ends_with(end)))
}

/// The first wall on the straight way from `at` to `to`, following the ground over single steps.
pub(super) fn front(w: &dyn World, at: Vec3, to: Pos) -> Option<Front> {
    let mut here = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let (dx, dz) = (to[0] - here[0], to[2] - here[2]);
    let (nx, nz) = (dx.abs(), dz.abs());
    let (mut ix, mut iz) = (0, 0);
    for _ in 0..LOOK.min(nx + nz) {
        let along_x = iz == nz || (ix < nx && i64::from(2 * ix + 1) * i64::from(nz) <= i64::from(2 * iz + 1) * i64::from(nx));
        let mut next = here;
        if along_x {
            ix += 1;
            next[0] += dx.signum();
        } else {
            iz += 1;
            next[2] += dz.signum();
        }
        let up = |p: Pos, n: i32| [p[0], p[1] + n, p[2]];
        if w.block(next) == BlockView::Unloaded {
            return None;
        }
        let (feet, head) = (blocked(w, next), blocked(w, up(next, 1)));
        if feet && !head && !too_tall(w, next) && !blocked(w, up(next, 2)) && !blocked(w, up(here, 2)) {
            next = up(next, 1);
        } else if feet || head {
            let wall = [(head, up(next, 1)), (feet, next)].into_iter().filter(|c| c.0).map(|c| c.1).collect();
            return Some(Front { stand: here, wall });
        } else {
            let drop = (1..=4).find(|&n| blocked(w, up(next, -n)))?;
            next = up(next, 1 - drop);
        }
        here = next;
    }
    None
}

/// Whether breachers may dig `p` away: on the raided settlement's land, and nothing raiders spare.
pub(super) fn may_dig(camp: &Camp, w: &dyn World, raid: &Active, p: Pos) -> bool {
    Claim::of(camp).holds(p) && w.hardness(p).is_some_and(|h| h <= TOO_HARD) && raid_move::breakable(camp, w, raid, p)
}

/// Ticks a breacher needs for `wall`: two to ten seconds a block.
pub(super) fn dig_ticks(w: &dyn World, wall: &[Pos]) -> u64 {
    wall.iter().map(|&p| ((w.hardness(p).unwrap_or(0.0) * 40.0) as u64).clamp(40, 200)).sum()
}
