use super::*;
use crate::core::Work;
use crate::core::blueprint;
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{Consumption, Input, Output, Recipe, RecipeGraph, TagSnapshot};
use crate::core::screens::Live;
use crate::core::ui::build;
use crate::core::ui::compose::{self, Env};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::no_cut_tests::mc_measure;
use std::collections::HashMap;

const PROCESSOR: &str = "ae2:logic_processor";

fn item(id: &str) -> Ingredient {
    Ingredient::Item { id: id.into(), metadata: Metadata::Exact { components: None, damage: None } }
}

fn recipe(id: &str, station: &str, kind: &str, inputs: &[(&str, Consumption)], output: &str) -> Recipe {
    Recipe {
        id: id.into(),
        kind: kind.into(),
        station: Some(BlockId(station.into())),
        time_ticks: Some(1),
        energy: Some(0),
        inputs: Some(inputs.iter().map(|(i, c)| Input { ingredient: item(i), amount: Some(1), consumption: *c }).collect()),
        outputs: Some(vec![Output { ingredient: item(output), amount: Some(1), chance: Some(1.0) }]),
    }
}

fn registry() -> RecipeRegistry {
    use Consumption::{Consumed, Reusable};
    let recipes = vec![
        recipe("t:logic", "ae2:inscriber", "ae2:inscriber", &[("ae2:logic_processor_press", Reusable), ("minecraft:gold_ingot", Consumed)], "ae2:printed_logic_processor"),
        recipe("t:silicon", "ae2:inscriber", "ae2:inscriber", &[("ae2:silicon_press", Reusable), ("ae2:silicon", Consumed)], "ae2:printed_silicon"),
        recipe("t:processor", "minecraft:crafting_table", "minecraft:crafting", &[("ae2:printed_logic_processor", Consumed), ("minecraft:redstone", Consumed), ("ae2:printed_silicon", Consumed)], PROCESSOR),
    ];
    RecipeRegistry::new(RecipeGraph { generation: 1, recipes, diagnostics: vec![] }, TagSnapshot::new(1, HashMap::new(), HashMap::new())).unwrap()
}

fn stock(without: &str) -> Counts {
    ["ae2:logic_processor_press", "minecraft:gold_ingot", "ae2:silicon_press", "ae2:silicon", "minecraft:redstone"]
        .into_iter()
        .filter(|i| *i != without)
        .map(|i| (i.to_owned(), 4))
        .collect()
}

fn machines(kinds: &[&str]) -> Vec<Machine> {
    kinds.iter().map(|k| Machine { id: format!("{k}@1"), kind: BlockId((*k).into()) }).collect()
}

fn rows(without: &str, kinds: &[&str]) -> Vec<Row> {
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    tree_rows(&camp, Some(&registry()), PROCESSOR, 1, &stock(without), &machines(kinds)).0
}

fn keys(rows: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    rows.iter().for_each(|r| r.keys(&mut out));
    out.into_iter().map(|k| k.replace("ui.foundry_settlements.", "")).collect()
}

fn count(keys: &[String], key: &str) -> usize {
    keys.iter().filter(|k| *k == key).count()
}

const ALL: [&str; 2] = ["ae2:inscriber", "minecraft:crafting_table"];

#[test]
fn three_steps_show_the_mold_swap_and_the_permission() {
    let k = keys(&rows("", &ALL));
    assert_eq!(count(&k, "make_step"), 3, "{k:?}");
    assert_eq!(count(&k, "make_mold"), 2);
    assert_eq!(count(&k, "make_mold_swap"), 1);
    assert_eq!(count(&k, "make_from_step"), 2);
    assert_eq!(count(&k, "make_waiting"), 3, "a colony job asks for every step's output");
}

