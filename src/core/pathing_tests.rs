use std::collections::HashMap;

use super::*;

const FULL: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
const SLAB: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 0.5, 1.0];
const TOP_SLAB: [f64; 6] = [0.0, 0.5, 0.0, 1.0, 1.0, 1.0];
const CARPET: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 0.0625, 1.0];
const SHUT_DOOR: [f64; 6] = [0.0, 0.0, 0.8125, 1.0, 1.0, 1.0];
const OPEN_DOOR: [f64; 6] = [0.0, 0.0, 0.0, 0.1875, 1.0, 1.0];
const FENCE: [f64; 6] = [0.375, 0.0, 0.375, 0.625, 1.5, 0.625];
const SHUT_GATE: [f64; 6] = [0.0, 0.0, 0.375, 1.0, 1.5, 0.625];
const LOW_HATCH: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 0.1875, 1.0];
const HIGH_HATCH: [f64; 6] = [0.0, 0.8125, 0.0, 1.0, 1.0, 1.0];

/// North, east, south, west: the way a stair of that facing climbs.
const FACINGS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn stair(facing: [i32; 2]) -> [[f64; 6]; 2] {
    let step = match facing {
        [0, -1] => [0.0, 0.5, 0.0, 1.0, 1.0, 0.5],
        [0, 1] => [0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        [-1, 0] => [0.0, 0.5, 0.0, 0.5, 1.0, 1.0],
        _ => [0.5, 0.5, 0.0, 1.0, 1.0, 1.0],
    };
    [SLAB, step]
}

#[derive(Default)]
struct Land(HashMap<Pos, Cell>);

impl Land {
    /// A flat stone floor at y 0.
    fn flat() -> Land {
        let mut land = Land::default();
        land.fill([-12, 0, -12], [12, 0, 12], &[FULL]);
        land
    }

    fn set(&mut self, p: Pos, id: &str, open: bool, boxes: &[[f64; 6]]) {
        self.0.insert(p, Cell::of(id, open, boxes));
    }

    fn fill(&mut self, a: Pos, b: Pos, boxes: &[[f64; 6]]) {
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    self.set([x, y, z], "minecraft:stone", false, boxes);
                }
            }
        }
    }

    fn air(&mut self, p: Pos) {
        self.0.remove(&p);
    }

    fn read(&self) -> impl Fn(Pos) -> Cell + '_ {
        |p| self.0.get(&p).copied().unwrap_or(Cell::AIR)
    }

    fn path(&self, from: Pos, to: Pos) -> Option<Vec<Pos>> {
        find(&self.read(), mid(from, f64::from(from[1])), to).filter(|p| p.complete).map(|p| p.nodes)
    }
}

fn mid(p: Pos, y: f64) -> Vec3 {
    [f64::from(p[0]) + 0.5, y, f64::from(p[2]) + 0.5]
}

#[test]
fn swimmers_cross_deep_and_shallow_moats() {
    for depth in [1, 2] {
        let mut land = Land::flat();
        land.fill([-12, -depth, -12], [12, -depth, 12], &[FULL]);
        for x in 1..=3 {
            for z in -12..=12 {
                for y in 1 - depth..=0 {
                    land.set([x, y, z], "minecraft:water", false, &[]);
                }
            }
        }
        let path = land.path([0, 1, 0], [5, 1, 0]).expect("a way across");
        assert!(path.contains(&[2, 0, 0]), "depth {depth}: {path:?}");
        assert_eq!(path.last(), Some(&[5, 1, 0]));
    }
}

#[test]
fn restricted_swimmer_takes_dry_alternative_and_replans_when_injured() {
    let mut land = Land::flat();
    land.air([1, 0, 0]);
    land.set([1, 1, 0], "minecraft:water", false, &[]);
    let read = land.read();
    let at = mid([0, 1, 0], 1.0);
    let goal = [3, 1, 0];
    let mut walker = Walker::default();
    walker.drive_with_traversal(&read, at, goal, 0, Traversal::default());
    let restricted = Traversal { swim: false, climb: true };
    walker.drive_with_traversal(&read, at, goal, 1, restricted);
    assert_eq!(walker.planned, Some(1));
    assert!(!walker.nodes.contains(&[1, 1, 0]));
    assert_eq!(walker.nodes.last(), Some(&goal));
}

#[test]
fn restricted_swimmer_is_blocked_by_water_without_a_dry_route() {
    let read = |p: Pos| match p {
        [0 | 2, 0, 0] => Cell::of("minecraft:stone", false, &[FULL]),
        [1, 0 | 1, 0] => Cell::of("minecraft:water", false, &[]),
        [_, 1 | 2, 0] => Cell::AIR,
        _ => Cell::UNKNOWN,
    };
    assert!(find(&read, mid([0, 1, 0], 1.0), [2, 1, 0]).is_some());
    let mut walker = Walker::default();
    let (order, _) = walker.drive_with_traversal(&read, mid([0, 1, 0], 1.0), [2, 1, 0], 0, Traversal { swim: false, climb: true });
    assert_eq!(order, Order::Blocked);
}

fn walks(land: &Land, a: Pos, b: Pos) -> Vec<Pos> {
    let path = land.path(a, b).unwrap_or_else(|| panic!("no path {a:?} -> {b:?}"));
    assert_eq!(path.last(), Some(&b), "{path:?}");
    path
}

