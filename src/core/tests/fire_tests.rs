//! FIRE-F1: the model against a small block world of its own, through the camp's real fire step.

use super::*;
use crate::core::fire_weather::{Precip, dry_factor, growth_factor, temp_factor, wind};
use crate::core::recreation::Weather;
use crate::core::temperature::{Climate, Dim};
use crate::core::{Counts, Face, Reason, Vec3};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

const PLANKS: &str = "minecraft:oak_planks";
const LOG: &str = "minecraft:oak_log";
const STONE: &str = "minecraft:stone";

#[test]
fn placed_sculpture_uses_saved_material_and_current_snapshot() {
    let mut camp = camp();
    camp.studio.placed.push(super::super::sculpture::Placed {
        pos: AT,
        size: super::super::sculpture::Size::Small,
        material: super::super::sculpture::Material::Wood,
        material_id: Some("gold".into()),
        quality: super::super::sculpture::Quality::Normal,
        beauty: 0,
        sculptor: String::new(),
        made: 0,
        subject: None,
    });
    let jade = include_str!("../../../data/foundry_settlements/foundry_materials/jade.json");
    let (data, _) = super::super::materials::MaterialData::load([("foundry_settlements", "gold", jade)]);
    assert_eq!(sculpture_fuel(&camp, AT, "foundry_settlements:sculpture_small", &data), Some(None));
    let burning = jade.replace("\"flammability\":  0", "\"flammability\":  1.5");
    let (updated, _) = super::super::materials::MaterialData::load([("foundry_settlements", "gold", burning.as_str())]);
    assert_eq!(sculpture_fuel(&camp, AT, "foundry_settlements:sculpture_small", &updated), Some(Some(Material { flam: 1.5, hp: 30.0 })));
    assert_eq!(sculpture_fuel(&camp, AT, PLANKS, &updated), None);
}

/// Blocks in the air: nothing is anywhere unless a test puts it there.
struct Land {
    time: u64,
    blocks: HashMap<Pos, String>,
    weather: Weather,
    climate: Option<Climate>,
    /// Whether any cell sees the sky at all (a column with nothing above it).
    sky: bool,
    unloaded: HashSet<Pos>,
    stopped: bool,
    primed: Vec<Pos>,
    burnt: Vec<Pos>,
    reads: Cell<u64>,
}

impl Land {
    fn new() -> Land {
        Land {
            time: 0,
            blocks: HashMap::new(),
            weather: Weather { temperature: 0.8, precipitation: true, raining: false },
            climate: None,
            sky: false,
            unloaded: HashSet::new(),
            stopped: false,
            primed: Vec::new(),
            burnt: Vec::new(),
            reads: Cell::new(0),
        }
    }

    fn set(&mut self, p: Pos, id: &str) {
        self.blocks.insert(p, id.to_owned());
    }

    fn count(&self, id: &str) -> usize {
        self.blocks.values().filter(|v| *v == id).count()
    }
}

