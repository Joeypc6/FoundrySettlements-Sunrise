//! The town hall overview: the stocked food and the days it lasts, and the dated recent events.

use super::*;
use crate::core::chronicle::{What, KEEP};
use crate::core::ui::view::{Body, Overview, Txt, View};

const DAY: u64 = 24_000;

fn overview(camp: &Camp, m: &Mock) -> Overview {
    let live = screens::Live { stock: m.containers[&STOCK].clone(), ..Default::default() };
    let view = crate::core::ui::build::view(camp, screens::Screen::Camp, camp.owner, &live, 0).unwrap().0;
    // What the client reads back is what the server built.
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    match view.body {
        Body::Overview(o) => o,
        other => panic!("{other:?}"),
    }
}

fn english(t: &Txt) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang/en_us.json");
    let en: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    t.render(&|k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned))
}

fn events(camp: &Camp, m: &Mock) -> Vec<String> {
    overview(camp, m).events.iter().map(english).collect()
}

#[test]
fn the_orders_page_no_longer_repeats_the_power_readout() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.power.generation_eu = 100;
    let view = crate::core::ui::build::view(&camp, screens::Screen::Orders, camp.owner, &Default::default(), 0).unwrap().0;
    let Body::Zones(p) = view.body else { panic!("{:?}", view.body) };
    let mut keys = Vec::new();
    p.rows.iter().for_each(|r| r.keys(&mut keys));
    assert!(!keys.iter().any(|k| k.contains("hall_power")), "{keys:?}");
}

#[test]
fn the_food_is_the_stock_against_the_meal_target_and_the_days_it_lasts() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.meal_target = 64;
    let o = overview(&camp, &m);
    assert_eq!((o.food, o.meals, o.food_days, o.fed), (0, 0, Some(0), 100), "an empty larder");
    // Under food_rebalance (default on): bread feeds 12.5 hunger; two colonists lose 120 a day -> 32 loaves last 3 days.
    stock(&mut m, "minecraft:bread", 32);
    stock(&mut m, "minecraft:cobblestone", 64);
    let o = overview(&camp, &m);
    assert_eq!((o.food, o.meals, o.meal_target, o.food_days), (50, 32, 64, Some(3)));
    // A Gourmand eats half as much again (150/day total), so 400 hunger lasts 2 days.
    camp.colonists[0].traits = vec![Trait::Gourmand];
    assert_eq!(overview(&camp, &m).food_days, Some(2));
    // With food_rebalance off: legacy bread (25) and drain (40/day) -> 8 days with a Gourmand.
    camp.rt.rules.food_rebalance = false;
    assert_eq!(overview(&camp, &m).food_days, Some(8));
    camp.rt.rules.food_rebalance = true;
    // Over the target is still 100%.
    stock(&mut m, "minecraft:cooked_beef", 100);
    assert_eq!(overview(&camp, &m).food, 100);
    camp.colonists.clear();
    assert_eq!(overview(&camp, &m).food_days, None, "nobody to feed");
}

#[test]
fn recent_events_list_arrivals_deaths_buildings_research_and_raids_with_their_day() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    assert!(events(&camp, &m).is_empty());
    let ada = camp.recruit(1, "Ada", 10).unwrap();
    camp.recruit(2, "Bo", DAY + 5).unwrap();
    assert_eq!(events(&camp, &m), ["Day 2: Bo joined", "Day 1: Ada joined"]);

    let order = camp.add_order(Blueprint::named("workshop").unwrap(), [4, 64, 4], 0, None).unwrap();
    assert!(camp.finish_order(order, 2 * DAY));
    camp.rt.last_tick = Some(3 * DAY);
    let node = crate::core::research_tree::tree().nodes.iter().find(|n| !n.autostart).unwrap();
    crate::core::research_tree::complete(&mut camp, &node.id);
    camp.chronicle_add(What::Raid, "3", 4 * DAY);
    camp.died(ada, "test", [0, 64, 0], 5 * DAY);
    camp.rt.last_tick = Some(6 * DAY);
    let want = ["Day 6: Ada died".to_owned(), "Day 5: 3 raiders came".to_owned(), format!("Day 4: {} researched", node.name), "Day 3: Built workshop".to_owned(), "Day 2: Bo joined".to_owned()];
    assert_eq!(events(&camp, &m), want, "five lines, newest first");

    // The chronicle keeps the newest and survives a save.
    for k in 0..20 {
        camp.chronicle_add(What::Raid, k.to_string(), 7 * DAY + k);
    }
    assert_eq!(camp.chronicle.len(), KEEP);
    let saved = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.chronicle, camp.chronicle);
    assert_eq!(events(&loaded, &m)[0], "Day 8: 19 raiders came");
}
