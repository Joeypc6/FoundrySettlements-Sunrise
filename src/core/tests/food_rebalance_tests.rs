//! FOOD1 unit tests: rebalanced nutrition for colonists and players, raw-food mood penalty,
//! and server config switches (`food_rebalance`, `food_rebalance_affects_player`).

use super::*;
use crate::core::food::{
    self, ATE_RAW_FOOD, HUNGER_PER_TICK_REBALANCED, HUNGER_PER_TICK_VANILLA, adjust_player_eat,
    colonist_hunger_gain, colonist_nutrition, gives_raw_mood_penalty, hunger_per_tick,
    player_rebalance_active, tooltip_lines,
};
use crate::core::rules::Rules;

#[test]
fn rebalanced_nutrition_requires_multiple_meals_per_day_and_raw_food_costs_mood() {
    let rules = Rules::default();
    assert!(rules.food_rebalance);
    let daily_drain = hunger_per_tick(&rules) * 24_000.0;
    assert!((daily_drain - 60.0).abs() < 1e-4, "rebalanced drain is 60/day: {daily_drain}");

    // Cooked beef restores 4.5 * 5 = 22.5 hunger -> needs > 2 meals per day (2.67).
    let beef_gain = colonist_hunger_gain("minecraft:cooked_beef", true, 1.0);
    assert!(beef_gain > 0.0 && beef_gain < daily_drain / 2.0, "beef should take >2 meals/day: {beef_gain}");

    // Bread is scaled down ~50% vs vanilla (5.0 -> 2.5).
    let bread_rebal = colonist_nutrition("minecraft:bread", true).unwrap();
    let bread_van = colonist_nutrition("minecraft:bread", false).unwrap();
    assert!((bread_rebal - 2.5).abs() < 1e-4);
    assert!((bread_van - 5.0).abs() < 1e-4);

    // Eating raw carrot applies ATE_RAW_FOOD mood penalty; apples and cooked meals do not.
    assert!(gives_raw_mood_penalty("minecraft:carrot"));
    assert!(gives_raw_mood_penalty("minecraft:potato"));
    assert!(!gives_raw_mood_penalty("minecraft:apple"));
    assert!(!gives_raw_mood_penalty("minecraft:sweet_berries"));
    assert!(!gives_raw_mood_penalty("minecraft:bread"));
    assert!(!gives_raw_mood_penalty("minecraft:cooked_beef"));

    // Simulate a colonist eating a raw carrot vs bread in a camp.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:carrot", 2);
    camp.colonists[0].hunger = 10.0;
    let ate = run(&mut camp, &mut m, 500, |_, m| m.eaten == 1);
    assert!(ate);
    assert!(
        camp.colonists[0].thoughts.list.iter().any(|t| t.key == ATE_RAW_FOOD.key),
        "raw carrot should add ate_raw_food thought"
    );

    // Disabling food_rebalance restores vanilla drain and omits the raw-food thought.
    let mut m2 = Mock::default();
    let mut camp2 = camp_with(1, &mut m2);
    camp2.rt.rules.food_rebalance = false;
    stock(&mut m2, "minecraft:carrot", 2);
    camp2.colonists[0].hunger = 10.0;
    assert!(run(&mut camp2, &mut m2, 500, |_, m| m.eaten == 1));
    assert!(
        !camp2.colonists[0].thoughts.list.iter().any(|t| t.key == ATE_RAW_FOOD.key),
        "raw food thought must not fire when food_rebalance is false"
    );
    assert!((hunger_per_tick(&camp2.rt.rules) - HUNGER_PER_TICK_VANILLA).abs() < 1e-6);
    assert!((hunger_per_tick(&Rules::default()) - HUNGER_PER_TICK_REBALANCED).abs() < 1e-6);
}

