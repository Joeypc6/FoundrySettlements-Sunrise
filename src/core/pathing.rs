//! Colonist path search over block collision shapes, and the follower that feeds the game's navigation.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

use super::areas::Cells;
use super::roads::MIN_PATH_COST;
use super::{Pos, Vec3};

/// What a step onto the cell costs, open ground being 1; never below [`MIN_PATH_COST`].
pub type RoadCost<'a> = &'a dyn Fn(Pos) -> f32;

/// A colonist's body: a column this far into the cell from each side, this tall.
const BODY: [f64; 2] = [0.2, 0.8];
const HEIGHT: f64 = 1.95;
/// The highest rise walked without a jump, the highest jumped, and the longest drop taken.
const STEP: f64 = 0.6;
const JUMP: f64 = 1.125;
const FALL: f64 = 3.0;
const EPS: f64 = 1e-4;
/// Added to a step that touches a live bare wire: a long detour is taken first, but it is never a wall.
const LIVE_COST: f32 = 16.0;
/// Cells expanded before a search settles for the closest node it saw.
pub(super) const MAX_VISITED: usize = 2000;
/// Ticks between two searches for the same goal, and after one that found nothing.
const REPLAN_TICKS: u64 = 20;
const RETRY_TICKS: u64 = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Plain,
    /// A door a colonist opens by hand.
    Door,
    /// A trapdoor it opens when it caps a ladder.
    Hatch,
    /// A shut iron door with a lever or button in reach: passable once the colonist works it.
    Iron,
    Climb,
    Water,
    Danger,
    /// A bare wire carrying power.
    Live,
    /// A fence gate: unlike a door, a handler leads animals through it.
    Gate,
}

/// One block as a walker meets it.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    pub kind: Kind,
    /// Lowest and highest collision over the cell's middle, block-local (a fence reaches 1.5).
    pub solid: Option<(f64, f64)>,
    /// A door, gate or hatch that is shut now.
    pub shut: bool,
}

impl Cell {
    pub const AIR: Cell = Cell { kind: Kind::Plain, solid: None, shut: false };
    pub const UNKNOWN: Cell = Cell { kind: Kind::Danger, solid: None, shut: false };
    /// A shut iron door the colonist can open from a control nearby.
    pub const CONTROLLED_IRON_DOOR: Cell = Cell { kind: Kind::Iron, solid: None, shut: true };

    /// The cell of block `id` with collision `boxes` (`[min x, y, z, max x, y, z]`).
    pub fn of(id: &str, open: bool, boxes: &[[f64; 6]]) -> Cell {
        let name = id.split_once(':').map_or(id, |(_, n)| n);
        let solid = boxes
            .iter()
            .filter(|b| b[0] < BODY[1] && b[3] > BODY[0] && b[2] < BODY[1] && b[5] > BODY[0])
            .map(|b| (b[1], b[4]))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        let cell = |kind, solid, shut| Cell { kind, solid, shut };
        match name {
            "lava" | "event_lava" | "fire" | "soul_fire" | "cactus" | "magma_block" | "sweet_berry_bush" | "campfire" | "soul_campfire" | "wither_rose" | "powder_snow" => cell(Kind::Danger, solid, false),
            "water" | "bubble_column" => cell(Kind::Water, None, false),
            "ladder" | "vine" | "scaffolding" | "weeping_vines" | "weeping_vines_plant" | "twisting_vines" | "twisting_vines_plant" | "cave_vines" | "cave_vines_plant" => cell(Kind::Climb, None, false),
            // Iron answers to redstone only: shut, it is a wall.
            "iron_door" if !open => cell(Kind::Plain, Some((0.0, 1.0)), false),
            "iron_door" => cell(Kind::Plain, solid, false),
            "iron_trapdoor" if open => cell(Kind::Hatch, solid, false),
            "iron_trapdoor" => cell(Kind::Plain, solid, false),
            n if n.ends_with("_trapdoor") => cell(Kind::Hatch, solid, !open),
            n if n.ends_with("_fence_gate") => cell(Kind::Gate, None, !open),
            n if n.ends_with("_door") => cell(Kind::Door, None, !open),
            _ => cell(Kind::Plain, solid, false),
        }
    }
}

/// How far a walker may fall unhurt.
const SAFE_FALL: i32 = 3;

