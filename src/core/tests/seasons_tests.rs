//! SEASONS1-3: the calendar and its temperatures, soils and seed choice, basins and sun lamps.

use super::*;
use crate::core::crops::{self, growth_chance};
use crate::core::event_scope::Sky;
use crate::core::fertility::{Bed, BedKind, RICH_LOAM, Soil, seed_for};
use crate::core::hydroponics::{BASIN_SPEED, DRY_TICKS, Greenhouse, LAMP_REACH, wilts_after};
use crate::core::power::{PowerGrid, PowerNode, chunk_of};
use crate::core::power_machines::{ConsumerKind, ConsumerState, HYDROPONIC_BASIN, SUN_LAMP_NIGHT_EU};
use crate::core::rules::Rules;
use crate::core::seasons::{Calendar, Season, WINTER_C, season_c};
use crate::core::temperature::{Climate, Dim, outdoor_c};

const DAY: u64 = 24_000;
const FIELD: Pos = [2, 63, 2];
const OVER: Pos = [2, 64, 2];

/// Midday (the warmest hour) `days` into the year, seasons of 5 days.
fn climate(biome_t: f32, days: f32) -> Climate {
    let clock = (days * DAY as f32) as u64;
    Climate { biome_t, frozen: false, raining: false, day_time: 8_000, dim: Dim::Overworld, y: 64, season_c: season_c(clock, 5, biome_t) }
}

#[test]
fn the_year_has_four_seasons_of_the_ruled_length() {
    let seasons = |len: u64, days: [u64; 5]| days.map(|d| Calendar::at(d * DAY, len).season);
    use Season::*;
    assert_eq!(seasons(5, [0, 5, 10, 15, 20]), [Spring, Summer, Autumn, Winter, Spring]);
    assert_eq!(seasons(7, [6, 7, 14, 27, 28]), [Spring, Summer, Autumn, Winter, Spring]);
    let last = Calendar::at(15 * DAY - 1, 5);
    assert_eq!((last.season, last.day), (Autumn, 4), "a season ends with its last tick");
    assert_eq!(Calendar::at(17 * DAY, 5).short().to_english(), "Winter, day 3 of 5");
    assert_eq!(Rules::default().season_days, 5);
}

#[test]
fn slept_nights_bring_the_next_season_closer() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.time = 4 * DAY;
    camp.tick(&mut m);
    assert_eq!(camp.calendar(m.time).season, Season::Spring);
    m.slept = DAY;
    m.time += 1;
    camp.tick(&mut m);
    assert_eq!(camp.calendar(m.time).season, Season::Summer);
}

#[test]
fn the_year_warms_and_cools_without_jumps() {
    let at = |days: f32| season_c((days * DAY as f32) as u64, 5, 0.8);
    assert!(at(7.5) > 9.0 && (1.0..4.0).contains(&at(2.5)) && at(12.5).abs() < 0.5);
    assert_eq!(at(17.5), WINTER_C);
    let steps: Vec<f32> = (0..=80).map(|i| at(i as f32 / 4.0)).collect();
    for w in steps.windows(2) {
        assert!((w[0] - w[1]).abs() <= 4.0, "{w:?}");
    }
    assert!((steps[80] - steps[0]).abs() < 1e-3, "the year closes");
}

#[test]
fn winter_freezes_temperate_and_cold_lands_but_not_hot_ones() {
    let noon = |biome: f32, days: f32| outdoor_c(&climate(biome, days));
    let frost = noon(0.8, 17.5);
    assert!(crops::CROP_DEFS.iter().all(|d| crops::temp_factor(d, frost) == 0.0), "plains: nothing grows even at the warmest hour ({frost})");
    assert!(noon(0.8, 7.5) > 28.0);
    assert!(noon(0.0, 7.5) > 5.0 && noon(0.0, 2.5) < 0.0, "a cold land has one short warm season");
    assert!(noon(0.95, 17.5) > 10.0 && noon(2.0, 17.5) > 30.0, "jungle and desert");
}