#[test]
fn a_missing_input_and_a_missing_machine_say_why() {
    let k = keys(&rows("minecraft:gold_ingot", &ALL));
    assert_eq!(count(&k, "make_blocked"), 1, "{k:?}");
    assert_eq!(count(&k, "make_no_recipe"), 1);
    let k = keys(&rows("", &["minecraft:crafting_table"]));
    assert_eq!(count(&k, "make_no_machine"), 1, "{k:?}");
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    let loading = tree_rows(&camp, None, PROCESSOR, 1, &stock(""), &[]).0;
    assert_eq!(count(&keys(&loading), "make_loading"), 1);
}

#[test]
fn only_stations_that_feed_the_item_are_searched() {
    let r = registry();
    assert_eq!(stations_wanted(&r, PROCESSOR).into_iter().collect::<Vec<_>>(), ALL);
    assert!(stations_wanted(&r, "minecraft:dirt").is_empty());
}

#[test]
fn the_tree_fits_the_full_size_window_in_en_us_and_de_de() {
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    for lang in [include_str!("../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../assets/foundry_settlements/lang/de_de.json")] {
        let lang: HashMap<String, String> = serde_json::from_str(lang).unwrap();
        let tr = |key: &str| lang.get(key).cloned();
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [0.0, 0.0], pressed: None };
        for (without, kinds) in [("", &ALL[..]), ("minecraft:gold_ingot", &ALL[..]), ("", &ALL[1..])] {
            let live = Live { make: Some(MakeLive { item: PROCESSOR.into(), amount: 1, rows: rows(without, kinds), offer: Offer::Order }), ..Default::default() };
            let (view, t) = build::view(&camp, Screen::Recipe(RecipeRef::Request(1)), camp.owner, &live, 0).expect("a window");
            assert_eq!(crate::core::ui::view::View::decode(&view.encode()), Some(view.clone()));
            assert_eq!(build::resolve(&t, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Requests)));
            let first = compose::compose(&view, 0, &env);
            let max = first.list.as_ref().map_or(0, |l| l.geom.max_scroll());
            for scroll in 0..=max {
                let frame = compose::compose(&view, scroll, &env);
                assert!(frame.cuts.iter().all(|c| c.table_cell), "scroll {scroll}: {:?}", frame.cuts);
            }
        }
    }
}

#[test]
fn missing_items_open_their_tree_and_vanish_with_the_shortage() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let order = camp.place_order(blueprint::hut(Work::Farm, 1), [40, 64, 40], 0, None, &[], None).unwrap();
    camp.rt.build_supply.set_order(order, Vec::new(), vec![("minecraft:oak_planks".into(), 4)]);
    let target = RecipeRef::Missing { order, hash: hash("minecraft:oak_planks") };
    assert_eq!(resolve(&camp, target), Some(("minecraft:oak_planks".into(), 4)));

    let (_, list) = build::view(&camp, Screen::MakeList(None), camp.owner, &Live::default(), 0).unwrap();
    assert!(list.offers(&Click::Open(Screen::Recipe(target))), "{:?}", list.rows);
    let (_, orders) = build::view(&camp, Screen::WorkOrders(0), camp.owner, &Live::default(), 0).unwrap();
    assert_eq!(build::resolve(&orders, Id::new(Act::OrderRecipe, 0)), Some(Click::Open(Screen::MakeList(Some(order)))));
    assert_eq!(build::resolve(&orders, Id::new(Act::OrderRecipe, 1)), None);
    let (_, requests) = build::view(&camp, Screen::Requests, camp.owner, &Live::default(), 0).unwrap();
    assert_eq!(build::resolve(&requests, Id::new(Act::RequestRecipe, 0)), None, "no request, no tree");

    camp.rt.build_supply.set_order(order, Vec::new(), Vec::new());
    assert_eq!(resolve(&camp, target), None);
    assert_eq!(resolve(&camp, RecipeRef::Request(9)), None);
}