impl World for Land {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn climate_at(&self, _p: Pos) -> Option<Climate> {
        self.climate
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _t: Pos, _s: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        self.reads.set(self.reads.get() + 1);
        if self.unloaded.contains(&p) {
            return BlockView::Unloaded;
        }
        match self.blocks.get(&p) {
            None => BlockView::Air,
            Some(id) if id == "minecraft:water" => BlockView::Air,
            // As the engine reads it: the filth block's view names its kind, its id doesn't.
            Some(id) if id == "foundry_settlements:filth" => BlockView::Block { id: "foundry_settlements:filth_fuel".into(), mature: false },
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
        }
    }
    fn block_id(&self, p: Pos) -> Option<String> {
        self.reads.set(self.reads.get() + 1);
        if self.unloaded.contains(&p) { None } else { self.blocks.get(&p).cloned() }
    }
    fn block_in_tag(&self, p: Pos, tag: &str) -> bool {
        let Some(id) = self.blocks.get(&p) else { return false };
        match tag {
            "minecraft:planks" => id.ends_with("_planks"),
            "minecraft:logs_that_burn" => id.ends_with("_log"),
            "minecraft:wooden_doors" => id.ends_with("oak_door"),
            "minecraft:infiniburn_overworld" => id == "minecraft:netherrack",
            _ => false,
        }
    }
    fn weather(&self, _p: Pos) -> Weather {
        self.weather
    }
    fn open_sky(&self, p: Pos) -> bool {
        self.sky && (p[1]..p[1] + 12).all(|y| self.blocks.get(&[p[0], y, p[2]]).is_none_or(|id| id == "minecraft:fire"))
    }
    fn fire_ticking(&self, _p: Pos) -> bool {
        !self.stopped
    }
    fn ignite_visual(&mut self, fuel: Pos) -> Option<Pos> {
        const AROUND: [[i32; 3]; 5] = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
        let at = AROUND.iter().map(|d| offset(fuel, *d)).find(|c| self.blocks.get(c).is_none_or(|id| id == "minecraft:fire"))?;
        self.set(at, "minecraft:fire");
        Some(at)
    }
    fn clear_block(&mut self, pos: Pos, id: &str) -> Result<(), Reason> {
        if self.blocks.get(&pos).map(String::as_str) != Some(id) {
            return Err(Reason::Refused("not there".into()));
        }
        self.blocks.remove(&pos);
        Ok(())
    }
    fn burn_away(&mut self, pos: Pos, block: &str) -> bool {
        let done = self.clear_block(pos, block).is_ok();
        if done {
            self.burnt.push(pos);
        }
        done
    }
    fn prime_tnt(&mut self, pos: Pos) -> bool {
        self.blocks.remove(&pos);
        self.primed.push(pos);
        true
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Err(Reason::NoFood)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

const AT: Pos = [0, 64, 0];

fn camp() -> Camp {
    let mut camp = Camp::new(7, "Test", AT);
    camp.rt.blaze.wind = Some(Wind::CALM);
    camp
}

fn size(camp: &Camp, p: Pos) -> f32 {
    camp.fires.at(p).expect("burning").size
}

/// Jumps to the next due pass and runs one tick.
fn pass(camp: &mut Camp, land: &mut Land) {
    land.time = camp.fires.fires.iter().map(|f| f.next).min().unwrap_or(land.time + 1).max(land.time + 1);
    let now = land.time;
    camp.fire_tick(land, now);
}

fn run(camp: &mut Camp, land: &mut Land, ticks: u64) {
    for _ in 0..ticks {
        land.time += 1;
        let now = land.time;
        camp.fire_tick(land, now);
    }
}

/// One spark from the fire on `from`.
fn spark(camp: &mut Camp, land: &mut Land, from: Pos) {
    camp.with_fire_area(land, WRITES_PER_TICK, |book, w, area, ctx, events| book.spark(w, area, ctx, from, &[], events));
}

#[test]
fn a_fire_grows_to_spreading_size_in_eleven_passes_and_stops_at_the_top() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    assert!(camp.ignite_at(&mut land, AT, MIN_SIZE, Cause::Debug));
    assert_eq!(size(&camp, AT), 0.1);
    for _ in 0..10 {
        pass(&mut camp, &mut land);
    }
    assert!(size(&camp, AT) < SPREAD_SIZE);
    pass(&mut camp, &mut land);
    assert!(size(&camp, AT) >= SPREAD_SIZE, "{}", size(&camp, AT));
    for _ in 0..12 {
        pass(&mut camp, &mut land);
    }
    assert_eq!(size(&camp, AT), MAX_SIZE);
}

#[test]
fn sparks_come_only_from_a_fire_of_size_one() {
    let (mut camp, mut land) = (camp(), Land::new());
    for x in -2..=2 {
        for z in -2..=2 {
            land.set([x, 64, z], PLANKS);
        }
    }
    assert!(camp.ignite_at(&mut land, AT, MIN_SIZE, Cause::Debug));
    for _ in 0..10 {
        pass(&mut camp, &mut land);
        assert_eq!(camp.fires.fires.len(), 1);
    }
    for _ in 0..6 {
        pass(&mut camp, &mut land);
    }
    assert!(camp.fires.fires.len() > 1, "a big fire spreads");
    assert!(camp.fires.fires.iter().filter(|f| f.at != AT).all(|f| f.cause == Cause::Spark));
}

#[test]
fn stone_never_lights() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, STONE);
    assert!(!camp.ignite_at(&mut land, AT, 1.0, Cause::Debug));
    assert!(camp.fires.is_empty());
}

#[test]
fn a_fire_burns_its_block_out_and_ends_the_incident() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    assert!(camp.ignite_at(&mut land, AT, MIN_SIZE, Cause::Debug));
    assert_eq!(land.count("minecraft:fire"), 1, "the picture");
    for _ in 0..60 {
        if camp.fires.fires.is_empty() {
            break;
        }
        pass(&mut camp, &mut land);
    }
    run(&mut camp, &mut land, 2);
    assert_eq!(land.burnt, vec![AT]);
    assert!(land.blocks.is_empty(), "block and picture are gone: {:?}", land.blocks);
    // 90 fuel at 2 to 3 a pass: 30 to 45 passes, about 1.5 to 2.3 minutes.
    assert!((30 * PASS_TICKS..=47 * PASS_TICKS).contains(&land.time), "{}", land.time);
    let events = &camp.rt.blaze.events;
    assert!(events.contains(&FireEvent::IncidentStarted { at: AT }));
    assert!(events.iter().any(|e| matches!(e, FireEvent::BurntOut { pos: AT, .. })));
    assert!(events.iter().any(|e| matches!(e, FireEvent::IncidentEnded(i) if i.blocks == 1)));
    assert!(camp.fires.incidents.is_empty());
}

