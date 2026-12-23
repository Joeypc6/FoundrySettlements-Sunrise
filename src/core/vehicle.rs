use std::collections::{HashMap, VecDeque};

use crate::core::pathing::{Cell, Kind as CellKind};
use crate::core::Pos;

pub const MIN_TRIP_BLOCKS: f64 = 24.0;
pub const MIN_WATER_BLOCKS: usize = 6;
pub const MAX_SCAN: usize = 128;
pub const MAX_RAILS: usize = 512;
pub const MIN_RAIL_PATH: usize = 24;
pub const BOAT_SPEED: f64 = 0.3;
pub const CART_MAX_SPEED: f64 = 0.4;
pub const CART_WATER_SPEED: f64 = 0.2;
pub const BOAT_ACCEL: f64 = 0.06;
pub const ARRIVE_BLOCKS: f64 = 3.0;
pub const BOARD_BLOCKS_SQ: f64 = 9.0;
pub const COOLDOWN_TICKS: u64 = 1200;
pub const NO_PLAN_TICKS: u64 = 200;
pub const APPROACH_TICKS: u64 = 400;
pub const SAIL_TICKS: u64 = 1600;
pub const LANDING_TICKS: u64 = 40;
pub const GOAL_DRIFT_BLOCKS: i32 = 8;
pub const STUCK_TICKS: u64 = 80;
pub const DETOUR_TICKS: u64 = 30;
pub const OFF_RAIL_TICKS: u32 = 20;
pub const PLANS_PER_TICK: usize = 2;
pub const FETCH_BLOCKS: f64 = 24.0;
pub const CART_REACH: i32 = 6;
pub const RIDE_TAG: &str = "foundry_settlements:vehicle_ride";
pub const PLACED_TAG: &str = "foundry_settlements:vehicle_placed:";
/// How far a boat left on open water looks for a shore.
pub const SHORE_SCAN: i32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Boat,
    Cart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Water,
    Land(i32),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crossing {
    pub entry: Pos,
    pub exit: Pos,
    pub width: usize,
}

pub fn is_boat(id: &str) -> bool {
    (id.ends_with("_boat") || id.ends_with("_raft")) && !id.contains("chest")
}

pub fn is_cart(id: &str) -> bool {
    id == "minecraft:minecart"
}

pub fn is_rail(id: &str) -> bool {
    matches!(
        id,
        "minecraft:rail"
            | "minecraft:powered_rail"
            | "minecraft:detector_rail"
            | "minecraft:activator_rail"
    )
}

pub fn horizontal(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn center(p: Pos) -> [f64; 3] {
    [
        f64::from(p[0]) + 0.5,
        f64::from(p[1]),
        f64::from(p[2]) + 0.5,
    ]
}

/// The first stretch of water at least `MIN_WATER_BLOCKS` wide on the straight line to the goal, with the shore cells on both sides.
pub fn plan_crossing(
    start: Pos,
    goal: Pos,
    mut column: impl FnMut(i32, i32) -> Column,
) -> Option<Crossing> {
    let (dx, dz) = (f64::from(goal[0] - start[0]), f64::from(goal[2] - start[2]));
    let length = (dx * dx + dz * dz).sqrt();
    if !length.is_finite() || length < MIN_TRIP_BLOCKS {
        return None;
    }
    let steps = (length.ceil() as usize).min(MAX_SCAN);
    let mut last_land: Option<Pos> = None;
    let mut run = 0usize;
    for i in 0..=steps {
        let t = i as f64 / length;
        let (x, z) = (
            start[0] + (dx * t).round() as i32,
            start[2] + (dz * t).round() as i32,
        );
        match column(x, z) {
            Column::Unknown => return None,
            Column::Water => run += 1,
            Column::Land(y) => {
                if run >= MIN_WATER_BLOCKS {
                    return last_land.map(|entry| Crossing {
                        entry,
                        exit: [x, y, z],
                        width: run,
                    });
                }
                run = 0;
                last_land = Some([x, y, z]);
            }
        }
    }
    None
}

/// The rider tag naming a vehicle set down from colony stock for them; unlike a trip it survives a reload.
pub fn placed_tag(vehicle: u128) -> String {
    format!("{PLACED_TAG}{vehicle:032x}")
}

pub fn placed_vehicle(tag: &str) -> Option<u128> {
    u128::from_str_radix(tag.strip_prefix(PLACED_TAG)?, 16).ok()
}

/// The closest of `(vehicle, distance)` that no other trip has reserved.
pub fn nearest_free(candidates: impl IntoIterator<Item = (u128, f64)>, reserved: &[u128]) -> Option<u128> {
    candidates
        .into_iter()
        .filter(|(vehicle, _)| !reserved.contains(vehicle))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|c| c.0)
}