/// Five stairs climbing toward `d`, from the floor to a walled-off landing too high to drop from.
fn staircase(d: [i32; 2]) -> (Land, Vec<Pos>, Pos) {
    let mut land = Land::flat();
    let mut steps = Vec::new();
    let at = |n: i32, y: i32| [d[0] * n, y, d[1] * n];
    for n in 1..=5 {
        if n > 1 {
            land.fill(at(n, 1), at(n, n - 1), &[FULL]);
        }
        land.set(at(n, n), "minecraft:oak_stairs", false, &stair(d));
        steps.push(at(n, n + 1));
    }
    for n in 6..=8 {
        land.fill(at(n, 1), at(n, 5), &[FULL]);
    }
    (land, steps, at(7, 6))
}

#[test]
fn stairs_are_walked_up_and_down_in_every_facing() {
    for d in FACINGS {
        let (land, steps, top) = staircase(d);
        let ground = [0, 1, 0];
        let up = walks(&land, ground, top);
        let down = walks(&land, top, ground);
        for step in &steps {
            assert!(up.contains(step), "up {d:?}: {up:?}");
            assert!(down.contains(step), "down {d:?}: {down:?}");
        }
    }
}

#[test]
fn a_drop_of_three_is_taken_and_four_is_not() {
    for (height, ok) in [(3, true), (4, false)] {
        let mut land = Land::flat();
        land.fill([3, 1, 0], [3, height, 0], &[FULL]);
        assert_eq!(land.path([3, height + 1, 0], [0, 1, 0]).is_some(), ok, "drop {height}");
        assert!(land.path([0, 1, 0], [3, height + 1, 0]).is_none(), "no climbing a {height} block pillar");
    }
}

#[test]
fn slabs_are_half_steps_and_top_slabs_full_floors() {
    let mut land = Land::flat();
    land.set([1, 1, 0], "minecraft:oak_slab", false, &[SLAB]);
    land.set([2, 1, 0], "minecraft:oak_slab", false, &[TOP_SLAB]);
    land.fill([3, 1, 0], [4, 1, 0], &[FULL]);
    land.set([3, 2, 0], "minecraft:oak_slab", false, &[SLAB]);
    let read = land.read();
    let mut grid = Grid::new(&read);
    assert_eq!(grid.feet([1, 2, 0]), Some(1.5));
    assert_eq!(grid.feet([2, 2, 0]), Some(2.0));
    assert_eq!(grid.feet([3, 3, 0]), Some(2.5));
    assert_eq!(grid.feet([1, 1, 0]), None, "nobody stands inside a slab");
    walks(&land, [0, 1, 0], [4, 2, 0]);
    walks(&land, [4, 2, 0], [0, 1, 0]);
}

#[test]
fn a_low_ceiling_over_a_slab_blocks_the_way() {
    let mut land = Land::flat();
    land.fill([-3, 1, 1], [5, 3, 1], &[FULL]);
    land.fill([-3, 1, -1], [5, 3, -1], &[FULL]);
    land.fill([-3, 1, 0], [-3, 3, 0], &[FULL]);
    land.fill([-2, 3, 0], [5, 3, 0], &[FULL]);
    walks(&land, [0, 1, 0], [4, 1, 0]);
    land.set([2, 1, 0], "minecraft:oak_slab", false, &[SLAB]);
    assert!(land.path([0, 1, 0], [4, 1, 0]).is_none());
}

/// A ladder up the face of a platform five high.
fn ladder_tower() -> Land {
    let mut land = Land::flat();
    land.fill([2, 1, -1], [4, 5, 1], &[FULL]);
    for y in 1..=5 {
        land.set([1, y, 0], "minecraft:ladder", false, &[[0.8125, 0.0, 0.0, 1.0, 1.0, 1.0]]);
    }
    land
}

#[test]
fn restricted_climber_cannot_choose_a_ladder_route() {
    let land = ladder_tower();
    let at = mid([-2, 1, 0], 1.0);
    let goal = [3, 6, 0];
    assert!(find(&land.read(), at, goal).is_some());
    assert!(find_with_traversal(&land.read(), at, goal, Traversal { swim: true, climb: false }).is_none());
}

fn vine_tower() -> Land {
    let mut land = Land::flat();
    land.fill([2, 1, -1], [4, 5, 1], &[FULL]);
    for y in 1..=5 {
        land.set([1, y, 0], "minecraft:vine", false, &[]);
    }
    land
}

#[test]
fn ladders_are_climbed_both_ways() {
    let land = ladder_tower();
    let up = walks(&land, [-2, 1, 0], [3, 6, 0]);
    let down = walks(&land, [3, 6, 0], [-2, 1, 0]);
    for y in 2..=5 {
        assert!(up.contains(&[1, y, 0]), "{up:?}");
        assert!(down.contains(&[1, y, 0]), "{down:?}");
    }
}

#[test]
fn vines_are_climbed_both_ways() {
    assert_eq!(Cell::of("minecraft:vine", false, &[]).kind, Kind::Climb);
    let land = vine_tower();
    let up = walks(&land, [-2, 1, 0], [3, 6, 0]);
    let down = walks(&land, [3, 6, 0], [-2, 1, 0]);
    for y in 2..=5 {
        assert!(up.contains(&[1, y, 0]), "{up:?}");
        assert!(down.contains(&[1, y, 0]), "{down:?}");
    }
}

