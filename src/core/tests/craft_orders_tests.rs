use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::colonist_requests::{
    def::{Registry, craft_kind},
    run::{self, RequestError},
};
use crate::core::craft_permission::{Answer, Candidate, Station};
use crate::core::jobs::{Detail, Job};
use crate::core::screens::{self, Click, Live, Screen};

fn flat_floor(m: &mut Mock, min: Pos, max: Pos) {
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            m.blocks.insert(
                [x, min[1] - 1, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
}

const STAIRS: &str = "minecraft:oak_stairs";
const LOG: &str = "minecraft:oak_log";
const PLANKS: &str = "minecraft:oak_planks";

fn cand(inputs: &[(&str, u32)], output: &str, count: u32, station: Station) -> Candidate {
    Candidate {
        recipe: Recipe {
            inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(),
            output: output.to_owned(),
            count,
            execution: None,
        },
        station,
    }
}

#[test]
fn saved_craft_recipe_without_execution_metadata_still_loads() {
    let recipe: Recipe = serde_json::from_str(
        r#"{"inputs":[["minecraft:oak_planks",2]],"output":"minecraft:stick","count":4}"#,
    )
    .unwrap();
    assert_eq!(recipe.inputs, vec![("minecraft:oak_planks".into(), 2)]);
    assert!(recipe.execution.is_none());
    let table: Recipe = serde_json::from_str(
        r#"{"inputs":[["minecraft:oak_planks",6]],"output":"minecraft:oak_stairs","count":4,"execution":{"id":"minecraft:oak_stairs","width":3,"height":3,"slots":["minecraft:oak_planks",null,null,"minecraft:oak_planks","minecraft:oak_planks",null,"minecraft:oak_planks","minecraft:oak_planks","minecraft:oak_planks"]}}"#,
    )
    .unwrap();
    assert!(matches!(
        table.execution,
        Some(RecipeExecution::Crafting(_))
    ));
    let cut: Recipe = serde_json::from_str(
        r#"{"inputs":[["minecraft:stone",1]],"output":"minecraft:stone_bricks","count":1,"execution":{"id":"minecraft:stone_bricks_from_stone_stonecutting","input":"minecraft:stone"}}"#,
    )
    .unwrap();
    assert!(matches!(
        cut.execution,
        Some(RecipeExecution::Stonecutting(StonecutterRecipe {
            station: None,
            ..
        }))
    ));
}

fn bp(item: &str, n: usize) -> Blueprint {
    let parts = (0..n as i32)
        .map(|x| Part {
            at: [x, 0, 0],
            block: item.into(),
            item: item.into(),
            facing: None,
            props: Vec::new(),
        })
        .collect();
    Blueprint {
        name: "wall".into(),
        parts,
        style: None,
        graves: Vec::new(),
        volume: None,
    }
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
    m.making = vec![
        cand(&[(LOG, 1)], PLANKS, 4, Station::Hand),
        cand(&[(PLANKS, 6)], STAIRS, 4, Station::Table),
    ];
    let id = camp
        .place_order(bp(STAIRS, 12), [4, 64, 4], 0, None, &[], None)
        .unwrap();
    camp.tick(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.asks.signals.clear();
    camp.rt.tables = if table { vec![[8, 64, 8]] } else { Vec::new() };
    (m, camp, id)
}

fn plan(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    let mut board = Vec::new();
    camp.plan_permitted_crafts(m, &mut board);
    board
}

fn crafts(board: &[Job]) -> Vec<(String, u32)> {
    board
        .iter()
        .filter_map(|j| match &j.detail {
            Detail::Prepare { recipe, times } => Some((recipe.output.clone(), *times)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_unasked_item_asks_once_and_crafts_nothing() {
    let (m, mut camp, id) = setup(&[(LOG, 5)], true);
    assert_eq!(camp.order_missing(id), &[(STAIRS.to_owned(), 12)]);
    assert!(plan(&mut camp, &m).is_empty());
    let kind = craft_kind(STAIRS);
    let signal = camp
        .rt
        .asks
        .signals
        .iter()
        .find(|s| s.name == kind)
        .unwrap();
    let ask = signal.craft.clone().unwrap();
    assert_eq!(
        (ask.item.as_str(), ask.count, ask.lacks),
        (STAIRS, 12, None)
    );
    assert_eq!(ask.from, vec![(LOG.to_owned(), 5)]);
    let mut reg = Registry::shipped();
    reg.add_craft_item(STAIRS).unwrap();
    let request = run::fire(&mut camp, &reg, &kind, 10).unwrap();
    let open = camp.asks.open.iter().find(|r| r.id == request).unwrap();
    assert_eq!(open.kind, kind);
    assert_eq!(open.craft.as_ref(), Some(&ask));
    assert_eq!(
        run::fire(&mut camp, &reg, &kind, 11),
        Err(RequestError::AlreadyOpen)
    );
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.asks.open.len(), 1, "one request per item type");
}

#[test]
fn an_allowed_item_is_crafted_step_by_step_from_stock() {
    let (mut m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&board), vec![(PLANKS.to_owned(), 5)]);
    assert!(matches!(board[0].key, JobKey::Prepare { .. }));
    assert!(camp.rt.asks.signals.is_empty());
    m.containers.get_mut(&STOCK).unwrap().clear();
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 18);
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&board), vec![(STAIRS.to_owned(), 3)]);
    assert!(matches!(board[0].key, JobKey::Make { .. }));
    assert_eq!(board[0].at, [8, 64, 8]);
}

#[test]
fn permitted_craft_candidates_refresh_between_planning_passes() {
    let (mut m, mut camp, _) = setup(&[(PLANKS, 18)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let first = plan(&mut camp, &m);
    let Detail::Prepare { recipe, .. } = &first[0].detail else {
        panic!("expected a craft order")
    };
    assert_eq!(recipe.inputs, vec![(PLANKS.to_owned(), 6)]);

    m.making = vec![cand(&[("minecraft:stone", 1)], STAIRS, 4, Station::Table)];
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:stone", 3);
    let refreshed = plan(&mut camp, &m);
    let Detail::Prepare { recipe, .. } = &refreshed[0].detail else {
        panic!("expected a refreshed craft order")
    };
    assert_eq!(recipe.inputs, vec![("minecraft:stone".to_owned(), 1)]);
}

#[test]
fn answering_a_craft_request_records_the_permission() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], true);
    plan(&mut camp, &m);
    let kind = craft_kind(STAIRS);
    let mut reg = Registry::shipped();
    reg.add_craft_item(STAIRS).unwrap();
    let request = run::fire(&mut camp, &reg, &kind, 10).unwrap();
    let owner = camp.owner;
    run::answer(&mut camp, &reg, owner, request, "deny", 11).unwrap();
    assert_eq!(camp.crafting.answer(STAIRS), Some(Answer::Refused));
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.asks.signals.is_empty());
    assert!(
        !run::eligible(&camp, &reg, 12)
            .iter()
            .any(|def| def.id == kind),
        "a refusal prevents a second ask"
    );
}