#[test]
fn removing_the_fuel_or_water_beside_it_puts_it_out_at_once() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    camp.ignite_at(&mut land, AT, 1.0, Cause::Debug);
    land.set(AT, STONE);
    pass(&mut camp, &mut land);
    assert!(camp.fires.fires.is_empty());
    assert!(camp.rt.blaze.events.contains(&FireEvent::Out { pos: AT, why: Doused::FuelGone }));

    land.set(AT, PLANKS);
    assert!(camp.ignite_at(&mut land, AT, 1.0, Cause::Debug));
    land.set([0, 63, 0], "minecraft:water");
    pass(&mut camp, &mut land);
    assert!(camp.fires.fires.is_empty());
    assert!(camp.rt.blaze.events.contains(&FireEvent::Out { pos: AT, why: Doused::Water }));
    assert!(!camp.ignite_at(&mut land, AT, 1.0, Cause::Debug), "wet wood doesn't catch");
}

#[test]
fn rain_puts_out_only_the_fires_it_reaches() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.sky = true;
    let outside = [0, 64, 0];
    let inside = [20, 64, 20];
    land.set(outside, PLANKS);
    land.set(inside, PLANKS);
    // A stone box over and around the inside fire: nothing beside it sees the sky.
    for x in 18..=22 {
        for z in 18..=22 {
            land.set([x, 66, z], STONE);
        }
    }
    camp.ignite_at(&mut land, outside, MAX_SIZE, Cause::Debug);
    camp.ignite_at(&mut land, inside, 0.5, Cause::Debug);
    land.weather.raining = true;
    let start = land.time;
    run(&mut camp, &mut land, 600);
    assert!(camp.fires.at(outside).is_none(), "a full fire dies in the rain");
    assert!(camp.rt.blaze.events.contains(&FireEvent::Out { pos: outside, why: Doused::Rain }));
    assert!(size(&camp, inside) > 0.5, "the roofed fire keeps growing");
    assert_eq!(land.burnt, Vec::<Pos>::new());
    assert!(land.time - start == 600 && camp.fires.rained.is_some());
}

#[test]
fn rain_takes_three_tenths_a_pass_snow_two_and_no_wet_fire_sparks() {
    for (temperature, step, kind) in [(0.8, 0.30, Precip::Rain), (0.0, 0.20, Precip::Snow)] {
        let (mut camp, mut land) = (camp(), Land::new());
        land.sky = true;
        land.weather = Weather { temperature, precipitation: true, raining: true };
        for x in -2..=2 {
            land.set([x, 64, 0], PLANKS);
        }
        camp.ignite_at(&mut land, AT, MAX_SIZE, Cause::Debug);
        assert_eq!(land.rain_on([0, 65, 0]), Some(kind));
        pass(&mut camp, &mut land);
        assert!((size(&camp, AT) - (MAX_SIZE - step)).abs() < 1e-5);
        assert_eq!(camp.fires.fires.len(), 1, "no spark from a wet fire");
    }
}

#[test]
fn an_ember_jumps_two_blocks_over_air_but_not_through_stone() {
    let jumped = |between: Option<&str>| {
        let (mut camp, mut land) = (camp(), Land::new());
        let far: Vec<Pos> = vec![[2, 64, 0]];
        for y in 58..=70 {
            for z in -6..=6 {
                if let Some(id) = between {
                    land.set([1, y, z], id);
                }
            }
        }
        land.set(AT, LOG);
        land.set(far[0], PLANKS);
        camp.ignite_at(&mut land, AT, MAX_SIZE, Cause::Debug);
        for _ in 0..4000 {
            spark(&mut camp, &mut land, AT);
        }
        camp.fires.at(far[0]).is_some()
    };
    assert!(jumped(None));
    assert!(!jumped(Some(STONE)));
}

#[test]
fn a_two_wide_gap_holds_over_ten_thousand_sparks_in_calm_wind() {
    for gap in [None, Some(STONE)] {
        let (mut camp, mut land) = (camp(), Land::new());
        for y in 60..=68 {
            for z in -3..=3 {
                land.set([0, y, z], PLANKS);
                land.set([3, y, z], PLANKS);
                if let Some(id) = gap {
                    land.set([1, y, z], id);
                    land.set([2, y, z], id);
                }
            }
        }
        camp.ignite_at(&mut land, AT, MAX_SIZE, Cause::Debug);
        for i in 0..10_000 {
            let from = camp.fires.fires[i % camp.fires.fires.len()].at;
            spark(&mut camp, &mut land, from);
        }
        assert!(camp.fires.fires.len() > 20, "the near wall burns");
        assert!(camp.fires.fires.iter().all(|f| f.at[0] == 0), "nothing crossed {gap:?}");
    }
}