#[test]
fn a_hatch_over_a_ladder_is_climbed_through() {
    let mut land = ladder_tower();
    land.fill([-1, 5, -1], [0, 5, 1], &[FULL]);
    land.fill([1, 5, -1], [1, 5, -1], &[FULL]);
    land.fill([1, 5, 1], [1, 5, 1], &[FULL]);
    land.set([1, 5, 0], "minecraft:oak_trapdoor", false, &[HIGH_HATCH]);
    let up = walks(&land, [1, 1, 0], [3, 6, 0]);
    assert!(up.contains(&[1, 5, 0]), "{up:?}");
}

/// A wall across x = 2 with one gap at z = 0.
fn walled(id: &str, open: bool, boxes: &[[f64; 6]]) -> Land {
    let mut land = Land::flat();
    land.fill([2, 1, -12], [2, 3, 12], &[FULL]);
    land.air([2, 1, 0]);
    land.air([2, 2, 0]);
    land.set([2, 1, 0], id, open, boxes);
    if id.ends_with("_door") {
        land.set([2, 2, 0], id, open, boxes);
    }
    land
}

#[test]
fn wooden_doors_are_passed_and_shut_iron_ones_are_not() {
    for (id, open, boxes, ok) in [
        ("minecraft:oak_door", false, SHUT_DOOR, true),
        ("minecraft:oak_door", true, OPEN_DOOR, true),
        ("minecraft:iron_door", true, OPEN_DOOR, true),
        ("minecraft:iron_door", false, SHUT_DOOR, false),
    ] {
        let land = walled(id, open, &[boxes]);
        assert_eq!(land.path([0, 1, 0], [4, 1, 0]).is_some_and(|p| p.contains(&[2, 1, 0])), ok, "{id} {open}");
    }
}

#[test]
fn fence_gates_are_passed_and_fences_are_not() {
    let fenced = |gate: bool| {
        let mut land = Land::flat();
        for z in -12..=12 {
            land.set([2, 1, z], "minecraft:oak_fence", false, &[FENCE]);
        }
        if gate {
            land.set([2, 1, 0], "minecraft:oak_fence_gate", false, &[SHUT_GATE]);
        }
        land
    };
    assert!(fenced(false).path([0, 1, 0], [4, 1, 0]).is_none());
    assert!(walks(&fenced(true), [0, 1, 0], [4, 1, 0]).contains(&[2, 1, 0]));
    assert!(walks(&fenced(true), [4, 1, 0], [0, 1, 0]).contains(&[2, 1, 0]));
}

#[test]
fn carpets_and_trapdoors_lie_on_the_floor() {
    let mut land = Land::flat();
    land.set([1, 1, 0], "minecraft:red_carpet", false, &[CARPET]);
    land.set([2, 1, 0], "minecraft:oak_trapdoor", false, &[LOW_HATCH]);
    land.set([3, 0, 0], "minecraft:oak_trapdoor", false, &[HIGH_HATCH]);
    let read = land.read();
    let mut grid = Grid::new(&read);
    assert_eq!(grid.feet([1, 1, 0]), Some(1.0625));
    assert_eq!(grid.feet([2, 1, 0]), Some(1.1875));
    assert_eq!(grid.feet([3, 1, 0]), Some(1.0));
    walks(&land, [0, 1, 0], [4, 1, 0]);
    walks(&land, [4, 1, 0], [0, 1, 0]);
}

/// A 7x7 hut: door in the south wall, stairs along the west wall, an upper floor at y 4.
fn two_storey_hut() -> Land {
    let mut land = Land::flat();
    land.fill([0, 1, 0], [6, 7, 6], &[FULL]);
    land.fill([1, 1, 1], [5, 3, 5], &[]);
    land.fill([1, 5, 1], [5, 7, 5], &[]);
    for (y, z) in [(1, 4), (2, 3), (3, 2), (4, 1)] {
        land.set([1, y, z], "minecraft:spruce_stairs", false, &stair([0, -1]));
        if y > 1 {
            land.fill([1, 1, z], [1, y - 1, z], &[FULL]);
        }
    }
    for z in 2..=4 {
        land.air([1, 4, z]);
    }
    land.set([3, 1, 6], "minecraft:oak_door", false, &[SHUT_DOOR]);
    land.set([3, 2, 6], "minecraft:oak_door", false, &[SHUT_DOOR]);
    land.set([5, 5, 1], "minecraft:red_bed", false, &[[0.0, 0.0, 0.0, 1.0, 0.5625, 1.0]]);
    land.set([5, 1, 1], "minecraft:chest", false, &[[0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375]]);
    land
}

#[test]
fn a_two_storey_hut_is_walked_up_to_bed_and_down_to_the_chest() {
    let land = two_storey_hut();
    let up = land.path([3, 1, 9], [5, 5, 1]).expect("to the bed");
    for node in [[3, 1, 6], [1, 2, 4], [1, 3, 3], [1, 4, 2]] {
        assert!(up.contains(&node), "{node:?} not in {up:?}");
    }
    let bed = *up.last().unwrap();
    assert!(near(bed, [5, 5, 1]), "{bed:?}");
    let down = land.path([4, 5, 1], [5, 1, 1]).expect("to the chest");
    assert!(down.contains(&[1, 2, 4]), "{down:?}");
    assert!(near(*down.last().unwrap(), [5, 1, 1]), "{down:?}");
}