#[test]
fn changing_a_craft_answer_to_revoke_removes_it() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], true);
    plan(&mut camp, &m);
    let kind = craft_kind(STAIRS);
    let mut reg = Registry::shipped();
    reg.add_craft_item(STAIRS).unwrap();
    let request = run::fire(&mut camp, &reg, &kind, 10).unwrap();
    let owner = camp.owner;
    run::answer(&mut camp, &reg, owner, request, "allow", 11).unwrap();
    assert_eq!(camp.crafting.answer(STAIRS), Some(Answer::Allowed));
    run::change(&mut camp, &reg, owner, &kind, "revoke", 12).unwrap();
    assert_eq!(camp.crafting.answer(STAIRS), None);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(
        camp.rt.asks.signals.iter().any(|s| s.name == kind),
        "the planner can ask again after revocation"
    );
}

#[test]
fn a_missing_station_is_named_in_the_ask_and_nothing_is_crafted() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], false);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(
        camp.rt
            .asks
            .signals
            .iter()
            .find(|s| s.name == craft_kind(STAIRS))
            .unwrap()
            .craft
            .as_ref()
            .unwrap()
            .lacks,
        Some(Station::Table)
    );
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    assert!(plan(&mut camp, &m).is_empty(), "waits for the table");
}

#[test]
fn not_enough_stock_neither_asks_nor_crafts() {
    let (m, mut camp, _) = setup(&[(LOG, 1)], true);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.asks.signals.is_empty());
}

#[test]
fn stock_reserved_for_another_order_is_not_used() {
    let (mut m, mut camp, _) = setup(&[(PLANKS, 20)], true);
    let first = camp
        .place_order(bp(PLANKS, 20), [10, 64, 12], 0, None, &[], None)
        .unwrap();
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
    assert!(
        !camp
            .rt
            .asks
            .signals
            .iter()
            .any(|s| s.name == craft_kind(STAIRS)),
        "no craft ask while the logs are kept"
    );
    camp.crafting.set_keep(LOG, 0);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(
        camp.rt
            .asks
            .signals
            .iter()
            .any(|s| s.name == craft_kind(STAIRS))
    );
}