/// Whether a side of the cell `feet` is a drop to crouch beside: a fall past [`SAFE_FALL`], or into
/// lava, fire or deep water. A wall or fence closes the side, and what is not loaded is no drop.
pub fn drop_beside(read: &dyn Fn(Pos) -> Cell, loaded: &dyn Fn(Pos) -> bool, [x, y, z]: Pos) -> bool {
    [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]].into_iter().any(|[x, z]| {
        if !loaded([x, y, z]) || read([x, y, z]).solid.is_some() {
            return false;
        }
        for below in 1..=SAFE_FALL + 1 {
            let p = [x, y - below, z];
            if !loaded(p) {
                return false;
            }
            let cell = read(p);
            match cell.kind {
                Kind::Danger => return true,
                Kind::Water => return read([x, y - below - 1, z]).kind == Kind::Water,
                _ if cell.solid.is_some() => return false,
                _ => {}
            }
        }
        true
    })
}

/// A found path: the cells to walk, start first; `complete` when it ends at the goal.
#[derive(Clone, PartialEq, Debug)]
pub struct Path {
    pub nodes: Vec<Pos>,
    pub complete: bool,
}

/// Abilities used when choosing a new route; emergency water recovery is separate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Traversal {
    pub swim: bool,
    pub climb: bool,
}

impl Default for Traversal {
    fn default() -> Self {
        Self { swim: true, climb: true }
    }
}

struct Grid<'a> {
    read: &'a dyn Fn(Pos) -> Cell,
    cells: HashMap<Pos, Cell>,
    read_limit: usize,
    exhausted: bool,
}

fn up([x, y, z]: Pos, by: i32) -> Pos {
    [x, y + by, z]
}

impl<'a> Grid<'a> {
    fn new(read: &'a dyn Fn(Pos) -> Cell) -> Self {
        Grid { read, cells: HashMap::new(), read_limit: usize::MAX, exhausted: false }
    }

    fn cell(&mut self, p: Pos) -> Cell {
        if self.cells.len() >= self.read_limit {
            if let Some(&cached) = self.cells.get(&p) { return cached; }
            self.exhausted = true;
            return Cell::UNKNOWN;
        }
        let read = self.read;
        *self.cells.entry(p).or_insert_with(|| read(p))
    }

    /// A ladder cell, or the trapdoor that caps one.
    fn climbable(&mut self, p: Pos) -> bool {
        match self.cell(p).kind {
            Kind::Climb => true,
            Kind::Hatch | Kind::Iron => self.cell(up(p, -1)).kind == Kind::Climb,
            _ => false,
        }
    }

    fn solid(&mut self, p: Pos) -> Option<(f64, f64)> {
        if self.climbable(p) { None } else { self.cell(p).solid }
    }

    /// Whether the body's column at `x`, `z` is free between the heights `from` and `to`.
    fn clear(&mut self, x: i32, z: i32, from: f64, to: f64) -> bool {
        (from.floor() as i32 - 1..=(to - EPS).floor() as i32).all(|y| {
            self.solid([x, y, z]).is_none_or(|(lo, hi)| f64::from(y) + hi <= from + EPS || f64::from(y) + lo >= to - EPS)
        })
    }

    /// The floor under a colonist whose cell is `p` (the cell is `floor(feet + 0.5)`), if any.
    fn floor(&mut self, p: Pos) -> Option<f64> {
        let y = f64::from(p[1]);
        match self.solid(p) {
            Some((_, hi)) if hi >= 0.5 => None,
            Some((_, hi)) => Some(y + hi),
            None => match self.solid(up(p, -1)) {
                Some((_, hi)) if (0.5..1.5).contains(&hi) => Some(y - 1.0 + hi),
                _ => None,
            },
        }
    }

    /// Feet height of a colonist standing, climbing or wading in `p`; `None` where it cannot be.
    fn feet(&mut self, p: Pos) -> Option<f64> {
        let (own, below) = (self.cell(p), self.cell(up(p, -1)));
        if own.kind == Kind::Danger || below.kind == Kind::Danger {
            return None;
        }
        if self.solid(p).is_some_and(|(_, hi)| hi >= 0.5) {
            return None;
        }
        let feet = self.floor(p).or_else(|| {
            let hold = self.climbable(p) || self.climbable(up(p, -1)) || own.kind == Kind::Water && self.cell(up(p, 1)).kind != Kind::Water;
            hold.then_some(f64::from(p[1]))
        })?;
        self.clear(p[0], p[2], feet, feet + HEIGHT).then_some(feet)
    }

    /// Where one step toward `x`, `z` from a node with feet `from` lands.
    fn step(&mut self, a: Pos, from: f64, x: i32, z: i32) -> Option<(Pos, f64)> {
        // A swimmer is not hung by its hands: it may climb out onto a bank.
        let hung = self.floor(a).is_none() && self.cell(a).kind != Kind::Water;
        for y in (a[1] - 3..=a[1] + 1).rev() {
            let p = [x, y, z];
            let Some(to) = self.feet(p) else { continue };
            let rise = to - from;
            if rise > JUMP + EPS {
                continue;
            }
            // Climb vertically off a ladder before stepping sideways so any capping trapdoor is entered and opened.
            if hung && rise > STEP {
                continue;
            }
            if rise < -FALL - EPS {
                return None;
            }
            if rise > STEP && !self.clear(a[0], a[2], from, to + HEIGHT) {
                continue;
            }
            if rise < -EPS && !self.clear(x, z, to, from + HEIGHT) {
                continue;
            }
            return Some((p, to));
        }
        None
    }