#[test]
fn jumps_reach_three_blocks_only_downwind_in_a_strong_wind() {
    let far = |s: &[i32; 3]| s[0].abs().max(s[2].abs()) == 3;
    assert!(!jump_steps(Wind::CALM).iter().any(far));
    assert!(!jump_steps(Wind { w: 0.5, dir: 2 }).iter().any(far));
    let east: Vec<[i32; 3]> = jump_steps(Wind { w: 0.9, dir: 2 }).into_iter().filter(far).collect();
    assert!(!east.is_empty() && east.iter().all(|s| s[0] == 3 && s[1] >= 0), "{east:?}");
    assert!(jump_steps(Wind::CALM).iter().all(|s| s[1] >= 0 && s.iter().any(|v| v.abs() == 2)));
}

#[test]
fn the_weather_table_and_the_daily_wind() {
    assert_eq!([-5.0, 0.0, 20.0, 21.0, 35.0, 36.0].map(temp_factor), [0.6, 1.0, 1.0, 1.25, 1.25, 1.5]);
    assert_eq!([35.0, 36.0].map(growth_factor), [1.0, 1.25]);
    assert_eq!(dry_factor(false, Some(0)), 1.5);
    assert_eq!(dry_factor(true, Some(5999)), 0.6);
    assert_eq!(dry_factor(true, Some(6000)), 1.0);
    assert_eq!(dry_factor(true, None), 1.0);
    let east = Wind { w: 0.8, dir: 2 };
    assert_eq!((east.factor(1, 0), east.factor(-1, 0), east.factor(0, 1), east.factor(0, 0)), (1.8, 0.6, 1.0, 1.0));
    assert!((east.jump_chance() - 0.32).abs() < 1e-6);
    assert_eq!(wind(12), wind(12));
    let days: Vec<Wind> = (0..200).map(wind).collect();
    assert!(days.iter().all(|d| (0.0..=1.0).contains(&d.w) && d.dir < 8));
    assert!(days.iter().any(|d| d.w >= crate::core::fire_weather::STRONG) && days.iter().any(|d| d.w < 0.2));
}

/// Sparks out of 6000 that light something on a log floor (flammability 0.7), the side of each.
fn catches(set: impl Fn(&mut Camp, &mut Land)) -> (u32, u32) {
    let (mut camp, mut land) = (camp(), Land::new());
    for x in -3..=3 {
        for z in -3..=3 {
            land.set([x, 64, z], LOG);
        }
    }
    set(&mut camp, &mut land);
    camp.ignite_at(&mut land, AT, MAX_SIZE, Cause::Debug);
    let (mut east, mut west) = (0, 0);
    for _ in 0..6000 {
        spark(&mut camp, &mut land, AT);
        for f in camp.fires.fires.drain(1..) {
            east += u32::from(f.at[0] > 0);
            west += u32::from(f.at[0] < 0);
        }
    }
    (east, west)
}