/// The closest dry column around `at`, ring by ring.
pub fn nearest_shore(at: Pos, mut column: impl FnMut(i32, i32) -> Column) -> Option<Pos> {
    for r in 1..=SHORE_SCAN {
        let mut best: Option<(i32, Pos)> = None;
        for dx in -r..=r {
            for dz in -r..=r {
                let d = dx * dx + dz * dz;
                if dx.abs().max(dz.abs()) != r || best.is_some_and(|b| b.0 <= d) {
                    continue;
                }
                let (x, z) = (at[0] + dx, at[2] + dz);
                if let Column::Land(y) = column(x, z) {
                    best = Some((d, [x, y, z]));
                }
            }
        }
        if let Some((_, shore)) = best {
            return Some(shore);
        }
    }
    None
}

/// Stockpiles close enough to fetch a vehicle from, nearest first.
pub fn reachable(at: [f64; 3], stockpiles: &[Pos]) -> Vec<Pos> {
    let mut near: Vec<Pos> = stockpiles
        .iter()
        .copied()
        .filter(|p| horizontal(at, center(*p)) <= FETCH_BLOCKS)
        .collect();
    near.sort_by(|a, b| horizontal(at, center(*a)).total_cmp(&horizontal(at, center(*b))));
    near
}

/// The first surface water cell on the line from the shore cell toward the far shore.
pub fn launch_cell(entry: Pos, exit: Pos, mut is_water: impl FnMut(Pos) -> bool) -> Option<Pos> {
    let (dx, dz) = (f64::from(exit[0] - entry[0]), f64::from(exit[2] - entry[2]));
    let length = (dx * dx + dz * dz).sqrt();
    if length < 1.0 {
        return None;
    }
    for step in 1..=4 {
        let t = f64::from(step) / length;
        let (x, z) = (
            entry[0] + (dx * t).round() as i32,
            entry[2] + (dz * t).round() as i32,
        );
        for y in (entry[1] - 6..=entry[1]).rev() {
            if is_water([x, y, z]) && !is_water([x, y + 1, z]) {
                return Some([x, y, z]);
            }
        }
    }
    None
}

/// The rail cell closest to `at` within `CART_REACH`.
pub fn nearest_rail(at: Pos, mut is_rail: impl FnMut(Pos) -> bool) -> Option<Pos> {
    let mut cells = Vec::new();
    for dx in -CART_REACH..=CART_REACH {
        for dz in -CART_REACH..=CART_REACH {
            for dy in -2..=1 {
                cells.push([dx, dy, dz]);
            }
        }
    }
    cells.sort_by_key(|[x, y, z]| x * x + y * y + z * z);
    cells
        .into_iter()
        .map(|[x, y, z]| [at[0] + x, at[1] + y, at[2] + z])
        .find(|p| is_rail(*p))
}

/// The sides a rail shape connects, as (dx, dz, dy): dy is 1 on the raised end of a slope.
pub fn rail_exits(shape: &str) -> &'static [(i32, i32, i32)] {
    match shape {
        "north_south" => &[(0, -1, 0), (0, 1, 0)],
        "east_west" => &[(1, 0, 0), (-1, 0, 0)],
        "ascending_east" => &[(1, 0, 1), (-1, 0, 0)],
        "ascending_west" => &[(-1, 0, 1), (1, 0, 0)],
        "ascending_north" => &[(0, -1, 1), (0, 1, 0)],
        "ascending_south" => &[(0, 1, 1), (0, -1, 0)],
        "south_east" => &[(0, 1, 0), (1, 0, 0)],
        "south_west" => &[(0, 1, 0), (-1, 0, 0)],
        "north_west" => &[(0, -1, 0), (-1, 0, 0)],
        "north_east" => &[(0, -1, 0), (1, 0, 0)],
        _ => &[],
    }
}