    fn neighbours(&mut self, a: Pos, out: &mut Vec<(Pos, f32)>, traversal: Traversal) {
        out.clear();
        let Some(from) = self.feet(a) else { return };
        let mut flat = [false; 4];
        const DIRS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
        let from_hatch = matches!(self.cell(a).kind, Kind::Hatch | Kind::Iron) && self.climbable(a);
        for (i, d) in DIRS.iter().enumerate() {
            let Some((p, to)) = self.step(a, from, a[0] + d[0], a[2] + d[1]) else { continue };
            let cell = self.cell(p);
            if self.floor(p).is_none() && ((cell.kind == Kind::Water && !traversal.swim) || (cell.kind != Kind::Water && !traversal.climb)) {
                continue;
            }
            flat[i] = (to - from).abs() < EPS && cell.kind == Kind::Plain;
            let rise = (to - from) as f32;
            let mut cost = 1.0 + 0.5 * rise.abs();
            if rise < -1.0 {
                cost += 2.0;
            }
            // Prefer climbing over a ladder's trapdoor rather than walking sideways into its open vertical leaf.
            if from_hatch || (matches!(cell.kind, Kind::Hatch | Kind::Iron) && self.climbable(p)) {
                cost += 3.0;
            }
            cost += match cell.kind {
                Kind::Water => 8.0,
                Kind::Door | Kind::Gate => 1.0,
                Kind::Iron => 4.0,
                _ => 0.0,
            };
            out.push((p, cost));
        }
        // Diagonals on level ground only, with both sides open so no corner is clipped.
        for i in 0..4 {
            let j = (i + 1) % 4;
            if flat[i] && flat[j] {
                let p = [a[0] + DIRS[i][0] + DIRS[j][0], a[1], a[2] + DIRS[i][1] + DIRS[j][1]];
                if self.cell(p).kind == Kind::Plain && self.feet(p).is_some_and(|to| (to - from).abs() < EPS) {
                    out.push((p, std::f32::consts::SQRT_2));
                }
            }
        }
        if traversal.climb && self.climbable(a) {
            let p = up(a, 1);
            if self.feet(p).is_some() && self.clear(a[0], a[2], from, from + 1.0 + HEIGHT) {
                out.push((p, 1.2));
            }
        }
        if traversal.climb && self.climbable(up(a, -1)) && self.feet(up(a, -1)).is_some() {
            out.push((up(a, -1), 1.2));
        }
        // A colonist on a wire stands in the cell above it.
        for (p, cost) in out.iter_mut() {
            if self.cell(*p).kind == Kind::Live || self.cell(up(*p, -1)).kind == Kind::Live {
                *cost += LIVE_COST;
            }
        }
    }

    /// The cell a colonist at `at` starts from, looking under the edges of its box too.
    fn start(&mut self, at: Vec3) -> Option<Pos> {
        let y = (at[1] + 0.5).floor() as i32;
        let mut columns = vec![[at[0].floor() as i32, at[2].floor() as i32]];
        for (dx, dz) in [(-0.3, -0.3), (-0.3, 0.3), (0.3, -0.3), (0.3, 0.3)] {
            columns.push([(at[0] + dx).floor() as i32, (at[2] + dz).floor() as i32]);
        }
        [0, -1, 1].iter().flat_map(|dy| columns.iter().map(move |c| [c[0], y + dy, c[1]])).find(|p| self.feet(*p).is_some())
    }
}

fn estimate(a: Pos, b: Pos) -> f32 {
    let (dx, dz) = ((a[0] - b[0]).abs() as f32, (a[2] - b[2]).abs() as f32);
    dx.max(dz) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dz) + 0.5 * (a[1] - b[1]).abs() as f32
}

/// Beside, on or just over the goal.
fn near(p: Pos, goal: Pos) -> bool {
    (p[0] - goal[0]).abs() + (p[2] - goal[2]).abs() <= 1 && (p[1] - goal[1]).abs() <= 1
}

/// A* from the colonist at `at` to `goal`; `None` when no way leads there.
pub fn find(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos) -> Option<Path> {
    find_with_traversal(read, at, goal, Traversal::default())
}