#[test]
fn winter_stops_outdoor_crops_unless_the_rule_is_off_or_a_room_is_warm() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let wheat = crops::def("minecraft:wheat").unwrap();
    let chance = |t: f32| growth_chance(wheat, t, 15, 1.0, 100);
    let sky = Sky::of(&camp, 0, Some(climate(0.8, 17.5)));
    let feels = |sky: &Sky, under_sky, freeze| sky.crop_c(OVER, under_sky, freeze).unwrap();
    assert_eq!(chance(feels(&sky, true, true)), 0.0);
    assert!(chance(feels(&sky, true, false)) > 0.0, "winter_crop_freeze off");
    assert!(chance(feels(&sky, false, true)) > 0.0, "a cellar feels no season");
    camp.rt.rooms.rooms.push(room(vec![OVER], Some(21.0)));
    let sky = Sky::of(&camp, 0, Some(climate(0.8, 17.5)));
    assert_eq!(feels(&sky, true, true), 21.0);
    camp.rt.rooms.rooms[0].t_c = Some(-10.0);
    let sky = Sky::of(&camp, 0, Some(climate(0.8, 17.5)));
    assert_eq!(chance(feels(&sky, true, true)), 0.0, "a cold greenhouse freezes too");
    assert!(chance(feels(&sky, true, false)) > 0.0);
}

fn room(cells: Vec<Pos>, t_c: Option<f32>) -> rooms::Room {
    rooms::Room {
        building: 1,
        role: rooms::Role::Room,
        min: cells[0],
        max: cells[0],
        cells: std::sync::Arc::new(cells.into_iter().collect()),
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
        stats: Default::default(),
        hint: Default::default(),
        t_c,
        thermal: Default::default(),
    }
}

#[test]
fn soil_scales_growth_and_hardy_crops_mind_it_less() {
    let on = |beneath: &str, moisture| Bed::new(BedKind::Ground, Soil::beneath(beneath), Some(moisture), 0.0);
    let (rice, beet) = (crops::def("foundry_settlements:rice").unwrap(), crops::def("minecraft:beetroots").unwrap());
    let share = |def, bed: Bed| bed.growth_chance(def, 20.0, 15, 100) / on("minecraft:dirt", 7).growth_chance(def, 20.0, 15, 100);
    let (rich, poor) = (on("minecraft:podzol", 7), on("minecraft:sand", 7));
    assert_eq!((rich, poor), (Bed::Soil { fertility: 1.4, dry: false }, Bed::Soil { fertility: 0.7, dry: false }));
    assert!((share(rice, rich) - 1.34).abs() < 0.01 && (share(rice, poor) - 0.745).abs() < 0.01);
    assert!(share(beet, poor) > 0.9, "beetroot barely notices");
    assert_eq!(on("minecraft:mud", 0), Bed::Soil { fertility: 0.7, dry: true });
    assert_eq!(Bed::new(BedKind::of(RICH_LOAM), Soil::Standard, None, 0.0), rich, "loam needs no water");
    assert_eq!(crops::jade_status(rice, 3, 20.0, 15, &poor).key, "message.foundry_settlements.jade_crop_growing", "poor is not dry");
    assert_eq!(rich.line().to_english(), "Fertility 140%%");
}

#[test]
fn farmers_pick_the_seed_for_the_soil() {
    let stock = ["minecraft:wheat_seeds", "minecraft:potato", "minecraft:beetroot_seeds", "foundry_settlements:rice_seeds"];
    assert_eq!(seed_for(&stock, Soil::Standard), Some("minecraft:wheat_seeds"));
    assert_eq!(seed_for(&stock, Soil::Poor), Some("minecraft:beetroot_seeds"));
    assert_eq!(seed_for(&stock, Soil::Rich), Some("foundry_settlements:rice_seeds"));
    assert_eq!(seed_for(&[], Soil::Rich), None);
}

/// The seeds the camp plans to plant, by bed.
fn planned(camp: &mut Camp, m: &Mock) -> Vec<(Pos, String)> {
    camp.plan(m);
    let mut out: Vec<(Pos, String)> = camp.rt.board.iter().filter_map(|j| match (&j.key, &j.detail) {
        (JobKey::Plant { pos }, jobs::Detail::Plant { seed }) => Some((*pos, seed.clone())),
        _ => None,
    }).collect();
    out.sort();
    out
}

