use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::craft_permission::{Answer, Candidate, Station};
use crate::core::jobs::{Detail, Job};
use crate::core::screens::{self, Click, Live, Screen};

fn flat_floor(m: &mut Mock, min: Pos, max: Pos) {
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            m.blocks.insert([x, min[1] - 1, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

const STAIRS: &str = "minecraft:oak_stairs";
const LOG: &str = "minecraft:oak_log";
const PLANKS: &str = "minecraft:oak_planks";

fn cand(inputs: &[(&str, u32)], output: &str, count: u32, station: Station) -> Candidate {
    Candidate { recipe: Recipe { inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(), output: output.to_owned(), count, execution: None }, station }
}

#[test]
fn saved_craft_recipe_without_execution_metadata_still_loads() {
    let recipe: Recipe = serde_json::from_str(r#"{"inputs":[["minecraft:oak_planks",2]],"output":"minecraft:stick","count":4}"#).unwrap();
    assert_eq!(recipe.inputs, vec![("minecraft:oak_planks".into(), 2)]);
    assert!(recipe.execution.is_none());
}

fn bp(item: &str, n: usize) -> Blueprint {
    let parts = (0..n as i32).map(|x| Part { at: [x, 0, 0], block: item.into(), item: item.into(), facing: None, props: Vec::new() }).collect();
    Blueprint { name: "wall".into(), parts, style: None, graves: Vec::new(), volume: None }
}

/// A camp with an order for twelve stairs, a stockpile, and the recipes log to planks to stairs.
fn setup(stock: &[(&str, u32)], table: bool) -> (Mock, Camp, u32) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    for (i, n) in stock {
        add(m.containers.get_mut(&STOCK).unwrap(), i, *n);
    }
    m.making = vec![cand(&[(LOG, 1)], PLANKS, 4, Station::Hand), cand(&[(PLANKS, 6)], STAIRS, 4, Station::Table)];
    let id = camp.place_order(bp(STAIRS, 12), [4, 64, 4], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.craft_asks.clear();
    camp.rt.craft_asked.clear();
    camp.rt.tables = if table { vec![[8, 64, 8]] } else { Vec::new() };
    (m, camp, id)
}

fn plan(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    let mut board = Vec::new();
    camp.plan_permitted_crafts(m, &mut board);
    board
}

fn crafts(board: &[Job]) -> Vec<(String, u32)> {
    board.iter().filter_map(|j| match &j.detail { Detail::Prepare { recipe, times } => Some((recipe.output.clone(), *times)), _ => None }).collect()
}

#[test]
fn an_unasked_item_asks_once_and_crafts_nothing() {
    let (m, mut camp, id) = setup(&[(LOG, 5)], true);
    assert_eq!(camp.order_missing(id), &[(STAIRS.to_owned(), 12)]);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.craft_asks.len(), 1);
    let ask = &camp.rt.craft_asks[0];
    assert_eq!((ask.item.as_str(), ask.count, ask.lacks), (STAIRS, 12, None));
    assert_eq!(ask.from, vec![(LOG.to_owned(), 5)]);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.craft_asks.len(), 1, "asked once");
}

#[test]
fn an_allowed_item_is_crafted_step_by_step_from_stock() {
    let (mut m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&board), vec![(PLANKS.to_owned(), 5)]);
    assert!(matches!(board[0].key, JobKey::Prepare { .. }));
    assert!(camp.rt.craft_asks.is_empty());
    m.containers.get_mut(&STOCK).unwrap().clear();
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 18);
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&board), vec![(STAIRS.to_owned(), 3)]);
    assert!(matches!(board[0].key, JobKey::Make { .. }));
    assert_eq!(board[0].at, [8, 64, 8]);
}

#[test]
fn permitted_craft_candidates_refresh_between_planning_passes() {
    let (mut m, mut camp, _) = setup(&[(PLANKS, 12)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let first = plan(&mut camp, &m);
    let Detail::Prepare { recipe, .. } = &first[0].detail else { panic!("expected a craft order") };
    assert_eq!(recipe.inputs, vec![(PLANKS.to_owned(), 6)]);

    m.making = vec![cand(&[("minecraft:stone", 1)], STAIRS, 4, Station::Table)];
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:stone", 2);
    let refreshed = plan(&mut camp, &m);
    let Detail::Prepare { recipe, .. } = &refreshed[0].detail else { panic!("expected a refreshed craft order") };
    assert_eq!(recipe.inputs, vec![("minecraft:stone".to_owned(), 1)]);
}

#[test]
fn a_refusal_is_remembered_and_never_asks_again() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.answer_craft(STAIRS, Some(Answer::Refused));
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.craft_asks.is_empty());
}

#[test]
fn a_revoke_makes_the_colony_ask_again() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    assert!(!plan(&mut camp, &m).is_empty());
    camp.answer_craft(STAIRS, None);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.craft_asks.len(), 1);
}

#[test]
fn a_missing_station_is_named_in_the_ask_and_nothing_is_crafted() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], false);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.craft_asks[0].lacks, Some(Station::Table));
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    assert!(plan(&mut camp, &m).is_empty(), "waits for the table");
}

#[test]
fn not_enough_stock_neither_asks_nor_crafts() {
    let (m, mut camp, _) = setup(&[(LOG, 1)], true);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.craft_asks.is_empty());
}

#[test]
fn stock_reserved_for_another_order_is_not_used() {
    let (mut m, mut camp, _) = setup(&[(PLANKS, 20)], true);
    let first = camp.place_order(bp(PLANKS, 20), [10, 64, 12], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    assert_eq!(camp.order_reserved(first, PLANKS), 20);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    assert!(plan(&mut camp, &m).is_empty());
}

#[test]
fn kept_stock_is_never_used_up() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.crafting.set_keep(LOG, 5);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.craft_asks.is_empty());
    camp.crafting.set_keep(LOG, 0);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.craft_asks.len(), 1);
}

#[test]
fn the_window_click_changes_only_listed_items_and_needs_manage_huts() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let flip = Click::CraftAnswer { item: STAIRS.into(), answer: Some(Answer::Refused) };
    assert_eq!(screens::click_needs(&flip), Some(crate::core::permissions::Action::ManageHuts));
    screens::apply(&mut camp, Screen::CraftPermissions, &flip, false);
    assert_eq!(camp.crafting.answer(STAIRS), Some(Answer::Refused));
    screens::apply(&mut camp, Screen::CraftPermissions, &Click::CraftAnswer { item: "minecraft:tnt".into(), answer: Some(Answer::Allowed) }, false);
    assert_eq!(camp.crafting.answer("minecraft:tnt"), None, "a forged item is ignored");
    screens::apply(&mut camp, Screen::CraftPermissions, &Click::CraftAnswer { item: STAIRS.into(), answer: None }, false);
    assert_eq!(camp.crafting.answer(STAIRS), None);
}

#[test]
fn the_list_shows_each_answer_with_a_switch_and_a_revoke() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let (_, t) = crate::core::ui::build::view(&camp, Screen::CraftPermissions, camp.owner, &Live::default(), 0).unwrap();
    assert!(t.rows.contains(&Click::CraftAnswer { item: STAIRS.into(), answer: Some(Answer::Refused) }));
    assert!(t.rows.contains(&Click::CraftAnswer { item: STAIRS.into(), answer: None }));
}
