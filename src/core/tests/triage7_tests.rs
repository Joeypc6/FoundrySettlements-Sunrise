//! PC temp-1497 replayed: the finished residence, a fireplace at 3 100 32 and ice at 4 100 31, fuelled with
//! one coal. The run read the room 200 ticks after fuelling (one heating pass: 17.5 -> 18.2 C) and the ice
//! 800 ticks after it. The room's furnace is cold: the fireplace is its only heater.

use super::*;
use crate::core::blueprint::Blueprint;
use crate::core::camp::{Camp, PLAN_EVERY};
use crate::core::heating::cooler_life;
use crate::core::temperature::{outdoor_c, Climate, Dim, Source};

const RESIDENCE1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json");
const FIRE: Pos = [3, 100, 32];
const SECOND_FIRE: Pos = [1, 100, 32];
const ICE: Pos = [4, 100, 31];

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.to_owned(), mature: false }
}

/// The run's site and hut, its room measured once. `biome_t` 0.7 is the run's pale garden (17.5 C at noon).
fn residence(biome_t: f32, fires: &[Pos]) -> (Mock, Camp) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.climate = Some(Climate { biome_t, frozen: false, raining: false, day_time: 6000, dim: Dim::Overworld, y: 100, season_c: 0.0 });
    for x in -20..=20 {
        for z in 12..=44 {
            m.blocks.insert([x, 99, z], solid("minecraft:grass_block"));
        }
    }
    let mut camp = camp_with(0, &mut m);
    camp.center = [0, 100, 22];
    camp.zones.clear();
    let blueprint = Blueprint::from_import("residence_1", "medievaloak", RESIDENCE1).unwrap();
    let order = camp.add_order(blueprint, [0, 100, 30], 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        let at = o.part_pos(i);
        m.blocks.insert(at, solid(&part.block));
        if let Some((p, _, _)) = crate::core::blueprint::second_half(&part.block, at, part.facing) {
            m.blocks.insert(p, solid(&part.block));
        }
    }
    assert!(camp.finish_order(order, m.time));
    camp.rescan_rooms(&m);
    for &f in fires {
        m.blocks.insert(f, solid("foundry_settlements:fireplace"));
    }
    m.blocks.insert(ICE, solid("minecraft:ice"));
    camp.rt.rooms.mark_all(m.time);
    plan(&mut camp, &mut m, PLAN_EVERY);
    for &f in fires {
        assert!(camp.feed_fireplace(f, "minecraft:coal"));
    }
    (m, camp)
}

/// `ticks` of the camp's room updates at the planner's pace.
fn plan(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    for _ in 0..ticks / PLAN_EVERY {
        m.time += PLAN_EVERY;
        camp.update_rooms(m);
    }
}

fn room_c(camp: &Camp) -> f32 {
    camp.rt.rooms.rooms.iter().find(|r| r.thermal.sources.contains(&(FIRE, Source::Fireplace))).and_then(|r| r.t_c).expect("the fireplace's room is measured")
}

#[test]
fn the_runs_room_warms_one_pass_at_a_time_up_to_the_thermostat() {
    let (mut m, mut camp) = residence(0.7, &[FIRE]);
    let outdoor = outdoor_c(&m.climate.unwrap());
    assert!((outdoor - 17.5).abs() < 0.1, "{outdoor}");
    let room = camp.rt.rooms.room_at([2, 100, 30]).expect("the player's spot is in the room");
    assert!(room.thermal.sources.contains(&(FIRE, Source::Fireplace)) && room.thermal.sources.contains(&(ICE, Source::Ice)), "{:?}", room.thermal.sources);
    assert!((room_c(&camp) - outdoor).abs() < 0.1, "{}", room_c(&camp));
    // One pass, as the run read it.
    plan(&mut camp, &mut m, 120);
    let first = room_c(&camp);
    assert!((first - 18.2).abs() < 0.15, "{first}");
    // The fireplace stops at 21 C: never 5 C above this outdoor temperature.
    plan(&mut camp, &mut m, 2400);
    let settled = room_c(&camp);
    assert!((20.0..22.0).contains(&settled), "{settled}");
}

#[test]
fn two_fireplaces_warm_the_room_five_degrees_within_the_runs_time_on_a_cold_day() {
    let (mut m, mut camp) = residence(0.0, &[FIRE, SECOND_FIRE]);
    let before = room_c(&camp);
    plan(&mut camp, &mut m, 800);
    let after = room_c(&camp);
    assert!(after >= before + 5.0, "{before} -> {after}");
}

/// Placed ice lasts its life (2.5 days), warm room or not: it is a cooler that is used up, not a thermometer.
#[test]
fn ice_by_the_fire_outlives_the_run_and_is_gone_after_its_life() {
    let (mut m, mut camp) = residence(0.7, &[FIRE]);
    plan(&mut camp, &mut m, 800);
    assert!(room_c(&camp) > 0.0);
    assert!(camp.heating.melted.is_empty());
    plan(&mut camp, &mut m, cooler_life(Source::Ice));
    assert_eq!(camp.heating.melted, vec![ICE]);
}
