//! #706: a player's craft order sends the colony for the raw materials it lacks.

use super::*;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const TABLE: Pos = [-5, 64, -5];
const COBBLE: &str = "minecraft:cobblestone";

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(id: &str, inputs: &[(&str, u64)], output: &str) -> GraphRecipe {
    GraphRecipe {
        id: id.into(),
        kind: "minecraft:crafting".into(),
        inputs: Some(
            inputs
                .iter()
                .map(|(i, n)| Input {
                    ingredient: exact(i),
                    amount: Some(*n),
                    consumption: Consumption::Consumed,
                })
                .collect(),
        ),
        outputs: Some(vec![Output {
            ingredient: exact(output),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId("minecraft:crafting_table".into())),
        time_ticks: Some(10),
        energy: None,
    }
}

fn setup(recipes: Vec<GraphRecipe>) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Craft, 1);
    camp.colonists[0].priorities.set(Work::Mine, 1);
    m.blocks.insert(
        TABLE,
        BlockView::Block {
            id: "minecraft:crafting_table".into(),
            mature: false,
        },
    );
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    camp.scan(&m);
    (m, camp)
}

fn slab() -> Vec<GraphRecipe> {
    vec![recipe("test:slab", &[(COBBLE, 3)], "test:slab")]
}

fn quarried(m: &mut Mock, camp: &mut Camp, blocks: i32, id: &str) {
    for x in 0..blocks {
        block(m, [2 + x, 63, 2], id);
    }
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [1 + blocks, 63, 2])
        .unwrap();
    stock(m, "minecraft:wooden_pickaxe", 1);
}

fn order(camp: &mut Camp, m: &Mock, item: &str, n: u32) -> Result<u32, CraftError> {
    camp.request_craft_job(m, item, n, Requester::Player(1))
}

fn wants(camp: &Camp) -> Vec<(&str, u32)> {
    camp.craft_jobs
        .iter()
        .flat_map(|j| j.wants.iter().map(|(i, n)| (i.as_str(), *n)))
        .collect()
}

#[test]
fn an_order_waits_for_the_miners_and_is_then_made() {
    let (mut m, mut camp) = setup(slab());
    quarried(&mut m, &mut camp, 6, "minecraft:stone");
    stock(&mut m, COBBLE, 1);
    order(&mut camp, &m, "test:slab", 1).unwrap();
    assert_eq!(wants(&camp), [(COBBLE, 2)]);
    assert!(camp.craft_jobs[0].steps.is_empty());
    assert_eq!(camp.stock(&m, COBBLE), 0, "what is there is held");
    assert!(run(&mut camp, &mut m, 8000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:slab") == 1));
}

#[test]
fn a_waiting_order_digs_past_the_stone_target_and_cancelling_stops_that() {
    let (mut m, mut camp) = setup(slab());
    quarried(&mut m, &mut camp, 6, "minecraft:stone");
    camp.mining.keep_cobblestone = 1;
    camp.mining.skip_ores = true;
    stock(&mut m, COBBLE, 1);
    assert!(dig_positions(&mut camp, &m).is_empty(), "the target is met");
    let id = order(&mut camp, &m, "test:slab", 1).unwrap();
    assert!(!dig_positions(&mut camp, &m).is_empty());
    assert!(camp.cancel_player_craft(id));
    assert!(dig_positions(&mut camp, &m).is_empty());
    assert_eq!(camp.stock(&m, COBBLE), 1);
}

#[test]
fn an_order_names_the_raw_material_nobody_can_get() {
    let (m, mut camp) = setup(slab());
    assert_eq!(
        order(&mut camp, &m, "test:slab", 2),
        Err(CraftError::Missing(vec![(COBBLE.into(), 6)]))
    );
    assert!(camp.craft_jobs.is_empty());
}

#[test]
fn only_what_is_truly_lacking_is_named() {
    let (mut m, mut camp) = setup(vec![
        recipe(
            "test:a_planks",
            &[("minecraft:acacia_log", 1)],
            "test:planks",
        ),
        recipe("test:b_planks", &[("minecraft:oak_log", 1)], "test:planks"),
        recipe("test:ingot", &[("minecraft:raw_iron", 1)], "test:ingot"),
        recipe("test:ingot_back", &[("test:block", 1)], "test:ingot"),
        recipe(
            "test:pick",
            &[("test:ingot", 3), ("test:planks", 2)],
            "test:pick",
        ),
    ]);
    camp.colonists[0].priorities.set(Work::Lumber, 1);
    for y in 64..67 {
        block(&mut m, [2, y, 6], "minecraft:oak_log");
    }
    camp.add_zone(ZoneKind::Forest, [2, 64, 6], [3, 64, 7])
        .unwrap();
    assert_eq!(
        order(&mut camp, &m, "test:pick", 1),
        Err(CraftError::Missing(vec![("minecraft:raw_iron".into(), 3)]))
    );
}

#[test]
fn an_ore_counts_only_while_the_miners_take_ores() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:ingot",
        &[("minecraft:raw_iron", 1)],
        "test:ingot",
    )]);
    quarried(&mut m, &mut camp, 2, "minecraft:iron_ore");
    stock(&mut m, "minecraft:stone_pickaxe", 1);
    camp.mining.skip_ores = true;
    assert_eq!(
        order(&mut camp, &m, "test:ingot", 1),
        Err(CraftError::Missing(vec![("minecraft:raw_iron".into(), 1)]))
    );
    camp.mining.skip_ores = false;
    order(&mut camp, &m, "test:ingot", 1).unwrap();
    assert_eq!(wants(&camp), [("minecraft:raw_iron", 1)]);
}