#[test]
fn danger_and_unloaded_cells_are_never_walked() {
    for id in ["minecraft:lava", "foundry_settlements:event_lava", "minecraft:cactus", "minecraft:fire"] {
        assert_eq!(Cell::of(id, false, &[]).kind, Kind::Danger);
    }
    let mut land = Land::flat();
    for z in -12..=12 {
        land.set([2, 1, z], "minecraft:fire", false, &[]);
    }
    assert!(land.path([0, 1, 0], [4, 1, 0]).is_none());
}

#[test]
fn lava_that_comes_onto_a_planned_route_is_walked_around() {
    let (at, goal) = (mid([0, 1, 0], 1.0), [6, 1, 0]);
    let mut land = Land::flat();
    let mut walker = Walker::default();
    let mut route = |land: &Land, now| match walker.drive(&land.read(), at, goal, now).0 {
        Order::Follow(nodes) => nodes,
        other => panic!("{other:?}"),
    };
    assert_eq!(route(&land, 0)[0], [1, 1, 0]);
    for z in -3..=3 {
        land.set([1, 1, z], "foundry_settlements:event_lava", false, &[]);
    }
    let around = route(&land, 1);
    assert!(around.iter().all(|p| p[0] != 1 || p[2].abs() > 3), "{around:?}");
    assert!(near(*around.last().unwrap(), goal));
}

/// Moves the colonist where the order says, as the game would, until it arrives.
fn follow(land: &Land, walker: &mut Walker, mut at: Vec3, goal: Pos) -> (Vec3, Vec<(Pos, bool)>, bool) {
    let read = land.read();
    let (mut doors, mut climbed) = (Vec::new(), false);
    let mut route: Vec<Pos> = Vec::new();
    for now in 0..600 {
        let (order, toggles) = walker.drive(&read, at, goal, now);
        doors.extend(toggles);
        match order {
            Order::Follow(nodes) => route = nodes,
            Order::Climb(v) => {
                route.clear();
                climbed = true;
                at = [at[0] + v[0], at[1] + v[1], at[2] + v[2]];
                continue;
            }
            Order::Vanilla | Order::Blocked => panic!("no path from {at:?}"),
        }
        if let Some(&next) = route.first() {
            let want = mid(next, Grid::new(&read).feet(next).unwrap());
            let delta = [want[0] - at[0], want[2] - at[2]];
            let len = delta[0].hypot(delta[1]);
            if len <= 0.2 {
                at = want;
                route.remove(0);
            } else {
                at = [at[0] + delta[0] / len * 0.2, want[1], at[2] + delta[1] / len * 0.2];
            }
        }
        if near([at[0].floor() as i32, (at[1] + 0.5).floor() as i32, at[2].floor() as i32], goal) && route.is_empty() {
            break;
        }
    }
    (at, doors, climbed)
}

#[test]
fn the_walker_climbs_a_ladder_up_and_down() {
    let land = ladder_tower();
    let mut walker = Walker::default();
    let (top, _, climbed) = follow(&land, &mut walker, [-1.5, 1.0, 0.5], [3, 6, 0]);
    assert!(climbed && (top[1] - 6.0).abs() < 0.3, "{top:?}");
    let (bottom, _, climbed) = follow(&land, &mut Walker::default(), top, [-2, 1, 0]);
    assert!(climbed && (bottom[1] - 1.0).abs() < 0.3, "{bottom:?}");
}

#[test]
fn the_walker_climbs_a_vine_up_and_down() {
    let land = vine_tower();
    let (top, _, climbed) = follow(&land, &mut Walker::default(), [-1.5, 1.0, 0.5], [3, 6, 0]);
    assert!(climbed && (top[1] - 6.0).abs() < 0.3, "{top:?}");
    let (bottom, _, climbed) = follow(&land, &mut Walker::default(), top, [-2, 1, 0]);
    assert!(climbed && (bottom[1] - 1.0).abs() < 0.3, "{bottom:?}");
}

#[test]
fn the_walker_opens_a_gate_ahead_and_shuts_it_behind() {
    let mut land = Land::flat();
    for z in -12..=12 {
        land.set([2, 1, z], "minecraft:oak_fence", false, &[FENCE]);
    }
    land.set([2, 1, 0], "minecraft:oak_fence_gate", false, &[SHUT_GATE]);
    let (_, doors, _) = follow(&land, &mut Walker::default(), [-1.5, 1.0, 0.5], [6, 1, 0]);
    assert!(doors.contains(&([2, 1, 0], true)), "{doors:?}");
    assert_eq!(doors.last(), Some(&([2, 1, 0], false)), "{doors:?}");
}

#[test]
fn an_open_gate_passed_through_stays_open() {
    let mut land = Land::flat();
    for z in -12..=12 {
        land.set([2, 1, z], "minecraft:oak_fence", false, &[FENCE]);
    }
    land.set([2, 1, 0], "minecraft:oak_fence_gate", true, &[]);
    let (_, doors, _) = follow(&land, &mut Walker::default(), [-1.5, 1.0, 0.5], [6, 1, 0]);
    assert!(doors.is_empty(), "a handler or player holds it open: {doors:?}");
}

