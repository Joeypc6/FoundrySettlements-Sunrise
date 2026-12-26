use super::*;
use crate::core::rooms::{Hint, Role, Room, RoomBook, Stats};
use std::collections::HashMap;

fn near(a: f32, b: f32, eps: f32) {
    assert!((a - b).abs() <= eps, "{a} vs {b}");
}

fn clim(t: f32, time: u64) -> Climate {
    Climate { biome_t: t, frozen: false, raining: false, day_time: time, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

/// The calibration room: sum w 92.8 (25 roof + 20 stone faces x 3.4 x 0.6 + 27 door), volume 75, all outdoor.
fn calib(extra: Vec<(Pos, Source)>) -> Thermal {
    let mut sinks = vec![Sink { w: 25.0, target: Target::Outdoor }, Sink { w: 20.0 * 3.4 * 0.6, target: Target::Outdoor }, Sink { w: 27.0, target: Target::Outdoor }];
    sinks.shrink_to_fit();
    Thermal { sinks, volume: 75, sources: extra, last: 0 }
}

fn no_others(_: Pos) -> Option<f32> {
    None
}

fn run(th: &Thermal, mut t: f32, outdoor: f32, passes: u32, people: u32, on: &dyn Fn(Pos, Source) -> bool) -> f32 {
    for _ in 0..passes {
        t = step(t, th, outdoor, &no_others, on, people);
    }
    t
}

#[test]
fn base_c_table() {
    near(base_c(-0.5), -25.0, 1e-4);
    near(base_c(0.0), -10.0, 1e-4);
    near(base_c(0.8), 17.0, 1e-4);
    near(base_c(2.0), 40.0, 1e-4);
    near(base_c(1.4), 28.5, 1e-3);
    near(base_c(-2.0), -25.0, 1e-4);
    near(base_c(3.0), 40.0, 1e-4);
}

#[test]
fn outdoor_day_swing() {
    near(outdoor_c(&clim(0.8, 8000)), 23.0, 1e-3);
    near(outdoor_c(&clim(0.8, 20000)), 11.0, 1e-3);
    near(outdoor_c(&clim(0.8, 2000)), 17.0, 1e-3);
    near(outdoor_c(&clim(0.8, 6000)), 22.2, 0.05);
    near(outdoor_c(&clim(0.25, 20000)), -7.6, 0.1);
    near(outdoor_c(&clim(2.0, 6000)), 45.2, 0.05);
    near(outdoor_c(&Climate { raining: true, ..clim(0.8, 8000) }), 19.0, 1e-3);
    near(outdoor_c(&Climate { frozen: true, ..clim(0.8, 8000) }), 15.0, 1e-3);
    near(outdoor_c(&Climate { y: 180, ..clim(0.8, 8000) }), 23.0 - 6.5, 1e-3);
    near(outdoor_c(&Climate { dim: Dim::Nether, ..clim(0.8, 8000) }), 45.0, 1e-6);
    near(outdoor_c(&Climate { dim: Dim::End, ..clim(0.8, 20000) }), -20.0, 1e-6);
    // The day repeats.
    near(outdoor_c(&clim(0.8, 8000 + 24000 * 3)), 23.0, 1e-3);
}

#[test]
fn room_equalises_to_outdoor() {
    let th = calib(vec![]);
    let t30 = run(&th, 21.0, 0.0, 30, 0, &|_, _| true);
    assert!(t30 > 7.5 && t30 < 8.5, "{t30}");
    near(run(&th, 21.0, 0.0, 200, 0, &|_, _| true), 0.0, 0.1);
}

#[test]
fn thick_roof_only_cools() {
    let th = Thermal { sinks: vec![Sink { w: 25.0, target: Target::Cool15 }], volume: 75, sources: vec![], last: 0 };
    near(run(&th, 5.0, 40.0, 50, 0, &|_, _| true), 5.0, 1e-5);
    let t = run(&th, 30.0, 40.0, 10, 0, &|_, _| true);
    assert!(t < 30.0 && t > 15.0, "{t}");
    assert!(run(&th, 30.0, 40.0, 1000, 0, &|_, _| true) < 15.1);
}

#[test]
fn ground_exchanges_both_ways() {
    let th = Thermal { sinks: vec![Sink { w: 1.7, target: Target::Ground15 }], volume: 10, sources: vec![], last: 0 };
    assert!(step(5.0, &th, 40.0, &no_others, &|_, _| true, 0) > 5.0);
    assert!(step(25.0, &th, -40.0, &no_others, &|_, _| true, 0) < 25.0);
}

#[test]
fn campfire_equilibrium_capped() {
    let th = calib(vec![([0, 0, 0], Source::Campfire)]);
    let t = run(&th, 0.0, 0.0, 400, 0, &|_, _| true);
    assert!(t > 23.0 && t < 25.0, "{t}");
    let hot = run(&th, 40.0, 40.0, 400, 0, &|_, _| true);
    near(hot, 40.0, 0.1); // no heat added above 30 C: it just follows the outdoor temperature
    // At 30 C and above the fire adds nothing (outdoor equal: no loss either); just below it adds 60/75.
    near(step(30.0, &th, 30.0, &no_others, &|_, _| true, 0), 30.0, 1e-4);
    near(step(29.0, &th, 29.0, &no_others, &|_, _| true, 0), 29.8, 1e-4);
    // A furnace that is off adds nothing.
    let f = calib(vec![([0, 0, 0], Source::Furnace)]);
    near(run(&f, 10.0, 10.0, 5, 0, &|_, _| false), 10.0, 1e-4);
}

#[test]
fn fireplace_thermostat() {
    let th = calib(vec![([0, 0, 0], Source::Fireplace)]);
    // 126/75 = 1.68 per pass below 21 C.
    near(step(10.0, &th, 10.0, &no_others, &|_, _| true, 0), 11.68, 1e-3);
    // At/after 21 C it adds nothing (outdoor 21 keeps the loss at zero).
    near(step(21.0, &th, 21.0, &no_others, &|_, _| true, 0), 21.0, 1e-4);
    near(step(25.0, &th, 25.0, &no_others, &|_, _| true, 0), 25.0, 1e-4);
    // In a cold room it settles near the thermostat: it can overshoot by less than one pass.
    let t = run(&th, 0.0, 0.0, 300, 0, &|_, _| true);
    assert!(t > 20.0 && t < 21.0 + 1.68, "{t}");
}

#[test]
fn colonist_heat_small() {
    let th = calib(vec![]);
    near(step(0.0, &th, 0.0, &no_others, &|_, _| true, 1), 0.1, 1e-4);
    near(run(&th, 0.0, 0.0, 600, 3, &|_, _| true), 9.0, 0.1);
    // Stops at 40 C.
    near(step(40.0, &th, 40.0, &no_others, &|_, _| true, 3), 40.0, 1e-4);
}

#[test]
fn ice_cools_down_to_its_floor() {
    let th = calib(vec![([0, 0, 0], Source::PackedIce)]);
    // -10/75 per pass while above -2 C.
    near(step(10.0, &th, 10.0, &no_others, &|_, _| true, 0), 10.0 - 10.0 / 75.0, 1e-4);
    let t = run(&th, 10.0, 10.0, 2000, 0, &|_, _| true);
    assert!(t >= -2.0 - 1e-3 && t < 10.0 - 1.0, "{t}");
    // At its floor it adds nothing more.
    near(step(-2.0, &th, -2.0, &no_others, &|_, _| true, 0), -2.0, 1e-4);
    let b = calib(vec![([0, 0, 0], Source::BlueIce)]);
    assert!(run(&b, 10.0, 10.0, 3000, 0, &|_, _| true) < run(&th, 10.0, 10.0, 3000, 0, &|_, _| true));
}

#[test]
fn neighbour_room_target() {
    // Two rooms share a wall: each is the other's target.
    let a = Thermal { sinks: vec![Sink { w: 10.0, target: Target::Room([1, 0, 0]) }], volume: 10, sources: vec![], last: 0 };
    let b = Thermal { sinks: vec![Sink { w: 10.0, target: Target::Room([0, 0, 0]) }], volume: 10, sources: vec![], last: 0 };
    let (mut ta, mut tb) = (20.0f32, 0.0f32);
    for _ in 0..20 {
        let (na, nb) = (step(ta, &a, -50.0, &|_| Some(tb), &|_, _| true, 0), step(tb, &b, -50.0, &|_| Some(ta), &|_, _| true, 0));
        assert!(na < ta && nb > tb);
        near(na + nb, ta + tb, 1e-3); // equal weights, equal volumes: the sum is kept
        ta = na;
        tb = nb;
    }
    // No such room: the sink follows the outdoor temperature.
    near(step(10.0, &a, 0.0, &no_others, &|_, _| true, 0), 10.0 - 0.027 * 10.0 * 10.0 / 10.0, 1e-4);
}

fn rm(cell: Pos, th: Thermal) -> Room {
    Room {
        building: 1,
        role: Role::Room,
        cells: std::sync::Arc::new([cell].into()),
        floor: 1,
        doors: vec![],
        beds: vec![],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Stats::default(),
        hint: Hint::default(),
        min: cell,
        max: cell,
        t_c: None,
        thermal: th,
    }
}

#[test]
fn budget() {
    let mut book = RoomBook::default();
    for i in 0..20 {
        book.rooms.push(rm([i * 4, 0, 0], calib(vec![])));
    }
    let out = |_: &Room| Some(10.0);
    let none = |_: &Room| 0;
    let on = |_: Pos, _: Source| true;
    let mut stepped = 0;
    for k in 0..5 {
        assert_eq!(book.update_thermal(1000 + k, 4, &out, &none, &on), 4);
        stepped += 4;
    }
    assert_eq!(stepped, 20);
    // Every room was reached once (all got a temperature) and none twice: a call before 120 ticks do nothing.
    assert!(book.rooms.iter().all(|r| r.t_c == Some(10.0)));
    assert_eq!(book.update_thermal(1010, 4, &out, &none, &on), 0);
    assert_eq!(book.update_thermal(1000 + 120 + 4, 4, &out, &none, &on), 4);
}

#[test]
fn rooms_without_climate_are_left_alone() {
    let mut book = RoomBook::default();
    book.rooms.push(rm([0, 0, 0], calib(vec![])));
    assert_eq!(book.update_thermal(500, 4, &|_| None, &|_| 0, &|_, _| true), 0);
    assert_eq!(book.rooms[0].t_c, None);
}

struct Grid(HashMap<Pos, &'static str>);

impl Grid {
    fn probe(&self, p: Pos) -> Result<Probe, ()> {
        Ok(match self.0.get(&p) {
            Some(id) => Probe { solid: !id.ends_with("campfire") && !id.ends_with("ice"), id: Some((*id).into()) },
            None => Probe { solid: false, id: None },
        })
    }
}

/// A 5x5x1 room at y=1..1 with walls, `roof` layers over it, the floor below.
fn hut(roof: i32, wall: &'static str) -> (HashSet<Pos>, Grid) {
    let mut g = HashMap::new();
    let mut cells = HashSet::new();
    for x in 0..5 {
        for z in 0..5 {
            cells.insert([x, 1, z]);
            g.insert([x, 0, z], "minecraft:stone");
            for k in 0..roof {
                g.insert([x, 2 + k, z], "minecraft:stone_bricks");
            }
        }
    }
    for i in -1..=5 {
        for (x, z) in [(i, -1), (i, 5), (-1, i), (5, i)] {
            g.insert([x, 1, z], wall);
        }
    }
    (cells, Grid(g))
}

#[test]
fn collect_matches_the_calibration_room() {
    let (cells, g) = hut(1, "minecraft:stone_bricks");
    let th = collect(&cells, &[[2, 1, -1]], &mut |p| g.probe(p)).unwrap();
    assert_eq!(th.volume, 25);
    let sum: f32 = th.sinks.iter().map(|s| s.w).sum();
    near(sum, 25.0 + 20.0 * 3.4 * 0.6 + 27.0, 1e-3);
    assert_eq!(th.sinks.iter().filter(|s| s.target == Target::Outdoor).count(), 25);
    assert_eq!(th.sinks.iter().filter(|s| matches!(s.target, Target::Door(_))).count(), 1);
    assert!(th.sinks.iter().all(|s| s.target != Target::Cool15));
}

#[test]
fn collect_sees_thick_roofs_double_walls_materials_and_sources() {
    let (cells, g) = hut(4, "minecraft:white_wool");
    let th = collect(&cells, &[], &mut |p| g.probe(p)).unwrap();
    assert_eq!(th.sinks.iter().filter(|s| s.target == Target::Cool15).count(), 25);
    near(th.sinks.iter().filter(|s| matches!(s.target, Target::Room(_))).map(|s| s.w).sum::<f32>(), 20.0 * 3.4 * 0.5, 1e-3);
    // A second wall layer behind each face: weight 1.7.
    let (cells, mut g) = hut(1, "minecraft:stone_bricks");
    for i in -2..=6 {
        for (x, z) in [(i, -2), (i, 6), (-2, i), (6, i)] {
            g.0.insert([x, 1, z], "minecraft:stone_bricks");
        }
    }
    let th = collect(&cells, &[], &mut |p| g.probe(p)).unwrap();
    near(th.sinks.iter().filter(|s| matches!(s.target, Target::Room(_))).map(|s| s.w).sum::<f32>(), 20.0 * 1.7 * 0.6, 1e-3);
    // Inside heaters and ice are found.
    let (cells, mut g) = hut(1, "minecraft:stone_bricks");
    g.0.insert([1, 1, 1], "minecraft:campfire");
    g.0.insert([2, 1, 1], "minecraft:packed_ice");
    g.0.insert([3, 1, 1], "minecraft:furnace");
    let th = collect(&cells, &[], &mut |p| g.probe(p)).unwrap();
    assert!(th.sources.contains(&([1, 1, 1], Source::Campfire)));
    assert!(th.sources.contains(&([2, 1, 1], Source::PackedIce)));
    assert!(th.sources.contains(&([3, 1, 1], Source::Furnace)));
}

#[test]
fn buried_room_uses_the_ground() {
    let (cells, mut g) = hut(4, "minecraft:dirt");
    for i in -2..=6 {
        for (x, z) in [(i, -2), (i, 6), (-2, i), (6, i)] {
            g.0.insert([x, 1, z], "minecraft:dirt");
        }
    }
    let th = collect(&cells, &[], &mut |p| g.probe(p)).unwrap();
    assert_eq!(th.sinks.iter().filter(|s| s.target == Target::Ground15).count(), 20);
}

#[test]
fn unloaded_probe_fails() {
    let (cells, _) = hut(1, "minecraft:stone");
    assert!(collect(&cells, &[], &mut |_| Err(())).is_err());
}

#[test]
fn sources_by_block() {
    assert_eq!(Source::of_block("minecraft:soul_campfire"), Some(Source::Campfire));
    assert_eq!(Source::of_block("minecraft:blast_furnace"), Some(Source::Furnace));
    assert_eq!(Source::of_block("foundry_settlements:fireplace"), Some(Source::Fireplace));
    assert_eq!(Source::of_block("minecraft:stone"), None);
}