#[test]
fn the_window_click_changes_only_listed_items_and_needs_manage_huts() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let flip = Click::CraftAnswer {
        item: STAIRS.into(),
        answer: Some(Answer::Refused),
    };
    assert_eq!(
        screens::click_needs(&flip),
        Some(crate::core::permissions::Action::ManageHuts)
    );
    screens::apply(&mut camp, Screen::CraftPermissions, &flip, false);
    assert_eq!(camp.crafting.answer(STAIRS), Some(Answer::Refused));
    screens::apply(
        &mut camp,
        Screen::CraftPermissions,
        &Click::CraftAnswer {
            item: "minecraft:tnt".into(),
            answer: Some(Answer::Allowed),
        },
        false,
    );
    assert_eq!(
        camp.crafting.answer("minecraft:tnt"),
        None,
        "a forged item is ignored"
    );
    screens::apply(
        &mut camp,
        Screen::CraftPermissions,
        &Click::CraftAnswer {
            item: STAIRS.into(),
            answer: None,
        },
        false,
    );
    assert_eq!(camp.crafting.answer(STAIRS), None);
}

#[test]
fn the_list_shows_each_answer_with_a_switch_and_a_revoke() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let (_, t) = crate::core::ui::build::view(
        &camp,
        Screen::CraftPermissions,
        camp.owner,
        &Live::default(),
        0,
    )
    .unwrap();
    assert!(t.rows.contains(&Click::CraftAnswer {
        item: STAIRS.into(),
        answer: Some(Answer::Refused)
    }));
    assert!(t.rows.contains(&Click::CraftAnswer {
        item: STAIRS.into(),
        answer: None
    }));
}

#[test]
fn stonecutter_orders_require_real_colony_stonecutter_and_bind_station() {
    const STONE: &str = "minecraft:stone";
    const BRICKS: &str = "minecraft:stone_bricks";
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), STONE, 6);
    m.making = vec![Candidate {
        recipe: Recipe {
            inputs: vec![(STONE.into(), 1)],
            output: BRICKS.into(),
            count: 1,
            execution: Some(RecipeExecution::Stonecutting(StonecutterRecipe {
                id: "minecraft:stone_bricks_from_stone_stonecutting".into(),
                input: STONE.into(),
                station: None,
            })),
        },
        station: Station::Stonecutter,
    }];
    let _id = camp
        .place_order(bp(BRICKS, 4), [4, 64, 4], 0, None, &[], None)
        .unwrap();
    camp.tick(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.asks.signals.clear();

    assert!(plan(&mut camp, &m).is_empty());
    let kind = craft_kind(BRICKS);
    assert_eq!(
        camp.rt
            .asks
            .signals
            .iter()
            .find(|s| s.name == kind)
            .unwrap()
            .craft
            .as_ref()
            .unwrap()
            .lacks,
        Some(Station::Stonecutter)
    );

    camp.answer_craft(BRICKS, Some(Answer::Allowed));
    assert!(
        plan(&mut camp, &m).is_empty(),
        "waits until a real stonecutter exists"
    );

    let cutter = [7, 64, 9];
    m.blocks.insert(
        cutter,
        BlockView::Block {
            id: "minecraft:stonecutter".into(),
            mature: false,
        },
    );
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&board), vec![(BRICKS.to_owned(), 4)]);
    assert!(matches!(board[0].key, JobKey::Make { .. }));
    assert_eq!(board[0].at, cutter);
    let Detail::Prepare { recipe, .. } = &board[0].detail else {
        panic!("expected stonecutter craft job")
    };
    assert!(matches!(
        &recipe.execution,
        Some(RecipeExecution::Stonecutting(StonecutterRecipe { station: Some(pos), .. })) if *pos == cutter
    ));

    camp.crafting.set_keep(STONE, 4);
    assert!(
        plan(&mut camp, &m).is_empty(),
        "kept stock is never used for stonecutting"
    );
    camp.crafting.set_keep(STONE, 0);

    m.blocks.remove(&cutter);
    assert!(
        plan(&mut camp, &m).is_empty(),
        "stops planning once stonecutter is removed"
    );
}