/// Where a cart leaves rail cell `at` of `shape`.
fn rail_leads(at: Pos, shape: &str) -> Vec<(Pos, (i32, i32, i32))> {
    let mut out = Vec::new();
    for &(dx, dz, dy) in rail_exits(shape) {
        out.push(([at[0] + dx, at[1] + dy, at[2] + dz], (dx, dz, dy)));
    }
    out
}

/// A rail route from the cart's cell toward the goal, following the rail shapes: a cell joins the route only when both rails connect to each other.
pub fn trace_rails(
    start: Pos,
    goal: Pos,
    mut shape_at: impl FnMut(Pos) -> Option<String>,
) -> Option<Vec<Pos>> {
    shape_at(start)?;
    let flat = |p: Pos| horizontal(center(p), center(goal));
    let mut parent: HashMap<Pos, Pos> = HashMap::new();
    let mut seen = vec![start];
    let mut queue = VecDeque::from([start]);
    let mut best = start;
    while let Some(at) = queue.pop_front() {
        if flat(at) < flat(best) {
            best = at;
        }
        if seen.len() >= MAX_RAILS {
            break;
        }
        let Some(shape) = shape_at(at) else { continue };
        for (next, (dx, dz, dy)) in rail_leads(at, &shape) {
            if seen.contains(&next) {
                continue;
            }
            let Some(next_shape) = shape_at(next) else {
                continue;
            };
            let elevated_side = [at[0], at[1] + dy, at[2]];
            let back = rail_leads(next, &next_shape)
                .into_iter()
                .any(|(cell, side)| cell == elevated_side && side.0 == -dx && side.1 == -dz);
            if !back {
                continue;
            }
            seen.push(next);
            parent.insert(next, at);
            queue.push_back(next);
            if seen.len() >= MAX_RAILS {
                break;
            }
        }
    }
    let mut path = vec![best];
    while let Some(&p) = parent.get(path.last()?) {
        path.push(p);
    }
    path.reverse();
    Some(path)
}

/// True when riding the rail route clearly beats walking: long, and it ends well closer to the goal.
pub fn rail_route_worth(path: &[Pos], from: [f64; 3], goal: Pos) -> bool {
    let Some(&last) = path.last() else {
        return false;
    };
    let end = horizontal(center(last), center(goal));
    path.len() >= MIN_RAIL_PATH && end <= 8.0 && end + 16.0 < horizontal(from, center(goal))
}

/// Horizontal displacement toward `to` (capped, slowing near it), the vertical part kept, and the yaw that faces it.
pub fn steer(from: [f64; 3], to: [f64; 3], vertical: f64, max_speed: f64) -> ([f64; 3], f32) {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let dist = (dx * dx + dz * dz).sqrt();
    if !dist.is_finite() || dist < 1e-6 {
        return ([0.0, vertical, 0.0], 0.0);
    }
    let speed = max_speed.min(dist * 0.25).max(max_speed.min(0.05));
    (
        [dx / dist * speed, vertical, dz / dist * speed],
        (-dx).atan2(dz).to_degrees() as f32,
    )
}

/// The cart's speed cap: its own max speed, but never above vanilla's 0.4 (0.2 in water).
pub fn cart_cap(own_max: Option<f64>, in_water: bool) -> f64 {
    let limit = if in_water {
        CART_WATER_SPEED
    } else {
        CART_MAX_SPEED
    };
    own_max.filter(|m| m.is_finite() && *m > 0.0).map_or(limit, |m| m.min(limit))
}

