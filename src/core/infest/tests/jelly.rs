//! I6 hive jelly tests.

use crate::core::{deteriorate, food, infest::HIVE_JELLY, perish, poison, traders};

#[test]
fn jelly_food_properties_are_integrated() {
    assert_eq!(food::colonist_nutrition(HIVE_JELLY, false), Some(2.0));
    assert_eq!(food::colonist_nutrition(HIVE_JELLY, true), Some(2.0));
    assert!(!food::gives_raw_mood_penalty(HIVE_JELLY));
    assert_eq!(perish::rot_days(HIVE_JELLY), None);
    assert!(perish::is_food(HIVE_JELLY));
    assert!(deteriorate::base_rate(HIVE_JELLY) > 0.0);
    assert_eq!(poison::p_raw(HIVE_JELLY), 0.02);
    assert_eq!(traders::value(HIVE_JELLY), Some(2));
}

#[test]
fn eating_jelly_restores_recreation_and_clamps() {
    let mut recreation = crate::core::recreation::Recreation::default();
    let before = recreation.level;
    recreation.on_eat(HIVE_JELLY);
    assert_eq!(recreation.level, (before + 8.0).min(100.0));
    recreation.level = 99.0;
    recreation.on_eat(HIVE_JELLY);
    assert_eq!(recreation.level, 100.0);
}

#[test]
fn jelly_stands_in_for_the_meat_in_rabbit_stew() {
    let recipe: serde_json::Value = serde_json::from_str(include_str!("../../../../data/foundry_settlements/recipe/rabbit_stew_hive_jelly.json")).unwrap();
    assert_eq!(recipe["result"]["id"], "minecraft:rabbit_stew");
    assert_eq!(recipe["key"]["J"], HIVE_JELLY);
    assert_eq!(recipe["pattern"].as_array().unwrap().iter().flat_map(|row| row.as_str().unwrap().chars()).filter(|&c| c == 'J').count(), 1);
    let mut recreation = crate::core::recreation::Recreation::default();
    let before = recreation.level;
    recreation.on_eat("minecraft:rabbit_stew");
    assert_eq!(recreation.level, before);
}
