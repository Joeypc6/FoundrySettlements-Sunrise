//! #706: a craft order plans and holds the fuel of its furnace steps.

use super::*;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const COAL: &str = "minecraft:coal";
const PLANKS: &str = "minecraft:oak_planks";
const SAND: &str = "minecraft:sand";
const GLASS: &str = "minecraft:glass";

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn setup(stocked: &[(&str, u32)]) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: "minecraft:furnace".into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    for (item, n) in stocked {
        stock(&mut m, item, *n);
    }
    let smelt = GraphRecipe {
        id: "test:glass".into(),
        kind: "minecraft:smelting".into(),
        inputs: Some(vec![Input {
            ingredient: exact(SAND),
            amount: Some(1),
            consumption: Consumption::Consumed,
        }]),
        outputs: Some(vec![Output {
            ingredient: exact(GLASS),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId("minecraft:furnace".into())),
        time_ticks: Some(200),
        energy: None,
    };
    let graph = RecipeGraph {
        generation: 1,
        recipes: vec![smelt],
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    camp.scan(&m);
    (m, camp)
}

fn order(camp: &mut Camp, m: &Mock, n: u32) -> Result<u32, CraftError> {
    camp.request_craft_job(m, GLASS, n, Requester::Player(1))
}

fn inside(m: &Mock, item: &str) -> u32 {
    m.containers[&AT].get(item).copied().unwrap_or(0)
}

/// The furnace burns its load: `left` is what lies in it afterwards.
fn burnt(m: &mut Mock, left: &[(&str, u32)]) {
    let furnace = m.containers.get_mut(&AT).unwrap();
    furnace.clear();
    for (item, n) in left {
        add(furnace, item, *n);
    }
}

fn loaded(camp: &mut Camp, m: &mut Mock, sand: u32) -> bool {
    run(camp, m, 6000, |_, m| inside(m, SAND) == sand)
}

#[test]
fn an_order_holds_the_fuel_for_its_furnace_step() {
    let (mut m, mut camp) = setup(&[(SAND, 1), (COAL, 1)]);
    order(&mut camp, &m, 1).unwrap();
    assert_eq!(camp.stock(&m, COAL), 0, "nobody else gets the coal");
    assert!(loaded(&mut camp, &mut m, 1));
    assert_eq!(inside(&m, COAL), 1);
    burnt(&mut m, &[(GLASS, 1)]);
    assert!(run(&mut camp, &mut m, 6000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, GLASS) == 1));
}

#[test]
fn an_order_with_no_fuel_to_be_had_says_it_lacks_coal() {
    let (m, mut camp) = setup(&[(SAND, 16)]);
    assert_eq!(
        order(&mut camp, &m, 16),
        Err(CraftError::Missing(vec![(COAL.into(), 2)]))
    );
    assert!(camp.craft_jobs.is_empty());
}

#[test]
fn an_order_cuts_logs_to_burn_when_no_fuel_is_stored() {
    let (mut m, mut camp) = setup(&[(SAND, 1), ("minecraft:wooden_axe", 1)]);
    camp.colonists[0].priorities.set(Work::Lumber, 1);
    for y in 64..67 {
        block(&mut m, [2, y, 6], "minecraft:oak_log");
    }
    camp.add_zone(ZoneKind::Forest, [2, 64, 6], [3, 64, 7])
        .unwrap();
    order(&mut camp, &m, 1).unwrap();
    let wants: Vec<_> = camp.craft_jobs[0].wants.iter().collect();
    assert_eq!(wants, [(&"minecraft:oak_log".to_owned(), &1)]);
    assert!(loaded(&mut camp, &mut m, 1));
    assert_eq!(inside(&m, "minecraft:oak_log"), 1);
}

#[test]
fn a_lava_bucket_fires_the_furnace_and_the_bucket_comes_back() {
    let (mut m, mut camp) = setup(&[(SAND, 1), ("minecraft:lava_bucket", 1)]);
    order(&mut camp, &m, 1).unwrap();
    assert!(loaded(&mut camp, &mut m, 1));
    assert_eq!(inside(&m, "minecraft:lava_bucket"), 1);
    burnt(&mut m, &[(GLASS, 1), ("minecraft:bucket", 1)]);
    assert!(run(&mut camp, &mut m, 6000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, "minecraft:bucket") == 1
        && inside(m, "minecraft:bucket") == 0));
}

#[test]
fn a_mod_fuel_is_counted_by_its_own_burn_time() {
    let (mut m, mut camp) = setup(&[(SAND, 16), ("test:coke", 3)]);
    m.burns.insert("test:coke".into(), 3200);
    order(&mut camp, &m, 16).unwrap();
    assert_eq!(camp.stock(&m, "test:coke"), 2, "one burns long enough");
    assert!(loaded(&mut camp, &mut m, 16));
    assert_eq!(inside(&m, "test:coke"), 1);
}

#[test]
fn a_fuel_too_weak_for_the_batch_is_taken_out_for_one_that_lasts() {
    let (mut m, mut camp) = setup(&[(SAND, 8), (COAL, 1)]);
    add(m.containers.get_mut(&AT).unwrap(), PLANKS, 1);
    camp.start_machine_run(MachineBatch {
        machine: "minecraft:furnace".into(),
        inputs: vec![(SAND.into(), 8)],
        outputs: vec![(GLASS.into(), 8)],
        ticks: 1600,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    assert!(loaded(&mut camp, &mut m, 8));
    assert_eq!((inside(&m, COAL), inside(&m, PLANKS)), (1, 0));
    burnt(&mut m, &[(GLASS, 8)]);
    assert!(run(&mut camp, &mut m, 2000, |_, m| in_stock(m, PLANKS)
        == 1
        && in_stock(m, GLASS) == 8));
}

#[test]
fn a_fuel_is_never_the_thing_the_batch_makes() {
    let (mut m, mut camp) = setup(&[(SAND, 1), ("minecraft:charcoal", 1), (PLANKS, 1)]);
    camp.start_machine_run(MachineBatch {
        machine: "minecraft:furnace".into(),
        inputs: vec![(SAND.into(), 1)],
        outputs: vec![("minecraft:charcoal".into(), 1)],
        ticks: 200,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    assert!(loaded(&mut camp, &mut m, 1));
    assert_eq!(
        (inside(&m, PLANKS), inside(&m, "minecraft:charcoal")),
        (1, 0)
    );
}

#[test]
fn a_furnace_step_saved_before_fuel_was_planned_still_loads() {
    let batch: MachineBatch = serde_json::from_str(
        r#"{"machine":"minecraft:furnace","inputs":[],"outputs":[],"ticks":200,"powered":false}"#,
    )
    .unwrap();
    assert_eq!(batch.fuel, None);
}

#[test]
fn a_players_own_fuel_in_a_furnace_keeps_it_taken() {
    let (mut m, mut camp) = setup(&[(SAND, 1), (COAL, 1)]);
    m.burns.insert("test:coke".into(), 3200);
    add(m.containers.get_mut(&AT).unwrap(), "test:coke", 1);
    // It lies in the fuel slot, so the colony's own furnace tending does not take it out as an output.
    let fuel = Some(("test:coke".to_owned(), 1));
    m.furnace_slots.insert(
        AT,
        furnace_orders::FurnaceSlots {
            input: None,
            fuel,
            output: None,
        },
    );
    order(&mut camp, &m, 1).unwrap();
    assert!(!loaded(&mut camp, &mut m, 1));
    assert_eq!(inside(&m, "test:coke"), 1);
}