/// Eases the velocity's horizontal part toward `desired` by at most `rate` per axis; the vertical part stays.
pub fn accelerate(current: [f64; 3], desired: [f64; 3], rate: f64) -> [f64; 3] {
    let ease = |c: f64, d: f64| c + (d - c).clamp(-rate, rate);
    [
        ease(current[0], desired[0]),
        current[1],
        ease(current[2], desired[2]),
    ]
}

/// A point to the side of the straight line to `to`, used for one short detour when the vehicle stops against a shore.
pub fn detour_point(from: [f64; 3], to: [f64; 3], side: f64) -> [f64; 3] {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let dist = (dx * dx + dz * dz).sqrt().max(1e-6);
    [
        from[0] + (dx - dz * side) / dist * 6.0,
        from[1],
        from[2] + (dz + dx * side) / dist * 6.0,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Watch {
    at: [f64; 3],
    since: u64,
}

impl Watch {
    pub fn new(at: [f64; 3], now: u64) -> Self {
        Self { at, since: now }
    }

    pub fn stuck(&mut self, at: [f64; 3], now: u64) -> bool {
        if !at.iter().all(|v| v.is_finite()) {
            return true;
        }
        if horizontal(self.at, at) >= 0.75 {
            *self = Self::new(at, now);
            return false;
        }
        now.saturating_sub(self.since) >= STUCK_TICKS
    }

    pub fn reset(&mut self, now: u64) {
        self.since = now;
    }
}

pub fn cooling_down(until: Option<u64>, now: u64) -> bool {
    until.is_some_and(|until| now < until)
}

/// A chased target moves its goal block by block; only a larger jump is a new order.
pub fn same_goal(a: Pos, b: Pos) -> bool {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]].map(i64::from);
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= i64::from(GOAL_DRIFT_BLOCKS).pow(2)
}

/// True when `at_floor` or `below` provides a standable non-hazard surface under `feet_y`.
pub fn floor_supports(at_floor: Cell, below: Cell, feet_y: f64) -> bool {
    let ok = |c: Cell| {
        c.kind != CellKind::Danger
            && c.kind != CellKind::Water
            && c.solid.is_some_and(|(_, hi)| (0.5..1.5).contains(&hi))
    };
    let frac = feet_y - feet_y.floor();
    if frac > 1e-4 {
        ok(at_floor) || (frac < 0.5 && ok(below))
    } else {
        ok(below)
    }
}