fn running(camp: &mut Camp) -> &mut Greenhouse {
    std::sync::Arc::make_mut(&mut camp.rt.greenhouse)
}

fn farm(bed: &str) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert(FIELD, BlockView::Block { id: bed.into(), mature: false });
    camp.add_zone(ZoneKind::Farm, FIELD, FIELD).unwrap();
    for seed in ["minecraft:wheat_seeds", "minecraft:beetroot_seeds", "foundry_settlements:rice_seeds"] {
        add(m.containers.get_mut(&STOCK).unwrap(), seed, 4);
    }
    (m, camp)
}

#[test]
fn a_farm_zone_is_sown_by_soil_and_season() {
    let (mut m, mut camp) = farm("minecraft:farmland");
    let one = |seed: &str| vec![(FIELD, seed.to_owned())];
    assert_eq!(planned(&mut camp, &m), one("minecraft:wheat_seeds"));
    m.blocks.insert([2, 62, 2], BlockView::Block { id: "minecraft:gravel".into(), mature: false });
    assert_eq!(planned(&mut camp, &m), one("minecraft:beetroot_seeds"));
    m.blocks.insert([2, 62, 2], BlockView::Block { id: "minecraft:podzol".into(), mature: false });
    assert_eq!(planned(&mut camp, &m), one("foundry_settlements:rice_seeds"));
    m.climate = Some(climate(0.8, 13.0));
    assert_eq!(planned(&mut camp, &m), one("foundry_settlements:rice_seeds"), "autumn still suits rice");
    m.climate = Some(climate(0.5, 17.5));
    assert_eq!(planned(&mut camp, &m), [], "nothing is sown into the frost");
    camp.rt.rules.winter_crop_freeze = false;
    assert_eq!(planned(&mut camp, &m).len(), 1);
}

#[test]
fn loam_and_running_basins_are_beds() {
    let (m, mut camp) = farm(RICH_LOAM);
    assert_eq!(planned(&mut camp, &m), vec![(FIELD, "foundry_settlements:rice_seeds".to_owned())]);
    let (mut m, mut camp) = farm(HYDROPONIC_BASIN);
    assert_eq!(planned(&mut camp, &m), [], "a basin without power is not sown");
    running(&mut camp).basins.insert(FIELD);
    assert_eq!(planned(&mut camp, &m), vec![(FIELD, "foundry_settlements:rice_seeds".to_owned())]);
    m.climate = Some(climate(0.8, 17.5));
    assert_eq!(planned(&mut camp, &m), [], "too cold in the open");
    running(&mut camp).lamps.push([2, 66, 2]);
    assert_eq!(planned(&mut camp, &m).len(), 1, "the sun lamp keeps it warm");
    running(&mut camp).night = true;
    assert_eq!(planned(&mut camp, &m).len(), 1, "sown at night for the lamp's next day");
    m.blocks.insert(OVER, BlockView::Block { id: "minecraft:wheat".into(), mature: true });
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Harvest { pos: OVER }));
}

fn grid(kind: ConsumerKind, stored_eu: u32) -> PowerGrid {
    let mut grid = PowerGrid::default();
    grid.on_chunk_load(chunk_of(FIELD));
    grid.set_node(FIELD, PowerNode::Consumer(ConsumerState { stored_eu, ..ConsumerState::new(kind) }));
    grid
}