pub fn find_with_traversal(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> Option<Path> {
    search(read, at, goal, traversal).0
}

/// [`find_with_traversal`] preferring roads; the plain search answers when the weighted one runs out of nodes.
pub fn find_on_roads(read: &dyn Fn(Pos) -> Cell, road: Option<RoadCost>, at: Vec3, goal: Pos, traversal: Traversal) -> Option<Path> {
    let Some(road) = road else { return find_with_traversal(read, at, goal, traversal) };
    let weighted = search_weighted(read, Some(road), None, at, goal, traversal).0;
    if weighted.as_ref().is_some_and(|p| p.complete) {
        return weighted;
    }
    match find_with_traversal(read, at, goal, traversal) {
        Some(plain) if plain.complete || weighted.is_none() => Some(plain),
        _ => weighted,
    }
}

/// A whole way that never leaves `cells`, when both ends lie in them.
pub fn find_within(read: &dyn Fn(Pos) -> Cell, road: Option<RoadCost>, cells: &Cells, at: Vec3, goal: Pos, traversal: Traversal) -> Option<Path> {
    if !cells.contains(goal) || !start_cell(read, at).is_some_and(|p| cells.contains(p)) {
        return None;
    }
    search_weighted(read, road, Some(cells), at, goal, traversal).0.filter(|p| p.complete)
}

/// A bounded search can run out of nodes even when no step got closer to the goal.
pub(super) fn search(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> (Option<Path>, bool) {
    search_weighted(read, None, None, at, goal, traversal)
}

fn search_weighted(read: &dyn Fn(Pos) -> Cell, road: Option<RoadCost>, within: Option<&Cells>, at: Vec3, goal: Pos, traversal: Traversal) -> (Option<Path>, bool) {
    // Scaled by the cheapest road step, the heuristic never overestimates.
    let scale = if road.is_some() { MIN_PATH_COST } else { 1.0 };
    let mut costs: HashMap<Pos, f32> = HashMap::new();
    // Keep partial paths available to walking even when a strict check needs a complete one.
    let mut grid = Grid::new(read);
    let Some(start) = grid.start(at) else { return (None, false) };
    let exact = grid.feet(goal).is_some();
    let key = |f: f32| (f * 1000.0) as i64;
    let mut best: HashMap<Pos, (f32, Pos)> = HashMap::from([(start, (0.0, start))]);
    let mut open = BinaryHeap::from([Reverse((key(scale * estimate(start, goal)), 0i64, start))]);
    let (mut beside, mut closest) = (None, start);
    let mut next = Vec::new();
    let mut visited = 0;
    let mut found = None;
    while let Some(Reverse((_, pushed, p))) = open.pop() {
        let g = best[&p].0;
        if key(g) < -pushed {
            continue;
        }
        if p == goal || !exact && near(p, goal) {
            found = Some(p);
            break;
        }
        if beside.is_none() && near(p, goal) {
            beside = Some(p);
        }
        if estimate(p, goal) < estimate(closest, goal) {
            closest = p;
        }
        visited += 1;
        if visited >= MAX_VISITED {
            break;
        }
        grid.neighbours(p, &mut next, traversal);
        for &(q, c) in &next {
            if within.is_some_and(|cells| !cells.contains(q)) {
                continue;
            }
            let factor = road.map_or(1.0, |road| *costs.entry(q).or_insert_with(|| road(q).clamp(MIN_PATH_COST, 1.0)));
            let g = g + c * factor;
            if best.get(&q).is_none_or(|(old, _)| g < *old) {
                best.insert(q, (g, p));
                open.push(Reverse((key(g + scale * estimate(q, goal)), -key(g), q)));
            }
        }
    }
    let (end, complete) = match found.or(beside) {
        Some(p) => (p, true),
        // A goal too far for one search: walk the best part of the way and search again.
        None if visited >= MAX_VISITED && closest != start => (closest, false),
        None => return (None, visited >= MAX_VISITED),
    };
    let mut nodes = vec![end];
    let mut p = end;
    while p != start {
        p = best[&p].1;
        nodes.push(p);
    }
    nodes.reverse();
    (Some(Path { nodes, complete }), !complete)
}

const PICKUP_RANGE2: f64 = 9.0;
/// 2.1 blocks: every corner of the 1x1 cell stays within 2.1 + 0.71 < 3.0 of the item.
const SAFE_PICKUP_RANGE2: f64 = 4.41;
/// More than the worst detour plus heuristic slack (1.5 + 2.1 + 3.0), so open ground always reaches the safe core first.
const RIM_PICKUP_PENALTY: f32 = 8.0;

/// Whether no wall, floor, fence or shut door lies between the hand of a colonist at `at` and the item.
pub(super) fn clear_reach(read: &dyn Fn(Pos) -> Cell, at: Vec3, loose: Vec3) -> bool {
    let (from, to) = ([at[0], at[1] + 0.5, at[2]], [loose[0], loose[1] + 0.125, loose[2]]);
    (0..=32).all(|i| {
        let t = f64::from(i) / 32.0;
        let p: Vec3 = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
        let [x, y, z] = p.map(|v| v.floor() as i32);
        // The block below counts too: a fence stands half a block into the cell above.
        [y - 1, y].iter().all(|&y| {
            let c = read([x, y, z]);
            !(matches!(c.kind, Kind::Door | Kind::Gate | Kind::Iron) && c.shut) &&c.solid.is_none_or(|(lo, hi)| p[1] < f64::from(y) + lo || p[1] >= f64::from(y) + hi)
        })
    })
}

fn pickup_dist2(grid: &mut Grid<'_>, p: Pos, loose: Vec3) -> Option<f64> {
    grid.feet(p).map(|y| {
        (loose[0] - f64::from(p[0]) - 0.5).powi(2) + (loose[1] - y).powi(2)
            + (loose[2] - f64::from(p[2]) - 0.5).powi(2)
    })
}

fn in_pickup_range(grid: &mut Grid<'_>, p: Pos, loose: Vec3) -> bool {
    pickup_dist2(grid, p, loose).is_some_and(|d2| d2 <= PICKUP_RANGE2)
}

pub(super) fn pickup_still_in_range(read: &dyn Fn(Pos) -> Cell, stand: Pos, loose: Vec3) -> bool {
    in_pickup_range(&mut Grid::new(read), stand, loose)
}

/// Search both legs together. Each cell has one cost before and one after pickup.
/// A dead end below the stack need not rule out a longer walk to a safe ledge.
/// The flag distinguishes incomplete searches from exhausted walkable regions.
pub(super) fn pickup_spot(read: &dyn Fn(Pos) -> Cell, at: Vec3, loose: Vec3, dest: Pos, traversal: Traversal) -> (Option<Pos>, bool) {
    let mut grid = Grid::new(read);
    let Some(start) = grid.start(at) else { return (None, true) };
    let goal = super::camp::block_of(loose);
    let key = |f: f32| (f * 1000.0) as i64;
    let mut open = BinaryHeap::from([Reverse((0i64, 0i64, start, None::<Pos>))]);
    let mut best = [HashMap::from([(start, 0.0f32)]), HashMap::new()];
    let mut next = Vec::new();
    let mut left = [MAX_VISITED; 2];
    while let Some(Reverse((_, pushed, p, stand))) = open.pop() {
        let leg = usize::from(stand.is_some());
        let g = best[leg][&p];
        if key(g) < -pushed || left[leg] == 0 { continue; }
        left[leg] -= 1;
        if stand.is_some() && near(p, dest) { return (stand, false); }
        if stand.is_none() {
            if let Some(d2) = pickup_dist2(&mut grid, p, loose).filter(|&d2| d2 <= PICKUP_RANGE2) {
                let g1 = g + if d2 <= SAFE_PICKUP_RANGE2 { 0.0 } else { RIM_PICKUP_PENALTY };
                if best[1].get(&p).is_none_or(|old| g1 < *old) {
                    best[1].insert(p, g1);
                    open.push(Reverse((key(g1 + estimate(p, dest)), -key(g1), p, Some(p))));
                }
            }
        }
        grid.neighbours(p, &mut next, traversal);
        for &(q, cost) in &next {
            let g = g + cost;
            if best[leg].get(&q).is_none_or(|old| g < *old) {
                let remaining = if stand.is_some() { estimate(q, dest) } else {
                    estimate(q, goal) + estimate(goal, dest)
                };
                best[leg].insert(q, g);
                open.push(Reverse((key(g + remaining), -key(g), q, stand)));
            }
        }
    }
    (None, left.contains(&0) || grid.cells.values().any(|c| *c == Cell::UNKNOWN))
}

/// The cell a colonist at `at` stands or hangs in, if it can stand anywhere there.
pub fn start_cell(read: &dyn Fn(Pos) -> Cell, at: Vec3) -> Option<Pos> {
    Grid::new(read).start(at)
}

/// The cells a colonist at `at` can walk to, up to `limit` of them (empty when it cannot stand).
pub fn reachable(read: &dyn Fn(Pos) -> Cell, at: Vec3, limit: usize) -> Vec<Pos> {
    reachable_with_traversal(read, at, limit, Traversal::default())
}

pub(super) fn reachable_with_traversal(read: &dyn Fn(Pos) -> Cell, at: Vec3, limit: usize, traversal: Traversal) -> Vec<Pos> {
    let mut grid = Grid::new(read);
    let Some(start) = grid.start(at) else { return Vec::new() };
    let mut seen = HashMap::from([(start, ())]);
    let mut order = vec![start];
    let mut next = Vec::new();
    let mut i = 0;
    while i < order.len() && order.len() < limit {
        grid.neighbours(order[i], &mut next, traversal);
        for &(q, _) in &next {
            if seen.insert(q, ()).is_none() {
                order.push(q);
            }
        }
        i += 1;
    }
    order.truncate(limit);
    order
}

/// Find the nearest reachable dry, supported cell using the walking grid.
pub fn bank(read: &dyn Fn(Pos) -> Cell, at: Vec3) -> Option<Pos> {
    let mut grid = Grid::new(read);
    let start = grid.start(at)?;
    let mut open = BinaryHeap::from([Reverse((0i64, start))]);
    let mut best = HashMap::from([(start, 0i64)]);
    let mut next = Vec::new();
    let mut visited = 0;
    while let Some(Reverse((cost, p))) = open.pop() {
        if best[&p] != cost { continue; }
        if p != start && grid.cell(p).kind != Kind::Water && grid.floor(p).is_some() {
            return Some(p);
        }
        visited += 1;
        if visited >= MAX_VISITED { break; }
        grid.neighbours(p, &mut next, Traversal::default());
        for &(q, step) in &next {
            if (0..3).any(|i| (q[i] - start[i]).abs() > 16) { continue; }
            let new_cost = cost + (step * 1000.0) as i64;
            if best.get(&q).is_none_or(|old| new_cost < *old) {
                best.insert(q, new_cost);
                open.push(Reverse((new_cost, q)));
            }
        }
    }
    None
}

/// Cell reads shared by the reachability checks of one tick (#674).
pub struct Probe<'a>(Grid<'a>);

impl<'a> Probe<'a> {
    pub fn new(read: &'a dyn Fn(Pos) -> Cell) -> Self {
        Probe(Grid::new(read))
    }

    /// Whether a colonist can stand with its feet in `p`.
    pub fn standing(&mut self, p: Pos) -> bool {
        self.0.feet(p).is_some()
    }

    /// The cell a colonist at `at` walks from.
    pub fn start(&mut self, at: Vec3) -> Option<Pos> {
        self.0.start(at)
    }

    /// Every standing cell joined to `seeds` by walking, until `cap` cells are known; `None` when the area is larger.
    pub fn region(&mut self, seeds: &[Pos], cap: usize, traversal: Traversal) -> Option<std::collections::HashSet<Pos>> {
        let mut seen: std::collections::HashSet<Pos> = seeds.iter().copied().collect();
        let mut queue: std::collections::VecDeque<Pos> = seeds.iter().copied().collect();
        let mut next = Vec::new();
        while let Some(p) = queue.pop_front() {
            self.0.neighbours(p, &mut next, traversal);
            for &(q, _) in &next {
                if seen.insert(q) {
                    if seen.len() > cap {
                        return None;
                    }
                    queue.push_back(q);
                }
            }
        }
        Some(seen)
    }

    /// Cells read so far, a measure of the work done.
    pub fn reads(&self) -> usize {
        self.0.cells.len()
    }

    /// Limit only new cell reads. An incomplete scan cannot be used as evidence
    /// of a wall. The synthetic unknowns never enter this probe's shared cache.
    pub(super) fn with_read_budget<T>(&mut self, extra: usize, f: impl FnOnce(&mut Self) -> T) -> Option<T> {
        self.0.read_limit = self.reads() + extra;
        let result = f(self);
        self.0.read_limit = usize::MAX;
        (!std::mem::take(&mut self.0.exhausted)).then_some(result)
    }

    /// Whether a complete path leads from `at` to `goal`.
    pub fn walkable(&mut self, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
        if self.0.exhausted { return false; }
        let read = self.0.read;
        find_with_traversal(read, at, goal, traversal).is_some_and(|path| path.complete)
    }
}

/// What the game should do with the colonist this tick.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// Hand these cells to the navigation, every tick: a block change or the brain may swap its path.
    Follow(Vec<Pos>),
    /// Move by this velocity (ladders, which the navigation cannot climb).
    Climb(Vec3),
    /// No path of its own: leave it to the game's walking.
    Vanilla,
    /// No permitted route exists; prevent unrestricted navigation from taking over.
    Blocked,
}