#[test]
fn player_food_rebalance_respects_server_config_switch() {
    let mut r = Rules::default();
    assert!(player_rebalance_active(&r));

    // Cooked beef: vanilla (+8 food, +12.8 sat) -> rebalanced (+5 food, +5.4 sat).
    // Player starts at (6, 1.0); vanilla would raise them to (14, 13.8).
    let adj = adjust_player_eat("minecraft:cooked_beef", Some((6, 1.0)), (14, 13.8), true, true).unwrap();
    assert_eq!(adj.0, 11); // 6 + round(4.5) = 11
    assert!((adj.1 - 6.4).abs() < 1e-4);

    // Bread: vanilla (+5 food, +6.0 sat) -> rebalanced (+3 food, +2.5 sat).
    let bread = adjust_player_eat("minecraft:bread", Some((10, 2.0)), (15, 8.0), true, true).unwrap();
    assert_eq!(bread.0, 13); // 10 + round(2.5) = 13
    assert!((bread.1 - 4.5).abs() < 1e-4);

    // Fallback when `before` is None subtracts the vanilla - rebalanced delta.
    let fallback = adjust_player_eat("minecraft:cooked_beef", None, (14, 13.8), true, true).unwrap();
    assert_eq!(fallback.0, 11);
    assert!((fallback.1 - 6.4).abs() < 1e-4);

    // Turning off `food_rebalance_affects_player` keeps vanilla player food values.
    r.set("food_rebalance_affects_player", "false").unwrap();
    assert!(!player_rebalance_active(&r));
    assert_eq!(adjust_player_eat("minecraft:cooked_beef", Some((6, 1.0)), (14, 13.8), r.food_rebalance, r.food_rebalance_affects_player), None);
    assert!(tooltip_lines("minecraft:cooked_beef", r.food_rebalance, r.food_rebalance_affects_player).is_empty());

    // Turning off `food_rebalance` also disables player rebalance even if affects_player is true.
    r.set("food_rebalance_affects_player", "true").unwrap();
    r.set("food_rebalance", "false").unwrap();
    assert!(!player_rebalance_active(&r));
    assert_eq!(adjust_player_eat("minecraft:bread", Some((10, 2.0)), (15, 8.0), r.food_rebalance, r.food_rebalance_affects_player), None);

    // Tooltips appear when both switches are on, and raw non-safe foods carry the raw penalty note.
    assert_eq!(tooltip_lines("minecraft:bread", true, true).len(), 1);
    assert_eq!(tooltip_lines("minecraft:carrot", true, true).len(), 2);
    assert_eq!(tooltip_lines("minecraft:apple", true, true).len(), 1);
    assert!(food::def("minecraft:stone").is_none());
}

#[test]
fn a_hungry_colonist_eats_a_modded_food_by_its_component() {
    let pasty = "test_mod:pasty";
    food::learn_foods([
        (pasty.to_owned(), 8.0, 6.0),
        ("minecraft:rotten_flesh".to_owned(), 20.0, 1.0),
        ("minecraft:potato".to_owned(), 20.0, 1.0),
        ("test_mod:water".to_owned(), 0.0, 0.0),
    ]);
    assert_eq!(colonist_nutrition(pasty, true), Some(8.0));
    assert!(food::is_prepared(pasty) && food::is_pack_meal(pasty) && !gives_raw_mood_penalty(pasty));
    assert_eq!(food::portion("minecraft:rotten_flesh", true), Some((4.0, 0.8)), "an own row wins");
    assert_eq!(food::pack_rank("minecraft:rotten_flesh"), Some(2), "a harmful food stays last choice");
    assert_eq!(food::portion("minecraft:potato", true), Some((0.5, 0.3)));
    assert_eq!(food::portion("test_mod:water", true), None);

    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].hunger = crate::core::camp::STARVING - 1.0;
    stock(&mut m, pasty, 1);
    assert!(run(&mut camp, &mut m, 600, |_, m| m.eaten > 0));
    assert_eq!(in_stock(&m, pasty), 0);
    assert!(camp.colonists[0].hunger > crate::core::camp::STARVING + 30.0, "{}", camp.colonists[0].hunger);
}
