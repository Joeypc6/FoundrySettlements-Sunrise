//! Food in the pack: eating uses the item up, gives hunger, saturation and effects, and restocks at home.

use crate::core::jobs::{Action, Detail, Job};
use super::*;
use crate::core::food::{PACK_MEALS, effects, pack_rank, portion};
use crate::core::pack_food::keep_pack;

fn carry(m: &mut Mock, camp: &Camp, item: &str, n: u32) {
    add(m.cargo.entry(camp.colonists[0].id).or_default(), item, n);
}

fn carried(m: &Mock, camp: &Camp, item: &str) -> u32 {
    m.cargo.get(&camp.colonists[0].id).and_then(|c| c.get(item)).copied().unwrap_or(0)
}

#[test]
fn treats_and_bad_food_have_portions_ranks_and_effects() {
    assert_eq!(portion("minecraft:golden_apple", false), Some((4.0, 9.6)));
    assert_eq!(portion("minecraft:rotten_flesh", true), Some((4.0, 0.8)));
    assert_eq!(portion("minecraft:stone", true), None);
    assert_eq!(pack_rank("minecraft:bread"), Some(0));
    assert_eq!(pack_rank("minecraft:suspicious_stew"), Some(1));
    assert_eq!(pack_rank("minecraft:rotten_flesh"), Some(2));
    assert_eq!(effects("minecraft:golden_apple").len(), 2);
    assert_eq!(effects("minecraft:rotten_flesh")[0].id, "minecraft:hunger");
    assert!(effects("minecraft:bread").is_empty());
}

#[test]
fn keeps_only_a_few_meals_back_from_storage() {
    let mut cargo = Counts::new();
    add(&mut cargo, "minecraft:bread", 10);
    add(&mut cargo, "minecraft:stone", 4);
    keep_pack(&mut cargo, PACK_MEALS);
    assert_eq!(cargo.get("minecraft:bread"), Some(&(10 - PACK_MEALS)));
    assert_eq!(cargo.get("minecraft:stone"), Some(&4));
}

#[test]
fn far_from_stock_eats_from_the_pack_with_hunger_saturation_and_effects() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:bread", 2);
    m.pos.insert(camp.colonists[0].id, [200.0, 64.0, 0.0]);
    carry(&mut m, &camp, "minecraft:golden_apple", 1);
    camp.colonists[0].hunger = 10.0;
    assert!(run(&mut camp, &mut m, 50, |_, m| m.eaten == 1));
    assert_eq!(carried(&m, &camp, "minecraft:golden_apple"), 0);
    assert!(camp.colonists[0].hunger > 10.0);
    assert!(camp.colonists[0].saturation > 0.0);
    assert!(m.effects.iter().any(|(e, ..)| e == "minecraft:regeneration"));
    assert!(m.effects.iter().any(|(e, ..)| e == "minecraft:absorption"));
}

#[test]
fn suspicious_stew_gives_the_effect_it_carries() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.stew = vec![("minecraft:night_vision".into(), 100)];
    carry(&mut m, &camp, "minecraft:suspicious_stew", 1);
    camp.colonists[0].hunger = 5.0;
    assert!(run(&mut camp, &mut m, 50, |_, m| m.eaten == 1));
    assert!(m.effects.contains(&("minecraft:night_vision".to_owned(), 100, 0)));
}

#[test]
fn saturation_is_used_before_hunger() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    c.hunger = 40.0;
    c.feed(10.0, 8.0);
    c.drain_hunger(5.0);
    assert_eq!((c.hunger, c.saturation), (50.0, 3.0));
    c.drain_hunger(5.0);
    assert_eq!((c.hunger, c.saturation), (48.0, 0.0));
}

#[test]
fn refills_the_pack_at_home_from_surplus_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:bread", 20);
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 1000, |_, m| m.cargo.get(&id).and_then(|c| c.get("minecraft:bread")) == Some(&PACK_MEALS)));
    assert_eq!(total(&m, "minecraft:bread"), 20);
}

#[test]
fn scarce_stock_is_not_pocketed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:bread", 2);
    run(&mut camp, &mut m, 400, |_, _| false);
    assert_eq!(carried(&m, &camp, "minecraft:bread"), 0);
}

#[test]
fn a_hunger_effect_drains_over_its_duration() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    c.hunger = 50.0;
    c.saturation = 0.0;
    camp.food_effects(0, &mut m, "minecraft:pufferfish", vec![]);
    assert_eq!(camp.colonists[0].hunger, 50.0, "nothing is taken at once");
    assert_eq!(camp.colonists[0].hunger_effect, Some((300, 2)));
    camp.colonists[0].tick_hunger_effect(100);
    assert!((camp.colonists[0].hunger - (50.0 - 1.875)).abs() < 0.001);
    camp.colonists[0].tick_hunger_effect(1000);
    assert!((camp.colonists[0].hunger - (50.0 - 5.625)).abs() < 0.001);
    assert_eq!(camp.colonists[0].hunger_effect, None);
}

#[test]
fn a_saturation_stew_feeds_the_colonist() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hunger = 20.0;
    camp.colonists[0].saturation = 0.0;
    camp.food_effects(0, &mut m, "minecraft:suspicious_stew", vec![("minecraft:saturation".into(), 7)]);
    assert_eq!((camp.colonists[0].hunger, camp.colonists[0].saturation), (55.0, 55.0));
}

#[test]
fn an_old_save_loads_without_a_hunger_effect() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let mut saved = serde_json::to_value(&camp.colonists[0]).unwrap();
    saved.as_object_mut().unwrap().remove("hunger_effect");
    let loaded: Colonist = serde_json::from_value(saved).unwrap();
    assert_eq!(loaded.hunger_effect, None);
}

#[test]
fn a_busy_colonist_refills_before_a_job_away_from_home() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:bread", 20);
    camp.rt.stockpiles = vec![STOCK];
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.restock_meals(0, &m, [11, 64, 11], &[], &mut stages, &mut reserved);
    assert!(stages.is_empty(), "beside the store it is fed from stock");
    camp.restock_meals(0, &m, [200, 64, 0], &[], &mut stages, &mut reserved);
    assert_eq!(stages.len(), 1);
    assert!(stages[0].optional, "an empty meal chest does not fail the job");
    assert_eq!(reserved, vec![(STOCK, "minecraft:bread".to_owned(), PACK_MEALS)]);
}

#[test]
fn a_rescue_does_not_wait_for_a_meal_refill() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    stock(&mut m, "minecraft:bread", 20);
    camp.rt.stockpiles = vec![STOCK];
    let at = [200, 64, 0];
    let haul = Job { key: JobKey::Patrol { post: 0 }, at, urgent: false, detail: Detail::Patrol };
    let meals = |t: &Task| t.stages.iter().filter(|s| matches!(s.action, Action::Take { .. })).count();
    assert_eq!(meals(&camp.stage_job(0, &haul, &m, 0).unwrap()), 1);
    let patient = camp.colonists[1].id.0;
    let rescue = Job { key: JobKey::Rescue { patient }, at, urgent: true, detail: Detail::Rescue { to: CENTER } };
    camp.rt.reserved.clear();
    assert_eq!(meals(&camp.stage_job(0, &rescue, &m, 0).unwrap()), 0);
}
