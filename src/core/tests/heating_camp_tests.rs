//! TS1 engine wiring at camp level: a fireplace in a room burns its fuel against a fake climate, the
//! planner asks for refills, and the refill job's stages feed the fireplace.

use super::*;
use crate::core::heating::{COAL_TICKS, REFILL_BELOW};
use crate::core::jobs::{Action, Detail};
use crate::core::rooms::{Hint, Role, Room, Stats};
use crate::core::temperature::{Climate, Dim, Sink, Source, Target, Thermal, outdoor_c};
use std::collections::HashSet;

const FIRE: Pos = [3, 64, 3];

/// A cold plains night: biome temperature 0.0 (-10 C) at tick 20000 (swing -6): -16 C outdoors.
fn cold() -> Climate {
    Climate { biome_t: 0.0, frozen: false, raining: false, day_time: 20_000, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

/// The calibration room (75 cells, sum w 92.8, all outdoors) holding the fireplace.
fn hearth_room() -> Room {
    let cells: HashSet<Pos> = (0..5).flat_map(|x| (0..5).flat_map(move |z| (0..3).map(move |y| [x, 64 + y, z]))).collect();
    let thermal = Thermal {
        sinks: vec![Sink { w: 25.0, target: Target::Outdoor }, Sink { w: 20.0 * 3.4 * 0.6, target: Target::Outdoor }, Sink { w: 27.0, target: Target::Outdoor }],
        volume: 75,
        sources: vec![(FIRE, Source::Fireplace)],
        last: 0,
    };
    Room {
        building: 1,
        role: Role::Room,
        cells: cells.into(),
        floor: 25,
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
        min: [0, 64, 0],
        max: [4, 66, 4],
        t_c: None,
        thermal,
    }
}

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    m.climate = Some(cold());
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    camp.rt.rooms.rooms.push(hearth_room());
    // The colonist stands far away: no body heat in the room.
    m.pos.insert(camp.colonists[0].id, [60.0, 64.0, 60.0]);
    (m, camp)
}

fn pass(camp: &mut Camp, m: &mut Mock) {
    m.time += 120;
    camp.update_thermal(m);
}

#[test]
fn a_room_starts_at_the_outdoor_temperature() {
    let (mut m, mut camp) = setup();
    pass(&mut camp, &mut m);
    let t = camp.rt.rooms.rooms[0].t_c.unwrap();
    assert!((t - outdoor_c(&cold())).abs() < 1e-3, "{t}");
    assert_eq!(camp.temp_at(&m, [2, 64, 2]), Some(t));
    // Outside every room the outdoor temperature answers.
    assert_eq!(camp.temp_at(&m, [40, 64, 40]), Some(outdoor_c(&cold())));
}

#[test]
fn a_fuelled_fireplace_warms_the_room_and_burns_one_coal_in_100_passes() {
    let (mut m, mut camp) = setup();
    pass(&mut camp, &mut m);
    let start = camp.rt.rooms.rooms[0].t_c.unwrap();
    assert!(camp.heating.add_fuel(FIRE, "minecraft:coal", 1));
    let mut peak = start;
    for _ in 0..100 {
        pass(&mut camp, &mut m);
        let t = camp.rt.rooms.rooms[0].t_c.unwrap();
        assert!(t <= 21.0 + 126.0 / 75.0, "thermostat holds: {t}");
        peak = peak.max(t);
    }
    assert!(peak > start + 8.0, "the fire warms the room: {start} -> {peak}");
    // It only burns while the room is below 21 C: the thermostat idles it for the passes at 21.
    let left = camp.heating.fuel_left(FIRE);
    assert!(left < COAL_TICKS - 60 * 120 && left > 0, "most of the coal burnt, not all: {left} left");
    assert_eq!((COAL_TICKS - left) % 120, 0);
    // Out of fuel: the room falls back toward the outdoor temperature.
    for _ in 0..200 {
        pass(&mut camp, &mut m);
    }
    assert!(camp.rt.rooms.rooms[0].t_c.unwrap() < peak - 5.0);
}

#[test]
fn rooms_without_a_climate_keep_no_temperature() {
    let (mut m, mut camp) = setup();
    m.climate = None;
    pass(&mut camp, &mut m);
    assert_eq!(camp.rt.rooms.rooms[0].t_c, None);
    assert_eq!(camp.temp_at(&m, [2, 64, 2]), None);
}

#[test]
fn low_fireplaces_are_refilled_from_stock_and_the_job_feeds_them() {
    let (mut m, mut camp) = setup();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 4);
    // Establish the stockpile the way the planner does, then keep our room.
    camp.plan(&m);
    camp.rt.rooms.rooms.clear();
    camp.rt.rooms.rooms.push(hearth_room());
    let mut board = Vec::new();
    camp.plan_heating(&m, &mut board);
    assert_eq!(board.len(), 1, "an empty fireplace asks for fuel: {board:?}");
    assert_eq!(board[0].detail, Detail::Refuel { fuel: "minecraft:coal".into() });
    // Well fuelled: nothing to do.
    camp.heating.add_fuel(FIRE, "minecraft:coal", 1);
    assert!(camp.heating.fuel_left(FIRE) >= REFILL_BELOW);
    let mut board = Vec::new();
    camp.plan_heating(&m, &mut board);
    assert!(board.is_empty());
    // The stages take a coal from the stockpile and feed the fireplace.
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.stage_refuel(FIRE, "minecraft:coal", &m, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert!(matches!(stages[0].action, Action::Take { ref item, count: 1, .. } if item == "minecraft:coal"));
    assert!(matches!(stages[1].action, Action::Refuel { pos: FIRE, .. }));
    // No fuel in stock: no job.
    m.containers.get_mut(&STOCK).unwrap().clear();
    camp.heating.fuel.clear();
    let mut board = Vec::new();
    camp.plan_heating(&m, &mut board);
    assert!(board.is_empty());
}

#[test]
fn a_cook_job_makes_the_furnace_heat_for_a_while() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let smoker = [4, 64, -4];
    m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
    m.containers.insert(smoker, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:potato", 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 2);
    assert!(!camp.heating.is_on(smoker, Source::Furnace, m.time));
    let loaded = run(&mut camp, &mut m, 1000, |_, m| m.containers[&smoker].get("minecraft:potato") == Some(&4));
    assert!(loaded);
    assert!(camp.heating.is_on(smoker, Source::Furnace, m.time), "the load noted the activity");
    assert!(!camp.heating.is_on(smoker, Source::Furnace, m.time + 500), "and it wears off");
}

fn temp_after(m: &mut Mock, camp: &mut Camp, passes: u32) -> f32 {
    for _ in 0..passes {
        pass(camp, m);
    }
    camp.rt.rooms.rooms[0].t_c.unwrap()
}

#[test]
fn an_unlit_campfire_does_not_heat_and_a_lit_one_does() {
    let camp_at = [2, 64, 2];
    for (lit, warms) in [("false", false), ("true", true)] {
        let (mut m, mut camp) = setup();
        camp.rt.rooms.rooms[0].thermal.sources = vec![(camp_at, Source::Campfire)];
        m.props.insert((camp_at, "lit".into()), lit.into());
        pass(&mut camp, &mut m);
        let start = camp.rt.rooms.rooms[0].t_c.unwrap();
        let t = temp_after(&mut m, &mut camp, 60);
        assert_eq!(t > start + 5.0, warms, "lit={lit}: {start} -> {t}");
    }
}

#[test]
fn an_open_door_loses_heat_faster_than_a_closed_one() {
    let door = [5, 64, 2];
    let mut ends = Vec::new();
    for open in ["false", "true"] {
        let (mut m, mut camp) = setup();
        camp.rt.rooms.rooms[0].thermal.sinks = vec![Sink { w: 27.0, target: Target::Door(door) }];
        camp.rt.rooms.rooms[0].thermal.sources = vec![(FIRE, Source::Fireplace)];
        camp.heating.add_fuel(FIRE, "minecraft:coal", 1);
        m.props.insert((door, "open".into()), open.into());
        pass(&mut camp, &mut m);
        ends.push(temp_after(&mut m, &mut camp, 30));
    }
    assert!(ends[1] < ends[0] - 3.0, "closed {} vs open {}", ends[0], ends[1]);
}

#[test]
fn broken_ice_is_forgotten_by_the_cooler_list() {
    let (mut m, mut camp) = setup();
    let ice = [1, 64, 1];
    camp.rt.rooms.rooms[0].thermal.sources = vec![(ice, Source::PackedIce)];
    pass(&mut camp, &mut m);
    assert_eq!(camp.heating.coolers.len(), 1);
    // The rescan no longer finds it.
    camp.rt.rooms.rooms[0].thermal.sources.clear();
    pass(&mut camp, &mut m);
    assert!(camp.heating.coolers.is_empty());
}

#[test]
fn a_fireplace_is_lit_while_it_has_fuel_and_out_when_it_is_spent() {
    use crate::core::heating::{Heating, lit_fireplaces};
    let (mut m, mut camp) = setup();
    assert!(lit_fireplaces(std::iter::once(&camp.heating)).is_empty(), "never fed: the block's default, unlit");
    camp.heating.add_fuel(FIRE, "minecraft:oak_planks", 1);
    assert_eq!(lit_fireplaces(std::iter::once(&camp.heating)).get(&FIRE), Some(&true));
    for _ in 0..200 {
        pass(&mut camp, &mut m);
    }
    assert_eq!(camp.heating.fuel_left(FIRE), 0, "burnt out");
    assert_eq!(lit_fireplaces(std::iter::once(&camp.heating)).get(&FIRE), Some(&false));
    // Another camp's fuel in the same fireplace keeps it lit, whichever is read first.
    let mut other = Heating::default();
    other.add_fuel(FIRE, "minecraft:coal", 1);
    assert_eq!(lit_fireplaces([&camp.heating, &other].into_iter()).get(&FIRE), Some(&true));
    assert_eq!(lit_fireplaces([&other, &camp.heating].into_iter()).get(&FIRE), Some(&true));
    // Negative coordinates read back from the ledger's keys.
    other.add_fuel([-3, -60, -7], "minecraft:coal", 1);
    assert_eq!(lit_fireplaces(std::iter::once(&other)).get(&[-3, -60, -7]), Some(&true));
}

#[test]
fn the_fireplace_block_gives_a_campfires_light_only_while_lit() {
    let block: serde_json::Value = serde_json::from_str(include_str!("../../../data/foundry_settlements/sunrise/block/fireplace.json")).unwrap();
    assert_eq!(block["state_properties"]["lit"]["type"], "boolean");
    assert_eq!(block["default_state"]["lit"], "false");
    assert_eq!(block["state_light"]["property"], "lit");
    assert_eq!(block["state_light"]["values"]["true"], 15);
    assert_eq!(block["state_light"]["default"], 0);
    let states: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/blockstates/fireplace.json")).unwrap();
    for facing in ["north", "east", "south", "west"] {
        assert_eq!(states["variants"][format!("facing={facing},lit=true")]["model"], "foundry_settlements:block/fireplace");
        assert_eq!(states["variants"][format!("facing={facing},lit=false")]["model"], "foundry_settlements:block/fireplace_off");
    }
}