fn climate(biome_t: f32) -> Climate {
    Climate { biome_t, frozen: false, raining: false, day_time: 8000, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

#[test]
fn heat_dryness_and_wind_speed_the_spread_and_damp_and_cold_slow_it() {
    let total = |c: (u32, u32)| (c.0 + c.1) as f32;
    let mild = total(catches(|_, l| l.climate = Some(climate(0.5))));
    let hot = total(catches(|_, l| l.climate = Some(climate(2.0))));
    let cold = total(catches(|_, l| l.climate = Some(climate(-0.5))));
    let dry = total(catches(|_, l| l.weather.precipitation = false));
    let damp = total(catches(|c, _| c.fires.rained = Some(0)));
    assert!(hot > mild * 1.2 && dry > mild * 1.2, "mild {mild} hot {hot} dry {dry}");
    assert!(cold < mild * 0.75 && damp < mild * 0.75, "mild {mild} cold {cold} damp {damp}");
    let (east, west) = catches(|c, l| {
        c.rt.blaze.wind = Some(Wind { w: 1.0, dir: 2 });
        l.sky = true;
    });
    assert!(east as f32 > west as f32 * 2.0, "downwind {east}, upwind {west}");
    // Under a roof the wind doesn't reach.
    let (east, west) = catches(|c, l| {
        c.rt.blaze.wind = Some(Wind { w: 1.0, dir: 2 });
        for x in -6..=6 {
            for z in -6..=6 {
                l.set([x, 68, z], STONE);
            }
        }
        l.sky = true;
    });
    assert!((east as f32 / west as f32 - 1.0).abs() < 0.15, "indoors {east}, {west}");
}

#[test]
fn frozen_fires_stand_still_when_unloaded_or_out_of_the_game_rules_radius() {
    for stop in [true, false] {
        let (mut camp, mut land) = (camp(), Land::new());
        land.set(AT, PLANKS);
        camp.ignite_at(&mut land, AT, 0.5, Cause::Debug);
        if stop {
            land.stopped = true;
        } else {
            land.unloaded.insert(AT);
        }
        run(&mut camp, &mut land, 3000);
        let f = camp.fires.at(AT).expect("still there");
        assert_eq!((f.size, f.hp), (0.5, 90.0));
        land.stopped = false;
        land.unloaded.clear();
        run(&mut camp, &mut land, PASS_TICKS + 1);
        assert!(size(&camp, AT) > 0.5, "and goes on, without catching up");
        assert!(size(&camp, AT) < 0.7);
    }
}

#[test]
fn a_tick_runs_at_most_eight_passes_and_never_scans_the_world() {
    let (mut camp, mut land) = (camp(), Land::new());
    for k in 0..40 {
        // All within the claim.
        land.set([k * 3 - 60, 64, 0], PLANKS);
        camp.rt.blaze.spare = None;
        assert!(camp.ignite_at(&mut land, [k * 3 - 60, 64, 0], 0.5, Cause::Debug));
    }
    land.time = 500;
    camp.fire_tick(&mut land, 500);
    assert_eq!(camp.fires.fires.iter().filter(|f| f.size > 0.5).count(), PASSES_PER_TICK);
    // The overdue ones follow, eight a tick.
    land.time = 501;
    camp.fire_tick(&mut land, 501);
    assert_eq!(camp.fires.fires.iter().filter(|f| f.size > 0.5).count(), 2 * PASSES_PER_TICK);
    land.reads.set(0);
    land.time = 502;
    camp.fire_tick(&mut land, 502);
    assert!(land.reads.get() < 8 * 150, "reads only beside its fires: {}", land.reads.get());
    // No fires: not a single block read.
    let mut empty = self::camp();
    land.reads.set(0);
    empty.fire_tick(&mut land, 503);
    assert_eq!(land.reads.get(), 0);
}

#[test]
fn at_most_eight_blocks_are_written_a_tick() {
    let (mut camp, mut land) = (camp(), Land::new());
    for k in 0..20 {
        land.set([k * 3, 64, 0], PLANKS);
        camp.ignite_at(&mut land, [k * 3, 64, 0], 0.5, Cause::Debug);
    }
    assert_eq!(land.count("minecraft:fire"), 8, "the rest wait for their pass");
    for f in &mut camp.fires.fires {
        f.hp = 0.0;
        f.next = 0;
    }
    camp.rt.blaze.allowance = Some(3);
    land.time = 1;
    camp.fire_tick(&mut land, 1);
    assert_eq!(land.burnt.len(), 3, "the world's allowance");
    assert_eq!(camp.rt.blaze.spare, Some(0));
    run(&mut camp, &mut land, 20);
    assert_eq!(land.burnt.len(), 20);
    assert_eq!(land.count("minecraft:fire"), 0);
}

#[test]
fn caps_of_records_per_camp_and_per_world() {
    let (mut camp, mut land) = (camp(), Land::new());
    let lit = |camp: &mut Camp, land: &mut Land| {
        (0..200)
            .filter(|&k| {
                land.set([k % 20, 64, k / 20], PLANKS);
                camp.ignite_at(land, [k % 20, 64, k / 20], 0.5, Cause::Debug)
            })
            .count()
    };
    assert_eq!(lit(&mut camp, &mut land), AREA_CAP);
    let (mut other, mut land) = (self::camp(), Land::new());
    other.rt.blaze.others = WORLD_CAP - 5;
    assert_eq!(lit(&mut other, &mut land), 5);
}

#[test]
fn ignite_at_finds_the_most_flammable_block_beside_and_honours_the_rules() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set([1, 64, 0], LOG);
    land.set([-1, 64, 0], PLANKS);
    assert!(camp.ignite_at(&mut land, AT, 0.5, Cause::Lightning));
    assert_eq!(camp.fires.fires[0].at, [-1, 64, 0]);
    assert!(!camp.ignite_at(&mut land, [-1, 64, 0], 0.5, Cause::Debug), "it burns already");

    camp.rt.blaze.settings.arson = false;
    assert!(!camp.ignite_at(&mut land, [1, 64, 0], 0.5, Cause::Arson));
    assert!(!camp.ignite_at(&mut land, [1, 64, 0], 0.5, Cause::Raider));
    assert!(camp.ignite_at(&mut land, [1, 64, 0], 0.5, Cause::Cooking), "accidents stay");

    land.set([5, 64, 5], PLANKS);
    camp.rt.blaze.settings.spread = false;
    assert!(!camp.ignite_at(&mut land, [5, 64, 5], 0.5, Cause::Spread));
    assert!(camp.ignite_at(&mut land, [5, 64, 5], 0.5, Cause::Hearth));
}

#[test]
fn with_spread_off_or_at_zero_percent_nothing_catches_but_lit_blocks_burn_out() {
    for off in [true, false] {
        let (mut camp, mut land) = (camp(), Land::new());
        for x in -3..=3 {
            land.set([x, 64, 0], PLANKS);
        }
        if off {
            camp.rt.blaze.settings.spread = false;
        } else {
            camp.rt.blaze.settings.percent = 0;
        }
        camp.ignite_at(&mut land, AT, MAX_SIZE, Cause::Debug);
        run(&mut camp, &mut land, 4000);
        assert_eq!(land.burnt, vec![AT]);
        assert_eq!(land.count(PLANKS), 6);
    }
}

#[test]
fn tnt_is_primed_instead_of_burning() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, "minecraft:tnt");
    assert!(camp.ignite_at(&mut land, AT, 0.5, Cause::Debug));
    assert_eq!(land.primed, vec![AT]);
    assert!(camp.fires.fires.is_empty());
}