#[test]
fn a_gate_stood_in_at_a_stop_is_shut_once_it_is_left() {
    let mut land = Land::flat();
    for z in -12..=12 {
        land.set([2, 1, z], "minecraft:oak_fence", false, &[FENCE]);
    }
    land.set([2, 1, 0], "minecraft:oak_fence_gate", false, &[SHUT_GATE]);
    let mut walker = Walker::default();
    let (_, doors) = walker.drive(&land.read(), [0.5, 1.0, 0.5], [6, 1, 0], 0);
    assert_eq!(doors, [([2, 1, 0], true)]);
    // Stopped inside the gate: nothing to shut yet, and it is not forgotten.
    assert!(walker.release([2.5, 1.0, 0.5]).is_empty());
    assert!(walker.holds_doors());
    let mut stops_again = walker.clone();
    assert_eq!(stops_again.release([3.5, 1.0, 0.5]), [[2, 1, 0]]);
    assert!(!stops_again.holds_doors());
    let (_, doors) = walker.drive(&land.read(), [5.5, 1.0, 0.5], [9, 1, 0], 1);
    assert_eq!(doors, [([2, 1, 0], false)]);
}

/// Five bottom slabs and blocks rising half a block each toward `d`, to a landing three up.
fn slab_stairs(d: [i32; 2]) -> (Land, Vec<Pos>, Pos) {
    let mut land = Land::flat();
    let mut steps = Vec::new();
    let at = |n: i32, y: i32| [d[0] * n, y, d[1] * n];
    for n in 1..=5 {
        let (full, half) = (n / 2, n % 2 == 1);
        if full > 0 {
            land.fill(at(n, 1), at(n, full), &[FULL]);
        }
        if half {
            land.set(at(n, full + 1), "minecraft:oak_slab", false, &[SLAB]);
        }
        steps.push(at(n, full + 1 + i32::from(half)));
    }
    for n in 6..=8 {
        land.fill(at(n, 1), at(n, 3), &[FULL]);
    }
    (land, steps, at(7, 4))
}

#[test]
fn slab_steps_are_walked_up_and_down_in_every_facing() {
    for d in FACINGS {
        let (land, steps, top) = slab_stairs(d);
        for (from, to) in [([0, 1, 0], top), (top, [0, 1, 0])] {
            let path = walks(&land, from, to);
            for step in &steps {
                assert!(path.contains(step), "{d:?} {from:?}: {path:?}");
            }
        }
    }
}

#[test]
fn the_walker_goes_down_stairs_and_slab_steps_in_every_facing() {
    for d in FACINGS {
        for (land, _, top) in [staircase(d), slab_stairs(d)] {
            let from = mid(top, f64::from(top[1]));
            let (at, _, climbed) = follow(&land, &mut Walker::default(), from, [0, 1, 0]);
            assert!(!climbed && (at[1] - 1.0).abs() < 0.3, "{d:?}: {at:?}");
        }
    }
}

#[test]
fn wooden_doors_open_from_both_sides_and_shut_behind() {
    let land = walled("minecraft:oak_door", false, &[SHUT_DOOR]);
    for (from, goal) in [([0, 1, 0], [6, 1, 0]), ([4, 1, 0], [-3, 1, 0])] {
        let (at, doors, _) = follow(&land, &mut Walker::default(), mid(from, 1.0), goal);
        assert!((at[0] - f64::from(goal[0])).abs() < 2.0, "{at:?}");
        assert!(doors.contains(&([2, 1, 0], true)), "{from:?}: {doors:?}");
        assert_eq!(doors.last(), Some(&([2, 1, 0], false)), "{from:?}: {doors:?}");
    }
}

#[test]
fn a_door_found_open_is_shut_behind_once_passed_through() {
    let land = walled("minecraft:oak_door", true, &[[0.0, 0.0, 0.0, 1.0, 1.0, 0.1875]]);
    let (at, doors, _) = follow(&land, &mut Walker::default(), mid([0, 1, 0], 1.0), [6, 1, 0]);
    assert!((at[0] - 6.0).abs() < 2.0, "{at:?}");
    assert_eq!(doors.last(), Some(&([2, 1, 0], false)), "{doors:?}");
}

/// Two floors four apart in a 7x7 shell, joined only by a ladder on the north wall through a hole,
/// capped by `hatch` when given.
fn ladder_hut(hatch: Option<[f64; 6]>) -> Land {
    let mut land = Land::flat();
    land.fill([0, 1, 0], [6, 7, 6], &[FULL]);
    land.fill([1, 1, 1], [5, 3, 5], &[]);
    land.fill([1, 5, 1], [5, 7, 5], &[]);
    for y in 1..=4 {
        land.set([3, y, 1], "minecraft:ladder", false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 0.1875]]);
    }
    if let Some(boxes) = hatch {
        land.set([3, 4, 1], "minecraft:oak_trapdoor", false, &[boxes]);
    }
    land
}