#[test]
fn the_tree_is_readable_at_true_size_on_every_gui_scale() {
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    // A 1920x1080 game at GUI scales 1 to 4, an 854x480 one at scale 2, and the smallest GUI screen.
    let screens = [[1920.0, 1080.0], [960.0, 540.0], [640.0, 360.0], [480.0, 270.0], [427.0, 240.0], [320.0, 240.0]];
    for lang in [include_str!("../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../assets/foundry_settlements/lang/de_de.json")] {
        let lang: HashMap<String, String> = serde_json::from_str(lang).unwrap();
        let tr = |key: &str| lang.get(key).cloned();
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        for (without, kinds) in [("", &ALL[..]), ("minecraft:gold_ingot", &ALL[..]), ("", &ALL[1..])] {
            let live = Live { make: Some(MakeLive { item: PROCESSOR.into(), amount: 1, rows: rows(without, kinds), offer: Offer::Order }), ..Default::default() };
            let (view, _) = build::view(&camp, Screen::Recipe(RecipeRef::Request(1)), camp.owner, &live, 0).expect("a window");
            for screen in screens {
                let max = compose::compose_at_sized(&view, 0, 0, screen, &env).list.map_or(0, |l| l.geom.max_scroll());
                for scroll in 0..=max {
                    let frame = compose::compose_at_sized(&view, scroll, 0, screen, &env);
                    assert!(frame.size[0] <= screen[0] && frame.size[1] <= screen[1], "{screen:?}: {:?}", frame.size);
                    assert!(frame.cuts.iter().all(|c| c.table_cell), "{screen:?} scroll {scroll}: {:?}", frame.cuts);
                    let shrunk = frame.cmds.iter().any(|c| matches!(c, compose::Cmd::Text { scale, .. } if *scale < 1.0));
                    assert!(!shrunk, "{screen:?} scroll {scroll}: text below true size");
                }
            }
        }
    }
}

#[test]
fn the_tree_offers_to_order_or_to_stop_a_players_order() {
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    let target = RecipeRef::Request(1);
    let clicks = |offer: Offer| {
        let live = Live { make: Some(MakeLive { item: PROCESSOR.into(), amount: 1, rows: rows("", &ALL), offer }), ..Default::default() };
        build::view(&camp, Screen::Recipe(target), camp.owner, &live, 0).expect("a window").1.clicks().cloned().collect::<Vec<_>>()
    };
    assert!(clicks(Offer::Order).contains(&Click::CraftOrder { target }));
    assert!(clicks(Offer::Making { cancel: Some(5) }).contains(&Click::CraftCancel { id: 5 }));
    for offer in [Offer::Nothing, Offer::Making { cancel: None }] {
        let rows = clicks(offer);
        assert!(!rows.iter().any(|c| matches!(c, Click::CraftOrder { .. } | Click::CraftCancel { .. })), "{offer:?}: {rows:?}");
    }
    assert_eq!(crate::core::screens::click_needs(&Click::CraftOrder { target }), Some(crate::core::permissions::Action::ManageBills));
    assert_eq!(crate::core::screens::click_needs(&Click::CraftCancel { id: 5 }), Some(crate::core::permissions::Action::ManageBills));
}

#[test]
fn the_list_shows_open_orders_and_only_a_players_can_be_stopped() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let job = |id: u32, requester: Requester| CraftJob { id, item: PROCESSOR.into(), count: 2, requester, steps: Vec::new(), held: Default::default(), wants: Default::default(), stuck: false, working: false };
    camp.craft_jobs = vec![job(1, Requester::Player(7)), job(2, Requester::Build)];
    let (_, list) = build::view(&camp, Screen::MakeList(None), camp.owner, &Live::default(), 0).unwrap();
    assert!(list.offers(&Click::CraftCancel { id: 1 }), "{:?}", list.rows);
    assert!(!list.offers(&Click::CraftCancel { id: 2 }));
    for id in [1, 2] {
        crate::core::screens::apply(&mut camp, Screen::MakeList(None), &Click::CraftCancel { id }, false);
    }
    assert_eq!(camp.craft_jobs.iter().map(|j| j.id).collect::<Vec<_>>(), [2]);
}