#[test]
fn a_pickaxe_a_miner_is_walking_to_fetch_still_counts() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:gem",
        &[("minecraft:diamond", 1)],
        "test:gem",
    )]);
    quarried(&mut m, &mut camp, 2, "minecraft:diamond_ore");
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    assert!(run(&mut camp, &mut m, 200, |c, m| in_stock(m, "minecraft:iron_pickaxe") == 1
        && c.available(m, STOCK, "minecraft:iron_pickaxe") == 0));
    order(&mut camp, &m, "test:gem", 1).unwrap();
    assert_eq!(wants(&camp), [("minecraft:diamond", 1)]);
}

#[test]
fn the_colonys_own_requests_never_send_anyone_gathering() {
    let (mut m, mut camp) = setup(slab());
    quarried(&mut m, &mut camp, 6, "minecraft:stone");
    camp.answer_craft(
        "test:slab",
        Some(crate::core::craft_permission::Answer::Allowed),
    );
    assert_eq!(
        camp.request_craft_job(&m, "test:slab", 1, Requester::Build),
        Err(CraftError::NoPlan)
    );
}

#[test]
fn the_kept_amount_stays_and_the_miners_bring_the_rest() {
    let (mut m, mut camp) = setup(slab());
    quarried(&mut m, &mut camp, 6, "minecraft:stone");
    camp.crafting.set_keep(COBBLE, 2);
    stock(&mut m, COBBLE, 2);
    order(&mut camp, &m, "test:slab", 1).unwrap();
    assert_eq!(wants(&camp), [(COBBLE, 3)]);
    assert!(run(&mut camp, &mut m, 8000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:slab") == 1));
    assert!(total(&m, COBBLE) >= 2);
}

#[test]
fn a_waiting_order_is_saved_and_says_when_its_source_is_gone() {
    let (mut m, mut camp) = setup(slab());
    quarried(&mut m, &mut camp, 6, "minecraft:stone");
    order(&mut camp, &m, "test:slab", 1).unwrap();
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert_eq!(wants(&loaded), [(COBBLE, 3)]);
    loaded.scan(&m);
    let zone = loaded
        .zones
        .iter()
        .find(|z| z.kind == ZoneKind::Mine)
        .unwrap()
        .id;
    loaded.remove_zone(zone);
    loaded.step_craft_planning(&m);
    assert!(loaded.craft_jobs[0].stuck);
    assert_eq!(wants(&loaded), [(COBBLE, 3)]);
}

#[test]
fn a_crop_in_a_farm_is_something_an_order_can_wait_for() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:bun",
        &[("minecraft:wheat", 2)],
        "test:bun",
    )]);
    camp.colonists[0].priorities.set(Work::Farm, 1);
    for x in 2..4 {
        block(&mut m, [x, 63, 8], "minecraft:farmland");
        block(&mut m, [x, 64, 8], "minecraft:wheat");
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, 8], [3, 63, 8])
        .unwrap();
    order(&mut camp, &m, "test:bun", 1).unwrap();
    assert_eq!(wants(&camp), [("minecraft:wheat", 2)]);
}