#[test]
fn a_ladder_through_a_floor_is_climbed_down_as_well_as_up() {
    for hatch in [None, Some(HIGH_HATCH)] {
        let land = ladder_hut(hatch);
        let (top, _, climbed) = follow(&land, &mut Walker::default(), [1.5, 1.0, 4.5], [5, 5, 4]);
        assert!(climbed && (top[1] - 5.0).abs() < 0.3, "up {hatch:?}: {top:?}");
        let (bottom, _, climbed) = follow(&land, &mut Walker::default(), top, [1, 1, 4]);
        assert!(climbed && (bottom[1] - 1.0).abs() < 0.3, "down {hatch:?}: {bottom:?}");
    }
}

/// Reproduces #187: 4-high pillar with ladders on its west face and a closed bottom-half trapdoor above the top ladder.
#[test]
fn closed_trapdoor_above_ladder_is_opened_climbed_through_and_closed_behind() {
    let mut land = Land::default();
    land.fill([8, 99, 6], [16, 99, 12], &[FULL]);
    land.fill([13, 100, 8], [13, 103, 8], &[FULL]);
    land.fill([13, 103, 8], [15, 103, 10], &[FULL]);
    for y in 100..=103 {
        land.set([12, y, 8], "minecraft:ladder", false, &[[0.8125, 0.0, 0.0, 1.0, 1.0, 1.0]]);
    }
    let hatch = [12, 104, 8];
    land.set(hatch, "minecraft:oak_trapdoor", false, &[LOW_HATCH]);

    let up = walks(&land, [10, 100, 8], [14, 104, 9]);
    assert!(up.contains(&hatch), "path must pass through trapdoor {hatch:?}: {up:?}");

    // Simulate climbing with trapdoor collision: shut blocks head above 104.0, open blocks east face at y < 105.0.
    let mut open = false;
    let mut walker = Walker::default();
    let mut at = [10.5, 100.0, 8.5];
    let mut doors = Vec::new();
    let mut route: Vec<Pos> = Vec::new();
    for now in 0..600 {
        let cur_open = open;
        let read = |p: Pos| {
            if p == hatch && cur_open {
                Cell::of("minecraft:oak_trapdoor", true, &[[0.8125, 0.0, 0.0, 1.0, 1.0, 1.0]])
            } else {
                land.0.get(&p).copied().unwrap_or(Cell::AIR)
            }
        };
        let (order, toggles) = walker.drive(&read, at, [14, 104, 9], now);
        for (p, state) in toggles {
            if p == hatch {
                open = state;
            }
            doors.push((p, state));
        }
        match order {
            Order::Follow(nodes) => route = nodes,
            Order::Climb(v) => {
                route.clear();
                let mut nx = at[0] + v[0];
                let mut ny = at[1] + v[1];
                let nz = at[2] + v[2];
                // Closed bottom hatch at y=104 stops head (ny + HEIGHT) at 104.0.
                if !open && at[0].floor() as i32 == 12 && at[2].floor() as i32 == 8 && ny + HEIGHT > 104.0 {
                    ny = (104.0 - HEIGHT).max(at[1]);
                }
                // Open west-facing hatch stands on the east face (x = 12.8125..13.0, y = 104..105).
                if open && ny < 105.0 - EPS && nx + 0.3 > 12.8125 && at[0] < 12.8125 && at[2].floor() as i32 == 8 {
                    nx = 12.8125 - 0.3;
                }
                at = [nx, ny, nz];
                continue;
            }
            Order::Vanilla | Order::Blocked => panic!("no path from {at:?}"),
        }
        if let Some(&next) = route.first() {
            let want = mid(next, Grid::new(&read).feet(next).unwrap());
            let delta = [want[0] - at[0], want[2] - at[2]];
            let len = delta[0].hypot(delta[1]);
            if len <= 0.2 {
                at = want;
                route.remove(0);
            } else {
                at = [at[0] + delta[0] / len * 0.2, want[1], at[2] + delta[1] / len * 0.2];
            }
        }
        if near([at[0].floor() as i32, (at[1] + 0.5).floor() as i32, at[2].floor() as i32], [14, 104, 9]) && route.is_empty() {
            break;
        }
    }
    assert!((at[1] - 104.0).abs() < 0.3 && (at[0] - 14.5).abs() < 1.5, "stuck at {at:?}, doors={doors:?}");
    assert!(doors.contains(&(hatch, true)), "trapdoor was never opened: {doors:?}");
    assert_eq!(doors.last(), Some(&(hatch, false)), "trapdoor was not closed behind: {doors:?}");

    let (bottom, down_doors, climbed) = follow(&land, &mut Walker::default(), at, [10, 100, 8]);
    assert!(climbed && (bottom[1] - 100.0).abs() < 0.3, "down: {bottom:?}");
    assert!(down_doors.contains(&(hatch, true)), "down: trapdoor not opened: {down_doors:?}");
    assert_eq!(down_doors.last(), Some(&(hatch, false)), "down: trapdoor not closed behind: {down_doors:?}");
}

#[test]
fn the_path_is_handed_over_every_tick_since_the_game_may_replace_it() {
    let land = Land::flat();
    let read = land.read();
    let mut walker = Walker::default();
    let first = walker.drive(&read, [0.5, 1.0, 0.5], [6, 1, 0], 0).0;
    assert!(matches!(first, Order::Follow(_)), "{first:?}");
    let after = walker.drive(&read, [0.5, 1.0, 2.5], [6, 1, 0], 1).0;
    assert!(matches!(after, Order::Follow(_)), "{after:?}");
}