#[test]
fn a_spark_out_of_the_managed_ground_leaves_vanilla_fire_and_no_record() {
    let (mut camp, mut land) = (camp(), Land::new());
    let edge = camp.fire_footprint().rects[0][2];
    for x in edge - 2..=edge + 3 {
        land.set([x, 64, 0], PLANKS);
    }
    assert!(!camp.ignite_at(&mut land, [edge + 2, 64, 0], 0.5, Cause::Debug), "outside");
    assert!(camp.ignite_at(&mut land, [edge, 64, 0], MAX_SIZE, Cause::Debug));
    for _ in 0..600 {
        spark(&mut camp, &mut land, [edge, 64, 0]);
    }
    assert!(camp.fires.fires.iter().all(|f| f.at[0] <= edge));
    assert!(land.blocks.iter().any(|(p, id)| p[0] > edge && id == "minecraft:fire"));
}

#[test]
fn the_footprint_is_the_claims_chunks_and_an_eight_block_rim_and_the_nearer_heart_owns() {
    let a = Footprint::claim([5, 70, -3], 4);
    // Chunk (0, -1), four chunks each way: -64..=79 and -80..=63, then the rim.
    assert_eq!(a.rects, vec![[-72, -88, 87, 71]]);
    assert!(a.contains([87, 0, 71]) && !a.contains([88, 0, 71]) && a.contains([-72, 300, -88]) && !a.contains([-72, 0, -89]));
    let site = Footprint::pieces([100, 64, 0], &[[[96, 64, -4], [104, 70, 4]]]);
    assert_eq!(site.rects, vec![[88, -12, 112, 12]]);
    let near = Footprint::claim([0, 64, 0], 4);
    let far = Footprint::claim([128, 64, 0], 4);
    assert_eq!(owner_of(&[near.clone(), far.clone()], [70, 64, 0]), Some(1));
    assert_eq!(owner_of(&[near.clone(), far.clone()], [60, 64, 0]), Some(0));
    assert_eq!(owner_of(&[near, far], [900, 64, 0]), None);
}

#[test]
fn beating_takes_a_full_fire_out_in_three_blows() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    camp.ignite_at(&mut land, AT, 1.0, Cause::Debug);
    assert!(!camp.beat(&mut land, BeatTarget::Fire(AT), 0.32));
    assert!(!camp.beat(&mut land, BeatTarget::Fire(AT), 0.32));
    assert!(camp.beat(&mut land, BeatTarget::Fire(AT), 0.32));
    run(&mut camp, &mut land, 2);
    assert_eq!(land.count("minecraft:fire"), 0, "the picture goes too");
    assert_eq!(land.count(PLANKS), 1);
    assert!(camp.rt.blaze.events.contains(&FireEvent::Out { pos: AT, why: Doused::Beaten }));

    let id = camp.recruit(100, "Ada", 0).unwrap();
    camp.colonists[0].burning = Some(Attached { size: 0.4, next: 0 });
    assert!(!camp.beat(&mut land, BeatTarget::Colonist(id), 0.2));
    assert!(camp.beat(&mut land, BeatTarget::Colonist(id), 0.2));
    assert!(camp.colonists[0].burning.is_none());
}

#[test]
fn foam_puts_out_what_it_reaches_and_keeps_it_from_catching_for_a_day() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    land.set([20, 64, 0], PLANKS);
    camp.ignite_at(&mut land, AT, 1.0, Cause::Debug);
    camp.ignite_at(&mut land, [20, 64, 0], 1.0, Cause::Debug);
    let mut events = Vec::new();
    camp.fires.foam([3, 64, 0], 0, &mut events);
    assert_eq!(events, vec![FireEvent::Out { pos: AT, why: Doused::Foam }]);
    assert!(camp.fires.at([20, 64, 0]).is_some());
    assert!(camp.fires.foamed(AT, FOAM_TICKS - 1) && !camp.fires.foamed(AT, FOAM_TICKS));
    assert!(!camp.ignite_at(&mut land, AT, 1.0, Cause::Debug));
    land.set(BESIDE, "minecraft:fire");
    camp.fires.clears.clear();
    assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted));
    assert_eq!(camp.fires.clears, [BESIDE], "a flame no record owned goes out too");
    camp.fires.clears.clear();
    land.time = FOAM_TICKS;
    assert!(camp.ignite_at(&mut land, AT, 1.0, Cause::Debug));
}

