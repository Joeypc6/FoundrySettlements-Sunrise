//! #683: meal memory, the food policy at the table and the stove, and the food requests.

use super::*;
use crate::core::camp::STARVING;
use crate::core::jobs::Action;
use crate::core::colonist_requests::run;
use crate::core::colonist_requests::Registry;
use crate::core::diet::{self, MealLog};

const OWNER_ID: u128 = 7;
const MELON: &str = "minecraft:melon_slice";
const BREAD: &str = "minecraft:bread";
const CARROT: &str = "minecraft:carrot";

fn colony(m: &mut Mock, adults: usize) -> Camp {
    let mut camp = camp_with(adults, m);
    camp.rt.stockpiles = vec![STOCK];
    for (id, work) in [(90, Work::Cook), (91, Work::Haul)] {
        camp.workplaces.push(crate::core::camp::Workplace { id, work, tier: 1, origin: [4, 64, 4], rot: 0, station: [4, 64, 4], upgrading: None, style: None, building: String::new() });
    }
    camp
}

fn eat_times(camp: &mut Camp, i: usize, item: &str, n: usize) {
    for k in 0..n {
        camp.ate(i, item, k as u64);
    }
}

fn open_kinds(camp: &Camp) -> Vec<String> {
    camp.asks.open.iter().map(|r| r.kind.trim_start_matches("foundry_settlements:").to_owned()).collect()
}

fn ask(camp: &mut Camp, reg: &Registry, now: u64) {
    camp.rt.asks.next_check = 0;
    camp.asks.last_any = None;
    run::tick(camp, reg, now);
}

#[test]
fn colonists_remember_their_last_meals() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 1);
    eat_times(&mut camp, 0, MELON, 3);
    camp.ate(0, BREAD, 4);
    assert_eq!(camp.colonists[0].meal_log.meals, [MELON, MELON, MELON, BREAD]);
    eat_times(&mut camp, 0, CARROT, diet::MEALS_KEPT + 2);
    assert_eq!(camp.colonists[0].meal_log.meals.len(), diet::MEALS_KEPT, "the oldest meals are forgotten");
    assert!(camp.colonists[0].meal_log.meals.iter().all(|x| x == CARROT));
}

#[test]
fn the_same_food_over_and_over_raises_a_stop_request_when_something_else_is_in_stock() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    stock(&mut m, BREAD, 4);
    let reg = Registry::shipped();
    eat_times(&mut camp, 1, MELON, diet::TIRED_AFTER - 1);
    camp.plan_diet(&m, 0);
    ask(&mut camp, &reg, 10);
    assert!(camp.asks.open.is_empty(), "five of the same is not yet tiresome");
    camp.ate(1, MELON, 20);
    camp.rt.diet_next = 0;
    camp.plan_diet(&m, 30);
    ask(&mut camp, &reg, 40);
    assert_eq!(open_kinds(&camp), ["stop_food_tired"]);
    let open = &camp.asks.open[0];
    assert_eq!((open.name.as_str(), open.subject.as_str(), open.detail.as_str()), ("C1", MELON, "item.minecraft.melon_slice"), "the tired one asks, naming the food");
}

#[test]
fn only_one_food_in_stock_asks_for_another_source_instead() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    stock(&mut m, MELON, 9);
    let reg = Registry::shipped();
    eat_times(&mut camp, 2, MELON, diet::TIRED_AFTER);
    camp.plan_diet(&m, 0);
    ask(&mut camp, &reg, 10);
    assert_eq!(open_kinds(&camp), ["food_source"], "no request to stop the only food");
    let id = camp.asks.open[0].id;
    run::answer(&mut camp, &reg, OWNER_ID, id, "hunt", 20).unwrap();
    assert_eq!(camp.asks.promises.len(), 1);
    assert!(camp.diet.is_empty(), "nothing is forbidden by this answer");
}

#[test]
fn a_food_that_made_two_colonists_sick_is_asked_about() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    stock(&mut m, BREAD, 2);
    stock(&mut m, "minecraft:cooked_beef", 2);
    let reg = Registry::shipped();
    camp.colonists[0].meal_log.fell_sick("minecraft:cooked_beef", 1_000);
    camp.plan_diet(&m, 2_000);
    assert!(camp.rt.asks.signals.iter().all(|s| s.name != "food_sick"), "one poisoning is bad luck");
    camp.colonists[3].meal_log.fell_sick("minecraft:cooked_beef", 3_000);
    camp.rt.diet_next = 0;
    camp.plan_diet(&m, 4_000);
    ask(&mut camp, &reg, 4_100);
    assert_eq!(open_kinds(&camp), ["stop_food_sick"]);
    let sick_long_ago = 4_000 + diet::SICK_WINDOW + 1;
    camp.asks.open.clear();
    camp.rt.asks.signals.clear();
    camp.rt.diet_next = 0;
    camp.plan_diet(&m, sick_long_ago);
    assert!(camp.rt.asks.signals.iter().all(|s| s.name != "food_sick"), "old poisonings are forgotten");
}