fn state(grid: &mut PowerGrid) -> &mut ConsumerState {
    match grid.node_mut(FIELD) {
        Some(PowerNode::Consumer(c)) => c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_powered_basin_grows_every_crop_faster() {
    let mut grid = grid(ConsumerKind::HydroponicBasin, 8);
    grid.step_consumers(&Rules::default());
    let mut green = Greenhouse::of(&grid, &Rules::default());
    assert_eq!(green.basin_speed(FIELD, true), BASIN_SPEED);
    let dim = green.basin_speed(FIELD, false);
    assert!(dim > 0.0 && dim < 1.0);
    green.lamps.push([2, 66, 2]);
    assert_eq!(green.basin_speed(FIELD, false), BASIN_SPEED, "a sun lamp stands in for the sun");
    green.night = true;
    assert_eq!(green.basin_speed(FIELD, false), dim, "but not at night");
    for id in ["minecraft:beetroots", "foundry_settlements:rice"] {
        let def = crops::def(id).unwrap();
        let bed = |kind, speed| Bed::new(kind, Soil::Standard, Some(7), speed).growth_chance(def, 20.0, 15, 100);
        assert!((bed(BedKind::Basin, BASIN_SPEED) / bed(BedKind::Ground, 0.0) - BASIN_SPEED).abs() < 1e-3, "{id}");
        assert_eq!(bed(BedKind::Basin, 0.0), 0.0);
    }
    grid.step_consumers(&Rules::default());
    grid.step_consumers(&Rules::default());
    assert_eq!(Greenhouse::of(&grid, &Rules::default()).basin_speed(FIELD, true), 0.0, "the charge is gone");
    let rice = crops::def("foundry_settlements:rice").unwrap();
    assert_eq!(crops::jade_status(rice, 3, 20.0, 15, &Bed::Basin { speed: 0.0 }).key, "message.foundry_settlements.jade_crop_unpowered");
}

#[test]
fn a_sun_lamp_shines_by_day_and_glows_at_night() {
    let rules = Rules::default();
    let mut grid = grid(ConsumerKind::SunLamp, 100);
    grid.set_night(false);
    assert_eq!(grid.step_consumers(&rules), [(FIELD, true)]);
    assert_eq!(state(&mut grid).stored_eu, 76);
    let day = Greenhouse::of(&grid, &Rules::default());
    let edge = [FIELD[0] + LAMP_REACH as i32, FIELD[1], FIELD[2]];
    assert!(day.shines_on(edge) && !day.shines_on([edge[0] + 1, edge[1], edge[2]]));
    grid.set_night(true);
    assert_eq!(grid.step_consumers(&rules), [], "it stays lit");
    assert_eq!(state(&mut grid).stored_eu, 76 - SUN_LAMP_NIGHT_EU);
    assert_eq!(grid.colony_summary(FIELD, 16, &rules).demand_eu, SUN_LAMP_NIGHT_EU);
    let night = Greenhouse::of(&grid, &Rules::default());
    assert!(night.reaches(edge) && !night.shines_on(edge), "the glow neither warms nor feeds");
    let mut camp = Camp::new(1, "Glass", [0, 64, 0]);
    camp.sync_power_with_rules(&grid, &rules);
    assert_eq!(camp.rt.powered_lights, [FIELD]);
}

#[test]
fn crops_wilt_only_after_a_long_outage() {
    let rules = Rules::default();
    assert!((0..200).all(|x| (DRY_TICKS..DRY_TICKS + 6_001).contains(&wilts_after([x, 64, 0]))));
    assert_ne!(wilts_after([0, 64, 0]), wilts_after([1, 64, 0]), "not all at once");
    let mut grid = grid(ConsumerKind::HydroponicBasin, 0);
    grid.step_consumers(&rules);
    assert_eq!(state(&mut grid).dry_ticks, 1);
    let almost = wilts_after(FIELD) - 1;
    state(&mut grid).dry_ticks = almost;
    // A settlement whose time stands still does not dry out, not even under a neighbour's power storm.
    grid.hold(|_| true);
    grid.outage(|_| true);
    grid.step_consumers(&rules);
    assert_eq!(state(&mut grid).dry_ticks, almost);
    grid.hold(|_| false);
    grid.outage(|_| false);
    grid.on_chunk_unload(chunk_of(FIELD));
    grid.step_consumers(&rules);
    assert_eq!(state(&mut grid).dry_ticks, almost, "nor does an unloaded one");
    grid.on_chunk_load(chunk_of(FIELD));
    assert_eq!(grid.wilting_basins(|_| Some(true)), Vec::<Pos>::new());
    // Its own power storm counts as an outage.
    grid.outage(|_| true);
    assert_eq!(grid.wilting_basins(|_| Some(true)), [FIELD]);
    assert_eq!(state(&mut grid).dry_ticks, 0);
}

#[test]
fn a_slept_night_does_not_dry_a_basin() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let mut grid = grid(ConsumerKind::HydroponicBasin, 0);
    grid.step_consumers(&Rules::default());
    m.time = 1_000;
    camp.tick(&mut m);
    m.slept = 10_000;
    camp.skip_night(10_000, m.time, 24_000);
    m.time += 1;
    camp.tick(&mut m);
    grid.step_consumers(&Rules::default());
    assert_eq!(state(&mut grid).dry_ticks, 2, "one tick passed for the machines");
    assert_eq!(camp.calendar(m.time).day, 0);
}

#[test]
fn power_off_by_rule_stops_basins_and_darkens_lamps() {
    let off = Rules { power_enabled: false, ..Rules::default() };
    let mut grid = grid(ConsumerKind::SunLamp, 100);
    let basin = [FIELD[0], FIELD[1], FIELD[2] + 1];
    grid.set_node(basin, PowerNode::Consumer(ConsumerState { stored_eu: 100, ..ConsumerState::new(ConsumerKind::HydroponicBasin) }));
    grid.step_consumers(&Rules::default());
    // The saved flags still say powered.
    assert_eq!(Greenhouse::of(&grid, &Rules::default()).basins.len(), 1);
    let green = Greenhouse::of(&grid, &off);
    assert!(green.basins.is_empty() && green.lamps.is_empty());
    let (mut m, mut camp) = farm(HYDROPONIC_BASIN);
    camp.sync_power_with_rules(&grid, &off);
    m.blocks.insert(FIELD, BlockView::Block { id: HYDROPONIC_BASIN.into(), mature: false });
    assert_eq!(planned(&mut camp, &m), []);
    assert_eq!(grid.shut_off(), [(FIELD, false)]);
    assert_eq!(grid.shut_off(), [], "told once");
    camp.sync_power_with_rules(&grid, &off);
    assert!(camp.rt.powered_lights.is_empty());
    assert_eq!(grid.step_consumers(&Rules::default()), [(FIELD, true)], "back with the rule");
}

#[test]
fn vanilla_growth_is_sown_in_the_frost_too() {
    let (mut m, mut camp) = farm("minecraft:farmland");
    m.climate = Some(climate(0.8, 17.5));
    assert_eq!(planned(&mut camp, &m), []);
    camp.rt.rules.food_rebalance = false;
    assert_eq!(planned(&mut camp, &m), vec![(FIELD, "minecraft:wheat_seeds".to_owned())]);
    for id in ["foundry_settlements:healing_herb", "foundry_settlements:brimleaf", "foundry_settlements:calming_herb"] {
        assert!(crops::is_tuned(crops::def(id).unwrap(), false), "{id} always follows its own profile");
    }
}

#[test]
fn a_running_sun_lamp_or_a_warm_room_beats_a_cold_snap() {
    let mut sky = Sky { cold_snap: true, ..Sky::default() };
    let mut green = Greenhouse::default();
    assert!(sky.snap_stops(OVER, true, &green) && !sky.snap_stops(OVER, false, &green));
    green.lamps.push([2, 66, 2]);
    assert!(!sky.snap_stops(OVER, true, &green));
    green.night = true;
    assert!(sky.snap_stops(OVER, true, &green), "the glow at night does not warm");
    sky.rooms.push((std::sync::Arc::new([OVER].into()), 10.0));
    assert!(sky.snap_stops(OVER, true, &green), "a cool room does not either");
    sky.rooms[0].1 = 18.0;
    assert!(!sky.snap_stops(OVER, true, &green));
}

#[test]
fn a_new_world_starts_in_a_mild_spring() {
    for biome in [0.0, 0.5, 0.8, 2.0] {
        assert_eq!(season_c(0, 5, biome), 0.0);
        assert!(season_c(DAY, 5, biome) >= 0.0, "and it only gets warmer");
    }
    let night = Climate { day_time: 20_000, ..climate(0.8, 0.0) };
    assert!(outdoor_c(&night) > 10.0, "the first night in the plains");
}

#[test]
fn a_basin_recovers_with_power_and_remembers_its_outage() {
    let rules = Rules::default();
    let mut grid = grid(ConsumerKind::HydroponicBasin, 4);
    state(&mut grid).dry_ticks = 10;
    grid.step_consumers(&rules);
    assert_eq!(state(&mut grid).dry_ticks, 6);
    let saved = serde_json::to_string(&grid).unwrap();
    let mut back: PowerGrid = serde_json::from_str(&saved).unwrap();
    assert_eq!(state(&mut back).dry_ticks, 6);
}

#[test]
fn saves_from_before_the_seasons_load() {
    let old: ConsumerState = serde_json::from_str(r#"{"kind":"ElectricLight","stored_eu":40,"powered":true,"smelt_ticks":0}"#).unwrap();
    assert_eq!((old.kind, old.stored_eu, old.dry_ticks), (ConsumerKind::ElectricLight, 40, 0));
    let mut json = serde_json::to_value(Rules::default()).unwrap();
    for key in ["season_days", "seasonal_temperature", "winter_crop_freeze"] {
        assert!(json.as_object_mut().unwrap().remove(key).is_some(), "{key}");
    }
    let rules: Rules = serde_json::from_value(json).unwrap();
    assert_eq!((rules.season_days, rules.seasonal_temperature, rules.winter_crop_freeze), (5, true, true));
    let back: Rules = serde_json::from_value(serde_json::to_value(Rules { season_days: 7, winter_crop_freeze: false, ..rules }).unwrap()).unwrap();
    assert_eq!((back.season_days, back.winter_crop_freeze), (7, false));
}

#[test]
fn the_new_beds_hold_crops_and_every_block_has_its_files() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: String| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(root.join(&rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap() };
    let tag = read("data/minecraft/tags/block/supports_crops.json".into());
    assert_eq!((&tag["replace"], &tag["values"]), (&serde_json::json!(false), &serde_json::json!([RICH_LOAM, HYDROPONIC_BASIN])));
    for name in ["rich_loam", "hydroponic_basin", "sun_lamp"] {
        let states = read(format!("assets/foundry_settlements/blockstates/{name}.json"));
        for v in states["variants"].as_object().unwrap().values() {
            let model = v["model"].as_str().unwrap().strip_prefix("foundry_settlements:").unwrap();
            let model = read(format!("assets/foundry_settlements/models/{model}.json"));
            for texture in model["textures"].as_object().unwrap().values() {
                if let Some(own) = texture.as_str().unwrap().strip_prefix("foundry_settlements:") {
                    assert!(root.join(format!("assets/foundry_settlements/textures/{own}.png")).is_file(), "{name}: {own}");
                }
            }
        }
        let id = format!("foundry_settlements:{name}");
        assert_eq!(read(format!("data/foundry_settlements/loot_table/blocks/{name}.json"))["pools"][0]["entries"][0]["name"], id);
        assert_eq!(read(format!("data/foundry_settlements/recipe/{name}.json"))["result"]["id"], id);
        read(format!("assets/foundry_settlements/items/{name}.json"));
    }
    assert_eq!(read("data/foundry_settlements/sunrise/block/sun_lamp.json".into())["state_light"]["values"]["true"], 15);
}

#[test]
fn the_town_hall_shows_the_season() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.slept = 17 * DAY;
    camp.tick(&mut m);
    let view = crate::core::ui::build::view(&camp, screens::Screen::Camp, camp.owner, &Default::default(), 0).unwrap().0;
    let crate::core::ui::view::Body::Overview(o) = &view.body else { panic!("{:?}", view.body) };
    assert_eq!(o.season, camp.calendar(m.time).short().into());
    assert_eq!(camp.calendar(m.time).season, Season::Winter);
    assert_eq!(crate::core::ui::view::View::decode(&view.encode()), Some(view.clone()));
}