#[test]
fn fires_survive_a_save_and_old_saves_load_without_them() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    camp.recruit(100, "Ada", 0).unwrap();
    let plain = serde_json::to_string(&camp).unwrap();
    assert!(!plain.contains("\"fires\":{") && !plain.contains("\"burning\":{"), "nothing written while nothing burns");
    let old: Camp = serde_json::from_str(&plain).unwrap();
    assert!(old.fires.is_empty() && old.colonists[0].burning.is_none());
    camp.ignite_at(&mut land, AT, 0.7, Cause::Hearth);
    camp.colonists[0].burning = Some(Attached { size: 0.2, next: 60 });
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.fires, camp.fires);
    assert_eq!(back.colonists[0].burning, camp.colonists[0].burning);
}

#[test]
fn the_camp_tick_runs_the_fires() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    camp.ignite_at(&mut land, AT, 0.5, Cause::Debug);
    for _ in 0..PASS_TICKS * 3 {
        land.time += 1;
        camp.tick(&mut land);
    }
    assert!(size(&camp, AT) > 0.6);
}

#[test]
fn fire_rules_parse_and_keep_their_range() {
    let mut r = Rules::default();
    assert_eq!(Settings::of(&r), Settings::default());
    assert_eq!(r.set("fire_spread", "off").unwrap().to_english(), "fire_spread = false");
    assert_eq!(r.set("fire_spread_percent", "500").unwrap().to_english(), "fire_spread_percent = 500");
    r.set("arson", "false").unwrap();
    assert!(r.set("fire_spread_percent", "501").is_err() && r.set("fire_spread_percent", "-1").is_err());
    assert_eq!(Settings::of(&r), Settings { spread: false, percent: 500, arson: false });
    assert_eq!(Rules::decode(&r.encode()), r);
    assert_eq!(Settings::of(&Rules::decode("{}")), Settings::default(), "an older save has fire on");
}

/// The review's hut: a 7x7 plank floor, four courses of wall and a roof (194 blocks).
fn hut(land: &mut Land) -> usize {
    for x in 0..7 {
        for z in 0..7 {
            land.set([x, 64, z], PLANKS);
            land.set([x, 69, z], PLANKS);
            if x == 0 || x == 6 || z == 0 || z == 6 {
                for y in 65..69 {
                    land.set([x, y, z], PLANKS);
                }
            }
        }
    }
    land.count(PLANKS)
}

#[test]
fn an_unfought_plank_hut_is_half_alight_at_four_minutes_and_gone_at_eight_and_a_half() {
    const RUNS: u64 = 40;
    const MINUTE: f64 = 1200.0;
    let (mut half, mut most, mut gone, mut burnt) = (0.0, 0.0, 0.0, 0.0);
    for seed in 1..=RUNS {
        let (mut camp, mut land) = (camp(), Land::new());
        let blocks = hut(&mut land);
        assert_eq!(blocks, 194);
        camp.fires.rng = seed * 7919;
        assert!(camp.ignite_at(&mut land, [0, 65, 3], MIN_SIZE, Cause::Debug));
        let (mut at_half, mut at_most) = (None, None);
        while !camp.fires.fires.is_empty() {
            land.time += 1;
            let now = land.time;
            camp.fire_tick(&mut land, now);
            let alight = camp.fires.fires.len() + land.burnt.len();
            if alight * 2 >= blocks {
                at_half.get_or_insert(now);
            }
            if alight * 10 >= blocks * 9 {
                at_most.get_or_insert(now);
            }
            assert!(now < 30_000);
        }
        half += at_half.expect("half the hut caught") as f64;
        most += at_most.expect("nine tenths caught") as f64;
        gone += land.time as f64;
        burnt += land.burnt.len() as f64 / blocks as f64;
    }
    let n = RUNS as f64;
    let (half, most, gone, burnt) = (half / n / MINUTE, most / n / MINUTE, gone / n / MINUTE, burnt / n);
    println!("hut: half {half:.2} min, 90% {most:.2} min, gone {gone:.2} min, burnt {burnt:.3}");
    assert!((3.0..=5.0).contains(&half), "half alight at {half:.2} min");
    assert!((4.2..=6.9).contains(&most), "90% at {most:.2} min");
    assert!((7.0..=10.0).contains(&gone), "gone at {gone:.2} min");
    assert!(burnt > 0.95, "{burnt:.3} burnt");
}

// ---- FIRE-F2: adopting vanilla fires and what the hooks' entries do

const FIRE: &str = "minecraft:fire";
const BESIDE: Pos = [1, 64, 0];

