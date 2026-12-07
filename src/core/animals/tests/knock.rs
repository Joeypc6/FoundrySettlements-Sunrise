//! `animals_tests::knock`.

use crate::core::animals::Settings;
use crate::core::animals::knock::{
    BED_TICK_STEP, Blow, Hit, downed_box, is_forced_damage_type, is_hard_excluded_kind, knock,
    wake_at, wake_health,
};

#[test]
fn lethal_blow_rolls_death_down_percent() {
    let rules = Settings::default();
    let blow = Blow { health_after: 0.0, max: 10.0, lethal: true, ..Default::default() };
    assert_eq!(knock(&blow, &rules, 0), Hit::Down);
    assert_eq!(knock(&blow, &rules, 32), Hit::Down);
    assert_eq!(knock(&blow, &rules, 33), Hit::Die);
    assert_eq!(knock(&blow, &rules, 99), Hit::Die);
}

#[test]
fn low_health_blow_rolls_at_or_below_quarter_max() {
    let rules = Settings::default();
    let at_quarter = Blow { health_after: 2.5, max: 10.0, ..Default::default() };
    assert_eq!(knock(&at_quarter, &rules, 0), Hit::Down);
    assert_eq!(knock(&at_quarter, &rules, 14), Hit::Down);
    assert_eq!(knock(&at_quarter, &rules, 15), Hit::Hurt);
    let above_quarter = Blow { health_after: 2.6, max: 10.0, ..Default::default() };
    assert_eq!(knock(&above_quarter, &rules, 0), Hit::Hurt);
}

#[test]
fn blunt_always_downs_and_never_kills_a_standing_animal() {
    let mut rules = Settings::default();
    rules.death_down_percent = 0;
    rules.low_health_down_percent = 0;
    let lethal = Blow { health_after: 0.0, max: 10.0, blunt: true, lethal: true, ..Default::default() };
    assert_eq!(knock(&lethal, &rules, 99), Hit::Down);
    let low = Blow { health_after: 2.5, max: 10.0, blunt: true, ..Default::default() };
    assert_eq!(knock(&low, &rules, 99), Hit::Down);
    let healthy = Blow { health_after: 3.0, max: 10.0, blunt: true, ..Default::default() };
    assert_eq!(knock(&healthy, &rules, 0), Hit::Hurt);
}

#[test]
fn already_downed_animal_dies_on_any_lethal_blow() {
    let mut rules = Settings::default();
    rules.death_down_percent = 100;
    let lethal_blunt = Blow {
        health_after: 0.0,
        max: 10.0,
        blunt: true,
        lethal: true,
        already_down: true,
        ..Default::default()
    };
    assert_eq!(knock(&lethal_blunt, &rules, 0), Hit::Die);
    let non_lethal = Blow {
        health_after: 1.0,
        max: 10.0,
        blunt: true,
        already_down: true,
        ..Default::default()
    };
    assert_eq!(knock(&non_lethal, &rules, 0), Hit::Hurt);
}

#[test]
fn forced_death_skips_the_roll_even_for_blunt_at_hundred_percent() {
    let mut rules = Settings::default();
    rules.death_down_percent = 100;
    rules.low_health_down_percent = 100;
    let lethal = Blow {
        health_after: 0.0,
        max: 10.0,
        blunt: true,
        lethal: true,
        forced_death: true,
        ..Default::default()
    };
    assert_eq!(knock(&lethal, &rules, 0), Hit::Die);
    let non_lethal = Blow {
        health_after: 1.0,
        max: 10.0,
        blunt: true,
        forced_death: true,
        ..Default::default()
    };
    assert_eq!(knock(&non_lethal, &rules, 0), Hit::Hurt);
}

#[test]
fn rules_at_zero_and_hundred_and_switches_off() {
    let mut rules = Settings::default();
    rules.death_down_percent = 0;
    rules.low_health_down_percent = 0;
    let lethal = Blow { health_after: 0.0, max: 10.0, lethal: true, ..Default::default() };
    let low = Blow { health_after: 2.0, max: 10.0, ..Default::default() };
    for roll in 0..100 {
        assert_eq!(knock(&lethal, &rules, roll), Hit::Die);
        assert_eq!(knock(&low, &rules, roll), Hit::Hurt);
    }
    rules.death_down_percent = 100;
    rules.low_health_down_percent = 100;
    for roll in 0..100 {
        assert_eq!(knock(&lethal, &rules, roll), Hit::Down);
        assert_eq!(knock(&low, &rules, roll), Hit::Down);
    }
    rules.downed = false;
    let blunt_lethal = Blow { blunt: true, ..lethal };
    assert_eq!(knock(&blunt_lethal, &rules, 0), Hit::Die);
    rules.downed = true;
    rules.animals = false;
    assert_eq!(knock(&blunt_lethal, &rules, 0), Hit::Die);
}

#[test]
fn wake_timer_and_bed_speed() {
    let mut rules = Settings::default();
    assert_eq!(wake_at(1000, &rules, false), 3400);
    assert_eq!(wake_at(1000, &rules, true), 2200);
    rules.downed_seconds = 20;
    assert_eq!(wake_at(500, &rules, false), 900);
    assert_eq!(wake_at(500, &rules, true), 700);
    let mut until = wake_at(500, &rules, false);
    let mut now = 500;
    while now < until {
        now += BED_TICK_STEP;
        until = until.saturating_sub(BED_TICK_STEP);
    }
    assert_eq!(now, wake_at(500, &rules, true));
}

#[test]
fn wake_health_box_damage_types_and_exclusions() {
    assert!((wake_health(1.0, 10.0) - 3.0).abs() < 1e-6);
    assert!((wake_health(6.0, 10.0) - 6.0).abs() < 1e-6);
    assert!((wake_health(12.0, 10.0) - 10.0).abs() < 1e-6);
    assert!((wake_health(0.5, 4.0) - 1.2).abs() < 1e-6);
    assert!((wake_health(0.5, 3.0) - 1.0).abs() < 1e-6);
    assert_eq!(downed_box(0.4), [0.6, 0.5, 0.3]);
    assert_eq!(downed_box(0.9), [0.9, 0.5, 0.3]);
    assert!(is_forced_damage_type(&format!("minecraft:{}", "generic_kill")));
    assert!(is_forced_damage_type("generic_kill"));
    assert!(is_forced_damage_type("minecraft:out_of_world"));
    assert!(!is_forced_damage_type("minecraft:player_attack"));
    assert!(is_hard_excluded_kind("minecraft:player"));
    assert!(is_hard_excluded_kind("foundry_settlements:colonist"));
    assert!(is_hard_excluded_kind("minecraft:ender_dragon"));
    assert!(is_hard_excluded_kind("minecraft:wither"));
    assert!(is_hard_excluded_kind("minecraft:warden"));
    assert!(is_hard_excluded_kind("foundry_settlements:barbarian"));
    assert!(!is_hard_excluded_kind("minecraft:cow"));
    assert!(!is_hard_excluded_kind("minecraft:spider"));
    assert!(!is_hard_excluded_kind("minecraft:camel"));
}