#[test]
fn progress_counts_only_new_ground_along_the_path() {
    let (land, _, top) = staircase([0, -1]);
    let read = land.read();
    let mut walker = Walker::default();
    let start = [0.5, 1.0, 0.5];
    walker.drive(&read, start, top, 100);
    assert_eq!(walker.progressed(), Some(100));
    walker.drive(&read, [0.5, 2.0, -0.5], top, 130);
    assert_eq!(walker.progressed(), Some(130));
    walker.repath();
    walker.drive(&read, start, top, 200);
    walker.drive(&read, [0.5, 2.0, -0.5], top, 230);
    assert_eq!(walker.progressed(), Some(130), "the same stretch again is not progress");
    assert_eq!(walker.end(), Some(mid(top, 6.0)));
}

#[test]
fn a_goal_beyond_one_search_is_walked_in_stretches() {
    let mut land = Land::default();
    land.fill([0, 0, 0], [3000, 0, 0], &[FULL]);
    let read = land.read();
    let path = find(&read, [0.5, 1.0, 0.5], [3000, 1, 0]).expect("a first stretch");
    assert!(!path.complete && path.nodes.len() > 100, "{}", path.nodes.len());
    let mut walker = Walker::default();
    walker.drive(&read, [0.5, 1.0, 0.5], [3000, 1, 0], 0);
    assert_eq!(walker.end(), None);
}

#[test]
fn a_goal_with_no_way_leaves_the_game_to_walk() {
    let mut land = Land::flat();
    land.fill([4, 1, -2], [4, 3, 2], &[FULL]);
    land.fill([8, 1, -2], [8, 3, 2], &[FULL]);
    land.fill([5, 1, -2], [7, 3, -2], &[FULL]);
    land.fill([5, 1, 2], [7, 3, 2], &[FULL]);
    land.fill([4, 4, -2], [8, 4, 2], &[FULL]);
    let read = land.read();
    let mut walker = Walker::default();
    assert_eq!(walker.drive(&read, [0.5, 1.0, 0.5], [6, 1, 0], 0).0, Order::Vanilla);
    assert_eq!((walker.progressed(), walker.end()), (None, None));
}

#[test]
fn a_shut_iron_trapdoor_over_a_ladder_is_climbed_through_and_asked_to_open() {
    let mut land = Land::default();
    land.fill([8, 99, 6], [16, 99, 12], &[FULL]);
    land.fill([13, 100, 8], [13, 103, 8], &[FULL]);
    land.fill([13, 103, 8], [15, 103, 10], &[FULL]);
    for y in 100..=103 {
        land.set([12, y, 8], "minecraft:ladder", false, &[[0.8125, 0.0, 0.0, 1.0, 1.0, 1.0]]);
    }
    let hatch = [12, 104, 8];
    land.0.insert(hatch, Cell { kind: Kind::Iron, solid: Some((0.0, 0.1875)), shut: true });
    assert!(walks(&land, [10, 100, 8], [14, 104, 9]).contains(&hatch));
    let mut walker = Walker::default();
    walker.drive(&land.read(), [12.5, 103.0, 8.5], [14, 104, 9], 0);
    assert!(walker.take_knocks().contains(&hatch));
    let mut floor = Land::flat();
    floor.0.insert([3, 1, 0], Cell { kind: Kind::Iron, solid: Some((0.0, 0.1875)), shut: true });
    let mut walker = Walker::default();
    walker.drive(&floor.read(), [0.5, 1.0, 0.5], [6, 1, 0], 0);
    assert!(walker.take_knocks().is_empty());
}

fn iron_wall(controlled: bool) -> Land {
    let mut land = Land::flat();
    for z in -12..=12 {
        land.fill([2, 1, z], [2, 2, z], &[FULL]);
    }
    for y in [1, 2] {
        land.set([2, y, 0], "minecraft:iron_door", false, &[SHUT_DOOR]);
        if controlled {
            land.0.insert([2, y, 0], Cell::CONTROLLED_IRON_DOOR);
        }
    }
    land
}

#[test]
fn a_shut_iron_door_with_a_control_is_walked_through_and_asked_to_open() {
    let walled = iron_wall(false);
    assert!(walled.path([0, 1, 0], [4, 1, 0]).is_none_or(|p| !p.contains(&[2, 1, 0])));
    let land = iron_wall(true);
    assert!(land.path([0, 1, 0], [4, 1, 0]).is_some_and(|p| p.contains(&[2, 1, 0])));
    let mut walker = Walker::default();
    let read = land.read();
    let mut knocked = false;
    for t in 0..4u32 {
        walker.drive(&read, [0.5 + f64::from(t) * 0.3, 1.0, 0.5], [4, 1, 0], u64::from(t));
        knocked |= walker.take_knocks().contains(&[2, 1, 0]);
    }
    assert!(knocked);
}