/// One colonist's walk toward one goal.
#[derive(Clone, Debug, Default)]
pub struct Walker {
    traversal: Traversal,
    goal: Option<Pos>,
    nodes: Vec<Pos>,
    /// Feet height at each node.
    feet: Vec<f64>,
    /// Whether each node is held by hand (a ladder, or the air over one) rather than a floor.
    hung: Vec<bool>,
    complete: bool,
    next: usize,
    best_left: usize,
    progressed: u64,
    planned: Option<u64>,
    opened: Vec<Pos>,
    /// Whether the last plan preferred roads.
    on_roads: bool,
    /// Shut iron doors just ahead, for the engine to open with their controls.
    knocks: Vec<Pos>,
    /// The walker's allowed area: a way inside it is taken before any other.
    bounds: Option<Arc<Cells>>,
}

impl Walker {
    /// When the colonist last got further along its path than ever before for this goal.
    pub fn progressed(&self) -> Option<u64> {
        (!self.nodes.is_empty()).then_some(self.progressed)
    }

    /// Where the path ends, when it reaches the goal.
    pub fn end(&self) -> Option<Vec3> {
        let (p, y) = (self.nodes.last()?, *self.feet.last()?);
        self.complete.then(|| [f64::from(p[0]) + 0.5, y, f64::from(p[2]) + 0.5])
    }