#[test]
fn raw_meals_with_a_mood_penalty_raise_a_raw_request() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    stock(&mut m, BREAD, 2);
    let reg = Registry::shipped();
    camp.ate(3, BREAD, 0);
    camp.ate(3, BREAD, 1);
    eat_times(&mut camp, 3, CARROT, 4);
    camp.plan_diet(&m, 10);
    ask(&mut camp, &reg, 20);
    assert_eq!(open_kinds(&camp), ["stop_food_raw"]);
    assert_eq!(camp.asks.open[0].subject, CARROT);
    assert!(MealLog::default().raw_fed().is_none());
}

#[test]
fn accepting_forbids_the_food_and_nobody_takes_it_while_another_is_there() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    stock(&mut m, MELON, 5);
    stock(&mut m, BREAD, 1);
    let reg = Registry::shipped();
    eat_times(&mut camp, 0, MELON, diet::TIRED_AFTER);
    camp.plan_diet(&m, 0);
    ask(&mut camp, &reg, 10);
    let id = camp.asks.open[0].id;
    run::answer(&mut camp, &reg, OWNER_ID, id, "stop", 20).unwrap();
    assert!(camp.diet.forbids(MELON));
    for c in 0..4 {
        camp.colonists[c].hunger = STARVING - 1.0;
        let task = camp.plan_eat(c, &m, 30).expect("bread is there");
        assert!(matches!(&task.stages.back().unwrap().action, Action::Eat { item } if item == BREAD), "{c} takes bread");
        camp.unreserve(STOCK, BREAD, 1);
    }
    camp.colonists[0].hunger = STARVING + 5.0;
    m.containers.get_mut(&STOCK).unwrap().remove(BREAD);
    assert!(camp.plan_eat(0, &m, 40).is_none(), "a hungry colonist waits rather than eat a forbidden food");
}

#[test]
fn a_starving_colonist_eats_a_forbidden_food_and_hates_it() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 2);
    stock(&mut m, MELON, 2);
    camp.diet.forbid(MELON);
    camp.colonists[0].hunger = STARVING - 1.0;
    let task = camp.plan_eat(0, &m, 0).expect("starving beats the rule");
    assert!(matches!(&task.stages.back().unwrap().action, Action::Eat { item } if item == MELON));
    let before = camp.colonists[0].thoughts.total(10, &camp.colonists[0].traits);
    camp.ate(0, MELON, 10);
    let after = camp.colonists[0].thoughts.total(10, &camp.colonists[0].traits);
    assert!(after < before, "{before} -> {after}");
    assert_eq!(camp.colonists[1].thoughts.total(10, &camp.colonists[1].traits), 0, "only the one who ate it minds");
}

#[test]
fn the_cook_does_not_make_a_forbidden_meal() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 1);
    let station = [12, 64, 10];
    m.containers.insert(station, Counts::new());
    camp.rt.stations.push(station);
    stock(&mut m, "minecraft:potato", 4);
    stock(&mut m, "minecraft:coal", 4);
    let jobs = |camp: &mut Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_cooking(m, &mut board);
        board.iter().filter(|j| matches!(j.key, JobKey::CookLoad { .. })).count()
    };
    assert_eq!(jobs(&mut camp, &m), 1, "baked potatoes are wanted");
    camp.diet.forbid("minecraft:baked_potato");
    assert_eq!(jobs(&mut camp, &m), 0, "a forbidden meal is not cooked");
    stock(&mut m, "minecraft:beef", 2);
    assert_eq!(jobs(&mut camp, &m), 1, "something else is still cooked");
}

#[test]
fn a_forbidden_meal_in_stock_does_not_fill_the_meal_target() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 1);
    let station = [12, 64, 10];
    m.containers.insert(station, Counts::new());
    camp.rt.stations.push(station);
    stock(&mut m, "minecraft:potato", 4);
    stock(&mut m, "minecraft:coal", 4);
    stock(&mut m, "minecraft:cooked_beef", camp.meal_target);
    let mut board = Vec::new();
    camp.plan_cooking(&m, &mut board);
    assert!(board.is_empty(), "enough meals");
    camp.diet.forbid("minecraft:cooked_beef");
    camp.plan_cooking(&m, &mut board);
    assert_eq!(board.len(), 1, "nobody eats those, so the cook makes more");
}