/// Index of the path cell nearest to `at`, searched a short way ahead of `from` so the cart never turns back.
pub fn path_cursor(path: &[Pos], from: usize, at: [f64; 3]) -> usize {
    let end = (from + 8).min(path.len().saturating_sub(1));
    (from..=end)
        .min_by(|a, b| {
            horizontal(center(path[*a]), at).total_cmp(&horizontal(center(path[*b]), at))
        })
        .unwrap_or(from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lake(from: i32, to: i32) -> impl FnMut(i32, i32) -> Column {
        move |x, _| {
            if (from..=to).contains(&x) {
                Column::Water
            } else {
                Column::Land(64)
            }
        }
    }

    #[test]
    fn wide_water_gives_shore_cells_on_both_sides() {
        let c = plan_crossing([0, 64, 0], [40, 64, 0], lake(10, 20)).unwrap();
        assert_eq!(c.entry, [9, 64, 0]);
        assert_eq!(c.exit, [21, 64, 0]);
        assert_eq!(c.width, 11);
    }

    #[test]
    fn narrow_water_short_trips_and_unloaded_ground_give_no_crossing() {
        assert!(plan_crossing([0, 64, 0], [40, 64, 0], lake(10, 14)).is_none());
        assert!(plan_crossing([0, 64, 0], [20, 64, 0], lake(5, 15)).is_none());
        assert!(plan_crossing([0, 64, 0], [40, 64, 0], |x, _| if x == 12 {
            Column::Unknown
        } else {
            Column::Land(64)
        })
        .is_none());
    }

    #[test]
    fn water_that_never_ends_or_starts_in_water_gives_none() {
        assert!(plan_crossing([0, 64, 0], [40, 64, 0], lake(10, 100)).is_none());
        assert!(plan_crossing([0, 64, 0], [40, 64, 0], lake(-5, 20)).is_none());
    }

    #[test]
    fn steering_caps_speed_slows_near_the_target_and_faces_it() {
        let (v, yaw) = steer([0.0, 64.0, 0.0], [20.0, 64.0, 0.0], -0.01, 0.3);
        assert!((v[0] - 0.3).abs() < 1e-9 && v[2].abs() < 1e-9 && v[1] == -0.01);
        assert!((yaw + 90.0).abs() < 1e-3);
        let (v, _) = steer([0.0, 64.0, 0.0], [0.0, 64.0, 0.8], 0.0, 0.3);
        assert!(v[2] > 0.0 && v[2] < 0.3);
        assert_eq!(
            steer([1.0, 0.0, 1.0], [1.0, 0.0, 1.0], 0.0, 0.3).0,
            [0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn detour_points_sideways_and_alternates() {
        let a = detour_point([0.0, 64.0, 0.0], [10.0, 64.0, 0.0], 1.0);
        let b = detour_point([0.0, 64.0, 0.0], [10.0, 64.0, 0.0], -1.0);
        assert!(a[2] > 0.0 && b[2] < 0.0 && a[0] > 0.0);
    }

    #[test]
    fn watch_flags_a_vehicle_that_stops_moving() {
        let mut w = Watch::new([0.0, 0.0, 0.0], 0);
        assert!(!w.stuck([0.1, 0.0, 0.0], 79));
        assert!(w.stuck([0.1, 0.0, 0.0], 80));
        assert!(!w.stuck([2.0, 0.0, 0.0], 81));
        assert!(w.stuck([f64::NAN, 0.0, 0.0], 82));
    }

    fn climb(p: Pos) -> Option<String> {
        if p[2] != 0 || !(0..=40).contains(&p[0]) || p[1] != 64 + p[0] / 10 {
            return None;
        }
        let up = p[0] % 10 == 9 && p[0] < 40;
        Some(if up { "ascending_east" } else { "east_west" }.to_owned())
    }

    #[test]
    fn rail_trace_follows_a_line_over_slopes_and_stops_at_gaps() {
        let path = trace_rails([0, 64, 0], [60, 64, 0], climb).unwrap();
        assert_eq!(*path.last().unwrap(), [40, 68, 0]);
        assert_eq!(path.len(), 41);
        assert!(rail_route_worth(&path, center([0, 64, 0]), [44, 68, 0]));
        let gap = |p: Pos| {
            let on = p[2] == 0 && p[1] == 64 && ((0..=10).contains(&p[0]) || (20..=40).contains(&p[0]));
            on.then(|| "east_west".to_owned())
        };
        assert_eq!(
            *trace_rails([0, 64, 0], [60, 64, 0], gap).unwrap().last().unwrap(),
            [10, 64, 0]
        );
        assert!(trace_rails([0, 64, 5], [60, 64, 0], climb).is_none());
    }

    #[test]
    fn rail_trace_stops_where_neighbouring_rails_do_not_connect() {
        let sideways = |p: Pos| match (p[0], p[1], p[2]) {
            (0..=5, 64, 0) => Some("east_west".to_owned()),
            (6, 64, 0) => Some("north_south".to_owned()),
            (7..=20, 64, 0) => Some("east_west".to_owned()),
            _ => None,
        };
        assert_eq!(
            *trace_rails([0, 64, 0], [30, 64, 0], sideways).unwrap().last().unwrap(),
            [5, 64, 0]
        );
    }

    #[test]
    fn rail_trace_turns_corners_and_skips_a_slope_facing_away() {
        let corner = |p: Pos| match (p[0], p[1], p[2]) {
            (0..=3, 64, 0) => Some("east_west".to_owned()),
            (4, 64, 0) => Some("south_west".to_owned()),
            (4, 64, 1..=6) => Some("north_south".to_owned()),
            _ => None,
        };
        let path = trace_rails([0, 64, 0], [4, 64, 6], corner).unwrap();
        assert_eq!(*path.last().unwrap(), [4, 64, 6]);
        let down = |p: Pos| match (p[0], p[1], p[2]) {
            (0, 64, 0) => Some("east_west".to_owned()),
            (1, 64, 0) => Some("ascending_west".to_owned()),
            _ => None,
        };
        assert_eq!(trace_rails([0, 64, 0], [9, 64, 0], down).unwrap().len(), 1);
    }

    #[test]
    fn rail_trace_does_not_join_flat_rails_at_different_heights() {
        let mismatched = |p: Pos| match (p[0], p[1], p[2]) {
            (0..=2, 64, 0) => Some("east_west".to_owned()),
            (3..=20, 63, 0) => Some("east_west".to_owned()),
            _ => None,
        };
        let path = trace_rails([0, 64, 0], [30, 63, 0], mismatched).unwrap();
        assert_eq!(*path.last().unwrap(), [2, 64, 0]);
    }

    #[test]
    fn rail_exits_cover_every_shape() {
        for shape in [
            "north_south", "east_west", "ascending_east", "ascending_west", "ascending_north",
            "ascending_south", "south_east", "south_west", "north_west", "north_east",
        ] {
            assert_eq!(rail_exits(shape).len(), 2, "{shape}");
        }
        assert!(rail_exits("bogus").is_empty());
    }

    #[test]
    fn cart_cap_never_passes_vanilla_speed_and_halves_in_water() {
        assert_eq!(cart_cap(Some(0.4), false), 0.4);
        assert_eq!(cart_cap(Some(1.0), false), 0.4);
        assert_eq!(cart_cap(Some(0.3), false), 0.3);
        assert_eq!(cart_cap(Some(0.4), true), 0.2);
        assert_eq!(cart_cap(Some(0.1), true), 0.1);
        assert_eq!(cart_cap(None, false), 0.4);
        assert_eq!(cart_cap(Some(f64::NAN), true), 0.2);
    }

    #[test]
    fn only_near_stockpiles_supply_a_vehicle_nearest_first() {
        let piles = [[20, 64, 0], [40, 64, 0], [2, 64, 0]];
        assert_eq!(
            reachable([0.5, 64.0, 0.5], &piles),
            vec![[2, 64, 0], [20, 64, 0]]
        );
    }

    #[test]
    fn boats_launch_on_the_first_surface_water_past_the_shore() {
        let water = |p: Pos| (10..=20).contains(&p[0]) && (60..=62).contains(&p[1]);
        assert_eq!(launch_cell([9, 64, 0], [21, 64, 0], water), Some([10, 62, 0]));
        assert_eq!(launch_cell([9, 64, 0], [9, 64, 0], water), None);
        assert_eq!(launch_cell([0, 64, 0], [21, 64, 0], water), None);
    }

    #[test]
    fn carts_are_set_on_the_closest_rail_in_reach() {
        let rail = |p: Pos| p == [3, 64, 0] || p == [0, 63, 2];
        assert_eq!(nearest_rail([0, 64, 0], rail), Some([0, 63, 2]));
        assert_eq!(nearest_rail([30, 64, 0], rail), None);
    }

    #[test]
    fn issue_531_vehicle_regression() {
        let path = trace_rails([0, 64, 0], [60, 68, 0], climb).unwrap();
        assert_eq!(path.len(), 41);
        assert_eq!(*path.last().unwrap(), [40, 68, 0]);
        assert_eq!(cart_cap(Some(2.0), false), 0.4);
        assert_eq!(cart_cap(Some(0.4), true), 0.2);
        let eased = accelerate([0.0, 0.03, 0.0], [0.3, 0.0, 0.0], BOAT_ACCEL);
        assert!((eased[0] - BOAT_ACCEL).abs() < 1e-9);
        assert_eq!(eased[1], 0.03);
    }

    #[test]
    fn velocity_eases_toward_the_wish_and_keeps_the_vertical_part() {
        let v = accelerate([0.0, 0.05, 0.0], [0.3, 0.0, -0.3], 0.06);
        assert!((v[0] - 0.06).abs() < 1e-9 && (v[2] + 0.06).abs() < 1e-9 && v[1] == 0.05);
        assert_eq!(accelerate([0.28, 0.0, 0.0], [0.3, 0.0, 0.0], 0.06)[0], 0.3);
        assert_eq!(accelerate([0.3, 0.0, 0.0], [0.0; 3], 0.06)[0], 0.24);
    }

    #[test]
    fn short_or_misdirected_rails_are_not_worth_riding() {
        let short: Vec<Pos> = (0..10).map(|x| [x, 64, 0]).collect();
        assert!(!rail_route_worth(&short, center([0, 64, 0]), [10, 64, 0]));
        let long: Vec<Pos> = (0..40).map(|x| [x, 64, 0]).collect();
        assert!(!rail_route_worth(&long, center([0, 64, 0]), [39, 64, 30]));
        assert!(!rail_route_worth(&long, center([0, 64, 0]), [60, 64, 0]));
    }

    #[test]
    fn cursor_only_moves_forward_a_few_cells() {
        let path: Vec<Pos> = (0..40).map(|x| [x, 64, 0]).collect();
        assert_eq!(path_cursor(&path, 0, [3.5, 64.0, 0.5]), 3);
        assert_eq!(path_cursor(&path, 0, [30.5, 64.0, 0.5]), 8);
        assert_eq!(path_cursor(&path, 5, [1.5, 64.0, 0.5]), 5);
    }

    #[test]
    fn vehicle_kinds_come_from_exact_ids() {
        assert!(is_boat("minecraft:oak_boat") && is_boat("minecraft:bamboo_raft"));
        assert!(!is_boat("minecraft:oak_chest_boat") && !is_boat("minecraft:bamboo_chest_raft"));
        assert!(is_cart("minecraft:minecart") && !is_cart("minecraft:chest_minecart"));
        assert!(is_rail("minecraft:powered_rail") && !is_rail("minecraft:oak_planks"));
    }

    #[test]
    fn landing_floors_include_partial_blocks_but_not_fences_or_hazards() {
        let cell = |id: &str, hi: f64| Cell::of(id, false, &[[0.0, 0.0, 0.0, 1.0, hi, 1.0]]);
        let (slab, air) = (cell("minecraft:oak_slab", 0.5), Cell::AIR);
        assert!(floor_supports(slab, air, 64.5));
        assert!(floor_supports(cell("minecraft:farmland", 0.9375), air, 64.9375));
        assert!(floor_supports(air, cell("minecraft:dirt_path", 0.9375), 64.0));
        assert!(!floor_supports(air, cell("minecraft:oak_fence", 1.5), 64.0));
        assert!(!floor_supports(air, cell("minecraft:magma_block", 1.0), 64.0));
        assert!(!floor_supports(air, air, 64.0));
    }

    #[test]
    fn a_placed_vehicle_tag_names_the_vehicle_again() {
        assert_eq!(placed_vehicle(&placed_tag(0xfeed)), Some(0xfeed));
        assert_eq!(placed_vehicle(&placed_tag(u128::MAX)), Some(u128::MAX));
        assert_eq!(placed_vehicle(RIDE_TAG), None);
    }

    #[test]
    fn a_reserved_vehicle_is_passed_over_for_the_next_closest() {
        let boats = [(7, 0.5), (8, 2.0), (9, 1.0)];
        assert_eq!(nearest_free(boats, &[]), Some(7));
        assert_eq!(nearest_free(boats, &[7]), Some(9));
        assert_eq!(nearest_free(boats, &[7, 8, 9]), None);
    }

    #[test]
    fn the_nearest_shore_is_found_across_open_water() {
        let pond = |x: i32, z: i32| {
            if x >= 12 || z <= -5 {
                Column::Land(64)
            } else {
                Column::Water
            }
        };
        assert_eq!(nearest_shore([0, 63, 0], pond), Some([0, 64, -5]));
        assert_eq!(nearest_shore([0, 63, 0], |_, _| Column::Water), None);
        assert_eq!(nearest_shore([0, 63, 0], |_, _| Column::Unknown), None);
    }

    #[test]
    fn cooldown_blocks_until_its_end() {
        assert!(!cooling_down(None, 5) && cooling_down(Some(10), 9) && !cooling_down(Some(10), 10));
    }
}