    /// Search again on the next tick.
    pub fn repath(&mut self) {
        self.planned = None;
    }

    /// Keeps the walker in `cells` from now on; a changed area is a new search.
    pub fn keep_in(&mut self, cells: Option<Arc<Cells>>) {
        let same = match (&self.bounds, &cells) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.bounds = cells;
            self.repath();
        }
    }

    /// Stops following; answers the held doors to shut. One stood in at `at` stays held for a later stop or walk.
    pub fn release(&mut self, at: Vec3) -> Vec<Pos> {
        let inside = |p: &Pos| p[0] == at[0].floor() as i32 && p[2] == at[2].floor() as i32;
        let (stood, shut) = std::mem::take(&mut self.opened).into_iter().partition(inside);
        *self = Walker { opened: stood, ..Walker::default() };
        shut
    }

    pub fn holds_doors(&self) -> bool {
        !self.opened.is_empty()
    }

    /// The doors and gates it opened and has not shut: the caller shuts them from now on.
    pub fn hand_over(&mut self, read: &dyn Fn(Pos) -> Cell) -> Vec<Pos> {
        let (ways, kept) = std::mem::take(&mut self.opened).into_iter().partition(|&p| matches!(read(p).kind, Kind::Door | Kind::Gate));
        self.opened = kept;
        ways
    }

    /// The shut iron doors the colonist waits at this tick.
    pub fn take_knocks(&mut self) -> Vec<Pos> {
        std::mem::take(&mut self.knocks)
    }

    fn plan(&mut self, read: &dyn Fn(Pos) -> Cell, road: Option<RoadCost>, at: Vec3, now: u64) {
        self.planned = Some(now);
        self.nodes.clear();
        self.feet.clear();
        self.hung.clear();
        let inside = self.goal.zip(self.bounds.as_deref()).and_then(|(goal, cells)| find_within(read, road, cells, at, goal, self.traversal));
        let Some(path) = inside.or_else(|| find_on_roads(read, road, at, self.goal?, self.traversal)) else { return };
        let mut grid = Grid::new(read);
        for &p in &path.nodes {
            let floor = grid.floor(p);
            self.feet.push(grid.feet(p).unwrap_or(f64::from(p[1])));
            self.hung.push(floor.is_none() && grid.cell(p).kind != Kind::Water);
        }
        self.complete = path.complete;
        self.next = 1.min(path.nodes.len() - 1);
        self.nodes = path.nodes;
    }

    fn reached(&self, i: usize, at: Vec3) -> bool {
        let p = self.nodes[i];
        let (dx, dz) = (at[0] - f64::from(p[0]) - 0.5, at[2] - f64::from(p[2]) - 0.5);
        let dy = at[1] - self.feet[i];
        let tall = if self.hung[i] { 0.25 } else { 0.7 };
        dx.abs() < 0.45 && dz.abs() < 0.45 && dy.abs() < tall
    }

    /// One tick toward `goal`.
    pub fn drive(&mut self, read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, now: u64) -> (Order, Vec<(Pos, bool)>) {
        self.drive_with_traversal(read, at, goal, now, Traversal::default())
    }

    pub fn drive_with_traversal(&mut self, read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, now: u64, traversal: Traversal) -> (Order, Vec<(Pos, bool)>) {
        self.drive_on_roads(read, None, at, goal, now, traversal)
    }

    pub fn drive_on_roads(&mut self, read: &dyn Fn(Pos) -> Cell, road: Option<RoadCost>, at: Vec3, goal: Pos, now: u64, traversal: Traversal) -> (Order, Vec<(Pos, bool)>) {
        if self.traversal != traversal || self.on_roads != road.is_some() {
            self.on_roads = road.is_some();
            self.traversal = traversal;
            self.repath();
        }
        let moved = self.goal.map(|old| (0..3).map(|i| (goal[i] - old[i]).abs()).sum::<i32>());
        let since = self.planned.map(|t| now.saturating_sub(t));
        if moved.is_none_or(|m| m > 2) {
            (self.goal, self.best_left, self.progressed) = (Some(goal), usize::MAX, now);
            self.plan(read, road, at, now);
        } else if since.is_none() {
            self.goal = Some(goal);
            self.plan(read, road, at, now);
        } else if self.nodes.is_empty() {
            if since.is_some_and(|s| s >= RETRY_TICKS) {
                self.goal = Some(goal);
                self.plan(read, road, at, now);
            }
        } else {
            let (p, y) = (self.nodes[self.next], self.feet[self.next]);
            let spent = !self.complete && self.next + 1 >= self.nodes.len() && self.reached(self.next, at);
            let off = (at[0] - f64::from(p[0]) - 0.5).abs() + (at[2] - f64::from(p[2]) - 0.5).abs() > 4.0 || (at[1] - y).abs() > 4.0;
            let danger = [p, up(p, -1)].into_iter().any(|p| read(p).kind == Kind::Danger);
            if danger || (spent || off || moved != Some(0)) && since.is_some_and(|s| s >= REPLAN_TICKS) {
                // The next stretch of a long way, or a way around, counts its own ground.
                if spent || danger {
                    self.best_left = usize::MAX;
                }
                self.goal = Some(goal);
                self.plan(read, road, at, now);
            }
        }
        if self.nodes.is_empty() {
            return (if traversal == Traversal::default() { Order::Vanilla } else { Order::Blocked }, Vec::new());
        }
        // The furthest of the next few nodes it stands on is behind it.
        let last = self.nodes.len() - 1;
        let from = self.next;
        if let Some(i) = (from..=last.min(from + 3)).rev().find(|&i| self.reached(i, at)) {
            self.next = (i + 1).min(last);
            let left = last - i;
            if left < self.best_left {
                self.best_left = left;
                self.progressed = now;
            }
        }
        let doors = self.doors(read, at);
        let i = self.next;
        let before = i.saturating_sub(1);
        let climbing = self.hung[i] || self.hung[before];
        if climbing && !self.reached(i, at) {
            let p = self.nodes[i];
            let (wx, wz) = (f64::from(p[0]) + 0.5, f64::from(p[2]) + 0.5);
            let horiz = (wx - at[0]).abs().max((wz - at[2]).abs());
            let target_y = if !self.hung[i] && self.hung[before] && horiz > 0.45 {
                self.feet[before].max(self.feet[i])
            } else {
                self.feet[i]
            };
            let toward = |want: f64, have: f64| (want - have).clamp(-0.15, 0.15);
            let dy = target_y - at[1];
            let vy = if dy > 0.1 { 0.2 } else if dy < -0.1 { -0.15 } else { dy };
            return (Order::Climb([toward(wx, at[0]), vy, toward(wz, at[2])]), doors);
        }
        // The stretch up to the next ladder.
        let end = (i..=last).take_while(|&k| k == i || !self.hung[k]).last().unwrap_or(i);
        (Order::Follow(self.nodes[i..=end].to_vec()), doors)
    }

    /// Opens the shut doors just ahead and shuts the ones left behind.
    fn doors(&mut self, read: &dyn Fn(Pos) -> Cell, at: Vec3) -> Vec<(Pos, bool)> {
        let ahead: Vec<Pos> = self.nodes.iter().skip(self.next.saturating_sub(1)).take(3).copied().collect();
        let mut out = Vec::new();
        self.knocks.clear();
        for p in &ahead {
            let cell = read(*p);
            if cell.kind == Kind::Iron && cell.shut && (cell.solid.is_none() || read(up(*p, -1)).kind == Kind::Climb) {
                self.knocks.push(*p);
            }
            let wanted = match cell.kind {
                Kind::Door | Kind::Gate => true,
                Kind::Hatch => read(up(*p, -1)).kind == Kind::Climb,
                _ => false,
            };
            if wanted && cell.shut {
                out.push((*p, true));
                if !self.opened.contains(p) {
                    self.opened.push(*p);
                }
            }
        }
        // A door it passes through is its to shut too (the villager brain may open it first), not a gate.
        let here = [at[0].floor() as i32, (at[1] + 0.01).floor() as i32, at[2].floor() as i32];
        if read(here).kind == Kind::Door && !self.opened.contains(&here) {
            self.opened.push(here);
        }
        self.opened.retain(|p| {
            let (dx, dz) = (at[0] - f64::from(p[0]) - 0.5, at[2] - f64::from(p[2]) - 0.5);
            let behind = !ahead.contains(p) && dx * dx + dz * dz + (at[1] - f64::from(p[1])).powi(2) > 2.25;
            if behind {
                out.push((*p, false));
            }
            !behind
        });
        out
    }
}

#[cfg(test)]
#[path = "pathing_tests.rs"]
mod tests;