#[test]
fn a_silent_machine_shows_no_power_on_its_step() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let powerless = |camp: &Camp, without: &str| {
        let rows = tree_rows(camp, Some(&registry()), PROCESSOR, 1, &stock(without), &machines(&ALL)).0;
        count(&keys(&rows), "status.foundry_settlements.no_power")
    };
    assert_eq!(powerless(&camp, ""), 0);
    let run = camp.start_machine_run(MachineBatch {
        machine: "ae2:inscriber".into(),
        inputs: vec![("minecraft:gold_ingot".into(), 1)],
        outputs: vec![("ae2:printed_logic_processor".into(), 1)],
        ticks: 200,
        powered: true,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    camp.machine_runs.iter_mut().find(|r| r.id == run).unwrap().no_power = true;
    assert_eq!(powerless(&camp, ""), 2, "both inscriber steps");
    assert!(powerless(&camp, "minecraft:redstone") > 0, "a blocked tree says it too");
}

#[test]
fn three_steps_the_mold_swap_the_missing_input_and_the_silent_machine_are_painted_on_every_gui_scale() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let run = camp.start_machine_run(MachineBatch {
        machine: "ae2:inscriber".into(),
        inputs: vec![("minecraft:gold_ingot".into(), 1)],
        outputs: vec![("ae2:printed_logic_processor".into(), 1)],
        ticks: 200,
        powered: true,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    camp.machine_runs.iter_mut().find(|r| r.id == run).unwrap().no_power = true;
    let screens = [[1920.0, 1080.0], [960.0, 540.0], [640.0, 360.0], [480.0, 270.0], [427.0, 240.0], [320.0, 240.0]];
    for lang in [include_str!("../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../assets/foundry_settlements/lang/de_de.json")] {
        let lang: HashMap<String, String> = serde_json::from_str(lang).unwrap();
        let tr = |key: &str| lang.get(key).cloned();
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        let text = |key: &str| lang[&format!("ui.foundry_settlements.{key}")].clone();
        let step = text("make_step").split_whitespace().next().unwrap().to_owned();
        let silent = lang["status.foundry_settlements.no_power"].clone();
        let planned = vec![format!("{step} 1:"), format!("{step} 2:"), format!("{step} 3:"), text("make_mold_swap"), silent.clone()];
        let blocked = vec![text("make_blocked"), text("make_no_recipe"), silent.clone()];
        for (without, expected) in [("", planned), ("minecraft:gold_ingot", blocked)] {
            let rows = tree_rows(&camp, Some(&registry()), PROCESSOR, 1, &stock(without), &machines(&ALL)).0;
            let live = Live { make: Some(MakeLive { item: PROCESSOR.into(), amount: 1, rows, offer: Offer::Order }), ..Default::default() };
            let (view, _) = build::view(&camp, Screen::Recipe(RecipeRef::Request(1)), camp.owner, &live, 0).expect("a window");
            for screen in screens {
                let max = compose::compose_at_sized(&view, 0, 0, screen, &env).list.map_or(0, |l| l.geom.max_scroll());
                let mut seen = String::new();
                for scroll in 0..=max {
                    let frame = compose::compose_at_sized(&view, scroll, 0, screen, &env);
                    assert!(frame.cuts.iter().all(|c| c.table_cell), "{screen:?} scroll {scroll}: {:?}", frame.cuts);
                    for cmd in &frame.cmds {
                        if let compose::Cmd::Text { text, scale, .. } = cmd {
                            assert!(*scale >= 1.0, "{screen:?}: {text} is below true size");
                            seen.push_str(&text.to_lowercase());
                            seen.push(' ');
                        }
                    }
                    frame.cuts.iter().for_each(|c| seen.push_str(&c.full.to_lowercase()));
                }
                for phrase in &expected {
                    // Lines wrap, so each word is looked for on its own.
                    for word in phrase.to_lowercase().split_whitespace() {
                        assert!(seen.contains(word), "{screen:?}: {phrase:?} is not shown");
                    }
                }
            }
        }
    }
}
