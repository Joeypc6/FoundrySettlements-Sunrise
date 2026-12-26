//! TS1 at camp level, the way a test run sees it: a colonist standing outside in the real cold reaches
//! hypothermia and "is freezing" with no override; the numbers are the colony sim's (hypothermia only starts 10 C
//! under the comfort minimum, 16 C bare, so 6 C); and `/foundry debug temp` forces a reading for a while.

use super::*;
use crate::core::temperature::{Climate, Dim, TempWho, outdoor_c};

fn climate(biome_t: f32, day_time: u64) -> Climate {
    Climate { biome_t, frozen: false, raining: false, day_time, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

fn told(camp: &Camp, key: &str) -> bool {
    camp.rt.jail.notes.iter().any(|l| l.key == key)
}

/// One outdoor colonist with no clothes (comfort 16..26 C).
fn outdoors(m: &mut Mock, c: Climate) -> Camp {
    let mut camp = camp_with(1, m);
    m.climate = Some(c);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [30.5, 64.0, 30.5]);
    m.health.insert(id, (20.0, 20.0));
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp
}

#[test]
fn in_the_real_cold_below_zero_the_colonist_gets_hypothermia_and_freezing_with_no_override() {
    let mut m = Mock::default();
    // Midnight on a cold plains night: biome 0.0 (-10 C) and the day's low (-6): -16 C.
    let c = climate(0.0, 20_000);
    assert!(outdoor_c(&c) < 0.0, "{}", outdoor_c(&c));
    let mut camp = outdoors(&mut m, c);
    let hypo_seen = run(&mut camp, &mut m, 3_000, |c, _| c.colonists[0].exposure.hypo > 0.04);
    assert!(hypo_seen, "hypothermia starts: {:?}", camp.colonists[0].exposure);
    let freezing = run(&mut camp, &mut m, 20_000, |c, _| told(c, "message.foundry_settlements.freezing"));
    assert!(freezing, "'is freezing' is announced once it is serious: hypo {}", camp.colonists[0].exposure.hypo);
    assert!(camp.colonists[0].exposure.hypo > 0.35);
}

#[test]
fn seven_degrees_is_cold_but_not_hypothermia_as_in_reference() {
    let mut m = Mock::default();
    // The round-107 reading: ~7 C at midnight. The bare comfort minimum is 16 C and hypothermia starts 10 C under it.
    let c = climate(0.5, 2_000);
    let t = outdoor_c(&c);
    assert!((6.0..16.0).contains(&t), "{t}");
    let mut camp = outdoors(&mut m, c);
    let hypo = run(&mut camp, &mut m, 24_000, |c, _| c.colonists[0].exposure.hypo > 0.0);
    assert!(!hypo, "no hypothermia above 6 C");
    assert!(!told(&camp, "message.foundry_settlements.freezing"));
    assert!(camp.colonists[0].exposure.seen.is_some_and(|s| (s - t).abs() < 0.01), "it met {t} C");
    // The cold thought is held, though.
    assert!(camp.colonists[0].exposure.feel(t, (16.0, 26.0)).iter().any(|(k, _)| *k == "cold"));
}

#[test]
fn debug_temp_forces_freezing_where_it_is_mild_and_runs_out() {
    let mut m = Mock::default();
    let mut camp = outdoors(&mut m, climate(0.8, 8_000));
    let id = camp.colonists[0].id;
    // 23 C outdoors: nothing happens by itself.
    assert!(!run(&mut camp, &mut m, 1_000, |c, _| c.colonists[0].exposure.hypo > 0.0));
    // -40 C for 300 s (6000 ticks).
    let now = m.time;
    camp.set_temp_override(TempWho::Colonist(id), -40.0, Some(300), now);
    assert_eq!(camp.forced_temp(id, [30, 64, 30], now + 1), Some(-40.0));
    let froze = run(&mut camp, &mut m, 5_000, |c, _| told(c, "message.foundry_settlements.freezing"));
    assert!(froze, "hypo {}", camp.colonists[0].exposure.hypo);
    assert_eq!(camp.colonists[0].exposure.seen, Some(-40.0));
    // After the timeout the real reading is back, and it heals.
    run(&mut camp, &mut m, 7_000, |_, m| m.time > now + 6_400);
    assert_eq!(camp.forced_temp(id, [30, 64, 30], m.time), None);
    assert!((camp.colonists[0].exposure.seen.unwrap() - 23.0).abs() < 2.0, "{:?}", camp.colonists[0].exposure.seen);
}

#[test]
fn debug_temp_at_a_position_reaches_those_standing_near_it_and_clear_drops_it() {
    let mut m = Mock::default();
    let mut camp = outdoors(&mut m, climate(0.8, 8_000));
    let id = camp.colonists[0].id;
    camp.set_temp_override(TempWho::Area([30, 64, 30]), -30.0, None, 0);
    assert_eq!(camp.forced_temp(id, [33, 64, 28], 5), Some(-30.0));
    assert_eq!(camp.forced_temp(id, [60, 64, 60], 5), None, "far away");
    // The colonist's own override wins over the area's.
    camp.set_temp_override(TempWho::Colonist(id), 50.0, None, 0);
    assert_eq!(camp.forced_temp(id, [30, 64, 30], 5), Some(50.0));
    camp.clear_temp_override();
    assert_eq!(camp.forced_temp(id, [30, 64, 30], 5), None);
}

#[test]
fn an_exposure_death_is_remembered_by_its_cause_not_the_kill_that_carried_it() {
    for (temp, cause) in [(-60.0, "hypothermia"), (90.0, "heatstroke")] {
        let mut m = Mock::default();
        let mut camp = outdoors(&mut m, climate(0.8, 8_000));
        let id = camp.colonists[0].id;
        camp.set_temp_override(TempWho::Colonist(id), temp, None, m.time);
        assert!(run(&mut camp, &mut m, 40_000, |_, m| !m.killed.is_empty()), "{cause}");
        camp.died(id, "minecraft:generic_kill", [30, 64, 30], m.time);
        assert_eq!(camp.memorials.last().map(|x| x.cause.as_str()), Some(cause));
    }
}

#[test]
fn a_kill_with_no_exposure_death_keeps_its_cause() {
    let mut m = Mock::default();
    let mut camp = outdoors(&mut m, climate(0.8, 8_000));
    let id = camp.colonists[0].id;
    camp.died(id, "minecraft:generic_kill", [30, 64, 30], m.time);
    assert_eq!(camp.memorials.last().map(|x| x.cause.as_str()), Some("minecraft:generic_kill"));
}