#[test]
fn no_kitchen_and_raw_meals_ask_for_one_and_the_promise_counts_a_cook_hut() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    let reg = Registry::shipped();
    camp.workplaces.retain(|w| w.work != Work::Cook);
    eat_times(&mut camp, 2, CARROT, 6);
    camp.plan_diet(&m, 0);
    ask(&mut camp, &reg, 10);
    assert!(open_kinds(&camp).contains(&"cook_hut".to_owned()), "{:?}", open_kinds(&camp));
    let id = camp.asks.open.iter().find(|r| r.kind.ends_with("cook_hut")).unwrap().id;
    run::answer(&mut camp, &reg, OWNER_ID, id, "accept", 20).unwrap();
    assert_eq!(camp.asks.promises.len(), 1);
    camp.workplaces.push(crate::core::camp::Workplace { id: 9, work: Work::Cook, tier: 1, origin: [4, 64, 4], rot: 0, station: [4, 64, 4], upgrading: None, style: None, building: String::new() });
    run::tick(&mut camp, &reg, 30);
    assert_eq!(camp.asks.log.iter().find(|e| e.request == id).unwrap().result, crate::core::colonist_requests::book::Outcome::Kept);
    camp.rt.asks.signals.clear();
    camp.asks.open.clear();
    camp.asks.last.clear();
    camp.rt.diet_next = 0;
    camp.plan_diet(&m, 40);
    assert!(camp.rt.asks.signals.iter().all(|s| s.name != "raw_meals") || !run::eligible(&camp, &reg, 41).iter().any(|d| d.short_id() == "cook_hut"), "no request when a kitchen stands");
}

#[test]
fn refusing_a_stop_request_changes_nothing_and_a_later_change_lifts_the_ban() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 4);
    let reg = Registry::shipped();
    let id = run::fire(&mut camp, &reg, "stop_food_tired", 0).unwrap();
    camp.asks.open.iter_mut().find(|r| r.id == id).unwrap().subject = MELON.into();
    run::answer(&mut camp, &reg, OWNER_ID, id, "later", 10).unwrap();
    assert!(camp.diet.is_empty());
    run::change(&mut camp, &reg, OWNER_ID, "foundry_settlements:stop_food_tired", "stop", 20).unwrap();
    assert!(camp.diet.forbids(MELON), "the changed answer still knows its food");
    run::change(&mut camp, &reg, OWNER_ID, "foundry_settlements:stop_food_tired", "never", 30).unwrap();
    assert!(camp.diet.is_empty(), "taking the answer back allows the food again");
}

#[test]
fn only_a_manager_may_change_the_food_list_and_only_for_real_foods() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 1);
    assert_eq!(run::toggle_food(&mut camp, 0x57A4, MELON), Err(run::RequestError::NotAllowed));
    assert_eq!(run::toggle_food(&mut camp, OWNER_ID, "minecraft:stone"), Err(run::RequestError::NotAFood));
    assert_eq!(run::toggle_food(&mut camp, OWNER_ID, MELON), Ok(true));
    assert_eq!(run::toggle_food(&mut camp, OWNER_ID, MELON), Ok(false));
}

#[test]
fn old_saves_load_and_the_policy_round_trips() {
    let mut m = Mock::default();
    let mut camp = colony(&mut m, 2);
    let plain = serde_json::to_value(&camp).unwrap();
    assert!(plain.get("diet").is_none() && plain["colonists"][0].get("meal_log").is_none(), "nothing is saved while unused");
    let old: Camp = serde_json::from_value(plain).unwrap();
    assert!(old.diet.is_empty() && old.colonists[0].meal_log.is_empty());
    camp.diet.forbid(MELON);
    camp.colonists[0].meal_log.ate(BREAD);
    camp.colonists[0].meal_log.fell_sick(BREAD, 5);
    let back: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    assert!(back.diet.forbids(MELON));
    assert_eq!(back.colonists[0].meal_log, camp.colonists[0].meal_log);
}

#[test]
fn every_food_request_text_exists_in_both_languages() {
    let read = |n: &str| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(format!("{}/assets/foundry_settlements/lang/{n}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
    let (en, de) = (read("en_us"), read("de_de"));
    for key in [
        "thought.foundry_settlements.ate_forbidden_food",
        "screen.foundry_settlements.asks_food",
        "screen.foundry_settlements.asks_food_hint",
        "screen.foundry_settlements.asks_food_allowed",
        "screen.foundry_settlements.asks_food_forbidden",
        "message.foundry_settlements.ask_not_food",
    ] {
        assert!(en.get(key).is_some() && de.get(key).is_some(), "{key}");
    }
}