#[test]
fn an_order_waiting_for_logs_asks_to_cut_wild_trees() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:planks",
        &[("minecraft:oak_log", 1)],
        "test:planks",
    )]);
    camp.colonists[0].priorities.set(Work::Lumber, 1);
    for y in 64..67 {
        block(&mut m, [6, y, 6], "minecraft:oak_log");
    }
    block(&mut m, [6, 67, 6], "minecraft:oak_leaves");
    camp.rt.wood_found.push([6, 64, 6]);
    let asked = |camp: &mut Camp, m: &Mock| {
        camp.plan_professions(m, &mut Vec::new());
        camp.rt
            .asks
            .signals
            .iter()
            .any(|s| s.name.starts_with("wood_"))
    };
    assert!(!asked(&mut camp, &m), "nothing needs logs yet");
    order(&mut camp, &m, "test:planks", 1).unwrap();
    assert!(asked(&mut camp, &m));
}

#[test]
fn what_the_furnaces_hold_is_waited_for_unless_a_craft_batch_owns_it() {
    let ingot = "minecraft:iron_ingot";
    let (mut m, mut camp) = setup(vec![recipe("test:plate", &[(ingot, 3)], "test:plate")]);
    let furnace = [-3, 64, -5];
    m.blocks.insert(
        furnace,
        BlockView::Block {
            id: "minecraft:furnace".into(),
            mature: false,
        },
    );
    let held = [
        ("minecraft:raw_iron".to_owned(), 2),
        (ingot.to_owned(), 1),
        ("minecraft:coal".to_owned(), 5),
    ];
    m.containers.insert(furnace, held.into_iter().collect());
    camp.scan(&m);
    camp.colonists[0].priorities.set(Work::Smith, 1);
    camp.start_machine_run(MachineBatch {
        machine: "minecraft:furnace".into(),
        inputs: vec![("minecraft:raw_iron".into(), 2)],
        outputs: vec![(ingot.into(), 2)],
        ticks: 400,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    camp.machine_runs[0].at = Some(furnace);
    camp.machine_runs[0].loaded = true;
    assert_eq!(
        order(&mut camp, &m, "test:plate", 1),
        Err(CraftError::Missing(vec![(ingot.into(), 3)]))
    );
    camp.machine_runs.clear();
    order(&mut camp, &m, "test:plate", 1).unwrap();
    assert_eq!(wants(&camp), [(ingot, 3)]);
}

#[test]
fn a_pickaxe_another_order_holds_is_not_counted() {
    let (mut m, mut camp) = setup(vec![
        recipe("test:gem", &[("minecraft:diamond", 1)], "test:gem"),
        recipe("test:scrap", &[("minecraft:iron_pickaxe", 1)], "test:scrap"),
    ]);
    quarried(&mut m, &mut camp, 2, "minecraft:diamond_ore");
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    order(&mut camp, &m, "test:scrap", 1).unwrap();
    assert_eq!(
        order(&mut camp, &m, "test:gem", 1),
        Err(CraftError::Missing(vec![("minecraft:diamond".into(), 1)]))
    );
}
