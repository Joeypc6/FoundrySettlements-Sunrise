use std::collections::{HashMap, VecDeque};

use crate::core::Pos;

pub const MIN_TRIP_BLOCKS: f64 = 24.0;
pub const MIN_WATER_BLOCKS: usize = 6;
pub const MAX_SCAN: usize = 128;
pub const MAX_RAILS: usize = 512;
pub const MIN_RAIL_PATH: usize = 24;
pub const BOAT_SPEED: f64 = 0.3;
pub const CART_SPEED_SHARE: f64 = 0.8;
pub const ARRIVE_BLOCKS: f64 = 3.0;
pub const BOARD_BLOCKS_SQ: f64 = 9.0;
pub const COOLDOWN_TICKS: u64 = 1200;
pub const NO_PLAN_TICKS: u64 = 200;
pub const APPROACH_TICKS: u64 = 400;
pub const SAIL_TICKS: u64 = 1600;
pub const STUCK_TICKS: u64 = 80;
pub const DETOUR_TICKS: u64 = 30;
pub const OFF_RAIL_TICKS: u32 = 20;
pub const PLANS_PER_TICK: usize = 2;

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

/// A rail route from the cart's cell toward the goal, found over adjacent rail cells (same height or one step up or down).
pub fn trace_rails(
    start: Pos,
    goal: Pos,
    mut is_rail: impl FnMut(Pos) -> bool,
) -> Option<Vec<Pos>> {
    if !is_rail(start) {
        return None;
    }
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
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dy in [0, 1, -1] {
                let next = [at[0] + dx, at[1] + dy, at[2] + dz];
                if seen.contains(&next) || !is_rail(next) {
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

    #[test]
    fn rail_trace_follows_a_line_over_slopes_and_stops_at_gaps() {
        let line = |p: Pos| p[2] == 0 && (0..=40).contains(&p[0]) && p[1] == 64 + (p[0] / 10);
        let path = trace_rails([0, 64, 0], [60, 64, 0], line).unwrap();
        assert_eq!(*path.last().unwrap(), [40, 68, 0]);
        assert_eq!(path.len(), 41);
        assert!(rail_route_worth(&path, center([0, 64, 0]), [44, 68, 0]));
        let gap = |p: Pos| {
            p[2] == 0 && p[1] == 64 && ((0..=10).contains(&p[0]) || (20..=40).contains(&p[0]))
        };
        assert_eq!(
            *trace_rails([0, 64, 0], [60, 64, 0], gap)
                .unwrap()
                .last()
                .unwrap(),
            [10, 64, 0]
        );
        assert!(trace_rails([0, 64, 5], [60, 64, 0], line).is_none());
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
    fn cooldown_blocks_until_its_end() {
        assert!(!cooling_down(None, 5) && cooling_down(Some(10), 9) && !cooling_down(Some(10), 10));
    }
}