#[test]
fn a_vanilla_fire_without_a_record_is_adopted_once_with_its_own_block_as_the_picture() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    land.set(BESIDE, FIRE);
    // The mock looks above first; the engine takes the fire already there.
    land.set([0, 65, 0], STONE);
    assert!(camp.adopt_fire(&mut land, BESIDE, Cause::Lightning));
    let fire = camp.fires.at(AT).expect("burning");
    assert_eq!((fire.cause, fire.visual, fire.size), (Cause::Lightning, Some(BESIDE), MIN_SIZE));
    assert_eq!(land.count(FIRE), 1, "no second fire block");
    assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted), "it has its record");
    // Beaten out, its block not cleared yet: it is not lit again.
    assert!(camp.beat(&mut land, BeatTarget::Fire(AT), 2.0));
    assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted));
    run(&mut camp, &mut land, 2);
    assert_eq!(land.count(FIRE), 0);
    assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted), "no fire there any more");
}

#[test]
fn netherrack_fires_bare_fires_and_fires_outside_get_no_record() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    land.set(BESIDE, FIRE);
    land.set([1, 63, 0], "minecraft:netherrack");
    assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted), "infiniburn stays vanilla's");
    // Nothing flammable beside.
    land.set([5, 64, 5], FIRE);
    assert!(!camp.adopt_fire(&mut land, [5, 64, 5], Cause::Adopted));
    // Off the colony's land.
    land.set([400, 64, 0], PLANKS);
    land.set([401, 64, 0], FIRE);
    assert!(!camp.adopt_fire(&mut land, [401, 64, 0], Cause::Adopted));
    assert!(camp.fires.fires.is_empty() && camp.fires.incidents.is_empty());
}

#[test]
fn the_camp_adopts_the_fires_its_scan_saw() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    land.set(BESIDE, FIRE);
    camp.rt.fires = vec![BESIDE];
    camp.fire_tick(&mut land, ADOPT_LOOK + 1);
    assert!(camp.fires.fires.is_empty());
    camp.fire_tick(&mut land, ADOPT_LOOK * 2);
    assert_eq!(camp.fires.at(AT).map(|f| f.cause), Some(Cause::Adopted));
}

#[test]
fn fire_spreading_in_from_outside_becomes_a_spark_and_spread_off_stops_it() {
    use crate::engine::fire::{apply, on_spread};
    let (mut camp, mut land) = (camp(), Land::new());
    let areas = [camp.fire_footprint()];
    let edge = areas[0].rects[0][2];
    let (from, to, wall) = ([edge + 1, 64, 0], [edge, 64, 0], [edge - 1, 64, 0]);
    land.set(wall, PLANKS);
    let mut queue = Vec::new();
    assert!(on_spread(&areas, &mut queue, "fire", from, to));
    camp.rt.blaze.settings.spread = false;
    apply(&mut camp, &mut land, queue.clone());
    assert!(camp.fires.fires.is_empty(), "no spread-in with fire_spread off");
    camp.rt.blaze.settings.spread = true;
    apply(&mut camp, &mut land, queue);
    assert_eq!(camp.fires.at(wall).map(|f| f.cause), Some(Cause::Spread));
}

#[test]
fn a_fuel_puddle_burns_though_only_its_view_names_the_fuel_and_burns_away() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, "foundry_settlements:filth");
    assert!(camp.ignite_at(&mut land, AT, MIN_SIZE, Cause::Debug));
    assert_eq!(camp.fires.at(AT).map(|f| (f.flam, f.hp)), Some((2.0, 30.0)));
    for _ in 0..40 {
        pass(&mut camp, &mut land);
    }
    assert_eq!(land.burnt, [AT]);
}

#[test]
fn intentional_soul_fire_and_safe_heat_blocks_are_not_adopted() {
    let (mut camp, mut land) = (camp(), Land::new());
    land.set(AT, PLANKS);
    for (fire_id, base_id) in [
        ("minecraft:soul_fire", "minecraft:soul_sand"),
        ("minecraft:soul_fire", "minecraft:soul_soil"),
        (FIRE, "minecraft:netherrack"),
        (FIRE, "minecraft:magma_block"),
        (FIRE, "foundry_settlements:fireplace"),
    ] {
        land.set(BESIDE, fire_id);
        land.set([1, 63, 0], base_id);
        assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted), "{fire_id} on {base_id}");
    }
    for safe_block in [
        "minecraft:campfire",
        "minecraft:soul_campfire",
        "minecraft:furnace",
        "minecraft:blast_furnace",
        "foundry_settlements:fireplace",
        "minecraft:candle",
        "minecraft:torch",
        "minecraft:lava",
    ] {
        land.set(BESIDE, safe_block);
        land.set([1, 63, 0], STONE);
        assert!(!camp.adopt_fire(&mut land, BESIDE, Cause::Adopted), "{safe_block}");
    }
    assert!(camp.fires.fires.is_empty() && camp.fires.incidents.is_empty());
}