fn gap2(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn pickup_center(p: Pos) -> Vec3 {
    mid(p, f64::from(p[1]))
}

#[test]
fn pickup_spot_prefers_safe_margin_over_outer_rim_and_still_uses_ledge_rim() {
    let loose = [5.5, 1.0, 0.5];
    let land = Land::flat();
    let (stand, _) = pickup_spot(&land.read(), mid([0, 1, 0], 1.0), loose, [0, 1, 0], Traversal::default());
    let stand = stand.expect("open ground has a stand cell");
    assert!(gap2(pickup_center(stand), loose) <= 4.41, "rim cell {stand:?} chosen on open ground");

    let mut ledge = Land::default();
    ledge.fill([0, 0, 0], [2, 0, 0], &[FULL]);
    let loose = [5.2, 1.0, 0.5];
    let (stand, _) = pickup_spot(&ledge.read(), mid([0, 1, 0], 1.0), loose, [0, 1, 0], Traversal::default());
    assert_eq!(stand, Some([2, 1, 0]));
    assert!(gap2(pickup_center([2, 1, 0]), loose) > 4.41);
}

/// A floor wide enough for a walk of twenty with a road beside the straight way.
fn road_land(road_z: i32, road: bool) -> (Vec<Pos>, Vec<Pos>) {
    let mut land = Land::default();
    land.fill([-2, 0, -12], [22, 0, 12], &[FULL]);
    let cost = move |p: Pos| if road && p[2] == road_z { 2.0 / 3.0 } else { 1.0 };
    let (read, at) = (land.read(), mid([0, 1, 0], 1.0));
    let path = find_on_roads(&read, Some(&cost), at, [20, 1, 0], Traversal::default()).unwrap();
    assert!(path.complete);
    let on_road = path.nodes.iter().copied().filter(|p| p[2] == road_z).collect();
    (path.nodes, on_road)
}

#[test]
fn a_path_takes_a_road_beside_it() {
    let (nodes, on_road) = road_land(3, true);
    assert!(on_road.len() >= 10, "{nodes:?}");
    assert_eq!(nodes.last(), Some(&[20, 1, 0]), "it leaves the road for its target");
    assert!(road_land(3, false).1.is_empty());
}

#[test]
fn a_road_too_far_off_is_left_alone() {
    let (nodes, on_road) = road_land(11, true);
    assert!(on_road.is_empty(), "{nodes:?}");
}

#[test]
fn without_road_preference_the_path_is_straight() {
    let mut land = Land::default();
    land.fill([-2, 0, -12], [22, 0, 12], &[FULL]);
    let path = find_on_roads(&land.read(), None, mid([0, 1, 0], 1.0), [20, 1, 0], Traversal::default()).unwrap();
    assert!(path.nodes.iter().all(|p| p[2] == 0), "{:?}", path.nodes);
}

#[test]
fn a_long_way_without_roads_still_arrives() {
    let read = |p: Pos| if p[1] == 0 { Cell { solid: Some((0.0, 1.0)), ..Cell::AIR } } else { Cell::AIR };
    let path = find_on_roads(&read, Some(&|_| 1.0), [0.5, 1.0, 0.5], [150, 1, 0], Traversal::default()).unwrap();
    assert!(path.complete);
}

#[test]
fn a_walker_plans_again_when_road_preference_changes() {
    let mut land = Land::default();
    land.fill([-2, 0, -12], [22, 0, 12], &[FULL]);
    let cost = |p: Pos| if p[2] == 3 { 2.0 / 3.0 } else { 1.0 };
    let (read, at) = (land.read(), mid([0, 1, 0], 1.0));
    let mut walker = Walker::default();
    let z = |order: &Order| match order {
        Order::Follow(nodes) => nodes.iter().map(|p| p[2]).max(),
        _ => None,
    };
    let (plain, _) = walker.drive_on_roads(&read, None, at, [20, 1, 0], 0, Traversal::default());
    let (roads, _) = walker.drive_on_roads(&read, Some(&cost), at, [20, 1, 0], 1, Traversal::default());
    assert_eq!((z(&plain), z(&roads)), (Some(0), Some(3)));
}

#[test]
fn a_walker_keeps_inside_its_area_while_a_way_inside_exists() {
    use crate::core::areas::{Cells, Cuboid};
    let land = Land::flat();
    let (from, to) = ([-6, 1, 0], [6, 1, 0]);
    // A bent area: down, across and up again.
    let bent = Cells::default().with(Cuboid(-6, 0, 0, -5, 3, 8)).with(Cuboid(-6, 0, 7, 6, 3, 8)).with(Cuboid(5, 0, 0, 6, 3, 8));
    let walk = |cells: &Cells| find_within(&land.read(), None, cells, mid(from, 1.0), to, Traversal::default());
    let path = walk(&bent).expect("a way inside");
    assert!(path.nodes.iter().all(|p| bent.contains(*p)), "{:?}", path.nodes);
    let cut = bent.without(Cuboid(0, 0, 7, 0, 3, 8));
    assert!(walk(&cut).is_none());

    let mut walker = Walker::default();
    let shared = std::sync::Arc::new(bent.clone());
    walker.keep_in(Some(shared));
    let at = mid(from, 1.0);
    walker.drive(&land.read(), at, to, 0);
    assert!(walker.nodes.iter().all(|p| bent.contains(*p)) && walker.nodes.last() == Some(&to), "{:?}", walker.nodes);
    // No way inside: it still gets there.
    walker.keep_in(Some(std::sync::Arc::new(cut)));
    walker.drive(&land.read(), at, to, 100);
    assert_eq!(walker.nodes.last(), Some(&to));
}
