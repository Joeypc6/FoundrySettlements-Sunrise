use super::*;
use crate::core::recipes::run::{BatchError, MachineBatch};
use crate::core::recipes::plan::{Allocation, Machine, Source, Stack, Step};
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagMembership, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];

fn batch(machine: &str, inputs: &[(&str, u32)], output: &str, powered: bool) -> MachineBatch {
    MachineBatch {
        machine: machine.into(),
        inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(),
        outputs: vec![(output.into(), 1)],
        ticks: 200,
        powered,
        reusable: Vec::new(),
        fuel: None,
    }
}

fn setup(machine: &str, stocked: &[(&str, u32)]) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: machine.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    for (item, n) in stocked {
        stock(&mut m, item, *n);
    }
    (m, camp)
}

fn inside(m: &Mock, item: &str) -> u32 {
    m.containers[&AT].get(item).copied().unwrap_or(0)
}

fn finish(m: &mut Mock, output: &str) {
    let c = m.containers.get_mut(&AT).unwrap();
    c.clear();
    add(c, output, 1);
}

#[test]
fn a_colonist_smelts_with_fuel_and_stores_the_result() {
    let (mut m, mut camp) = setup(
        "minecraft:furnace",
        &[("minecraft:sand", 1), ("minecraft:coal", 2)],
    );
    camp.start_machine_run(batch(
        "minecraft:furnace",
        &[("minecraft:sand", 1)],
        "minecraft:glass",
        false,
    ));
    assert!(run(&mut camp, &mut m, 2000, |_, m| inside(
        m,
        "minecraft:sand"
    ) == 1
        && inside(m, "minecraft:coal") == 1));
    finish(&mut m, "minecraft:glass");
    assert!(run(&mut camp, &mut m, 2000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, "minecraft:glass") == 1));
}

#[test]
fn a_two_input_machine_is_loaded_waited_on_and_emptied() {
    let (mut m, mut camp) = setup(
        "ae2:inscriber",
        &[("minecraft:redstone", 1), ("minecraft:iron_ingot", 1)],
    );
    camp.start_machine_run(batch(
        "ae2:inscriber",
        &[("minecraft:redstone", 1), ("minecraft:iron_ingot", 1)],
        "test:circuit",
        true,
    ));
    assert!(run(&mut camp, &mut m, 2000, |_, m| inside(
        m,
        "minecraft:redstone"
    ) == 1
        && inside(m, "minecraft:iron_ingot") == 1));
    run(&mut camp, &mut m, 60, |_, _| false);
    assert_eq!(camp.machine_runs.len(), 1, "still waiting");
    finish(&mut m, "test:circuit");
    assert!(run(&mut camp, &mut m, 2000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, "test:circuit") == 1));
}

#[test]
fn a_cancelled_batch_returns_every_item() {
    let (mut m, mut camp) = setup(
        "minecraft:furnace",
        &[("minecraft:sand", 1), ("minecraft:coal", 1)],
    );
    let id = camp.start_machine_run(batch(
        "minecraft:furnace",
        &[("minecraft:sand", 1)],
        "minecraft:glass",
        false,
    ));
    assert!(run(&mut camp, &mut m, 2000, |_, m| inside(
        m,
        "minecraft:sand"
    ) == 1));
    camp.cancel_machine_run(id);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, "minecraft:sand") == 1
        && in_stock(m, "minecraft:coal") == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_machine_holding_a_players_items_is_left_alone() {
    let (mut m, mut camp) = setup("ae2:inscriber", &[("minecraft:redstone", 1)]);
    add(m.containers.get_mut(&AT).unwrap(), "minecraft:diamond", 1);
    camp.start_machine_run(batch(
        "ae2:inscriber",
        &[("minecraft:redstone", 1)],
        "test:circuit",
        true,
    ));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(inside(&m, "minecraft:redstone"), 0);
    assert_eq!(inside(&m, "minecraft:diamond"), 1);
}

#[test]
fn a_silent_powered_machine_reports_no_power_and_keeps_the_batch() {
    let (mut m, mut camp) = setup("ae2:inscriber", &[("minecraft:redstone", 1)]);
    camp.start_machine_run(batch(
        "ae2:inscriber",
        &[("minecraft:redstone", 1)],
        "test:circuit",
        true,
    ));
    assert!(run(&mut camp, &mut m, 3000, |c, _| c
        .rt
        .backoff
        .values()
        .any(|(_, r)| *r == Reason::NoPower)));
    assert_eq!(inside(&m, "minecraft:redstone"), 1);
    assert_eq!(camp.machine_runs.len(), 1);
}

fn registry() -> RecipeRegistry {
    let glass = GraphRecipe {
        id: "test:glass".into(),
        kind: "minecraft:smelting".into(),
        inputs: Some(vec![Input {
            ingredient: Ingredient::ItemTag("test:sands".into()),
            amount: Some(1),
            consumption: Consumption::Consumed,
        }]),
        outputs: Some(vec![Output {
            ingredient: Ingredient::Item {
                id: "minecraft:glass".into(),
                metadata: Metadata::IdOnly,
            },
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId("minecraft:furnace".into())),
        time_ticks: Some(200),
        energy: None,
    };
    let tags = [(
        "test:sands".to_owned(),
        TagMembership::Members(vec!["minecraft:red_sand".into(), "minecraft:sand".into()]),
    )];
    RecipeRegistry::new(
        RecipeGraph {
            generation: 1,
            recipes: vec![glass],
            diagnostics: Vec::new(),
        },
        TagSnapshot::new(1, tags.into_iter().collect(), Default::default()),
    )
    .unwrap()
}

#[test]
fn a_server_recipe_is_checked_before_it_is_queued() {
    let (mut m, mut camp) = setup("minecraft:furnace", &[("minecraft:sand", 2)]);
    run(&mut camp, &mut m, 1, |_, _| false);
    let recipes = registry();
    assert_eq!(
        camp.start_recipe_run(&m, &recipes, "test:none", 1),
        Err(BatchError::UnknownRecipe)
    );
    assert_eq!(
        camp.start_recipe_run(&m, &recipes, "test:glass", 3),
        Err(BatchError::Missing)
    );
    let id = camp
        .start_recipe_run(&m, &recipes, "test:glass", 2)
        .unwrap();
    assert_eq!(
        camp.machine_runs[0].batch.inputs,
        vec![("minecraft:sand".to_owned(), 2)]
    );
    assert!(camp.cancel_machine_run(id));
    assert!(camp.machine_runs.is_empty());
    assert!(!camp.cancel_machine_run(id));
    m.blocks.remove(&AT);
    assert_eq!(
        camp.start_recipe_run(&m, &recipes, "test:glass", 1),
        Err(BatchError::NoMachine)
    );
}

#[test]
fn a_busy_machine_is_passed_over_for_a_free_one() {
    const OTHER: Pos = [-6, 64, -5]; // farther from the centre than the busy one
    let (mut m, mut camp) = setup("ae2:inscriber", &[("minecraft:redstone", 1)]);
    add(m.containers.get_mut(&AT).unwrap(), "minecraft:diamond", 1);
    m.blocks.insert(
        OTHER,
        BlockView::Block {
            id: "ae2:inscriber".into(),
            mature: false,
        },
    );
    m.containers.insert(OTHER, Counts::new());
    camp.start_machine_run(batch(
        "ae2:inscriber",
        &[("minecraft:redstone", 1)],
        "test:circuit",
        true,
    ));
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.containers[&OTHER]
        .contains_key("minecraft:redstone")));
    assert_eq!(inside(&m, "minecraft:redstone"), 0);
    assert_eq!(inside(&m, "minecraft:diamond"), 1);
}

const ORB: &str = "powah:energizing_orb";

fn orb_recipe(id: &str, inputs: &[&str]) -> GraphRecipe {
    let item = |id: &str| Ingredient::Item {
        id: id.into(),
        metadata: Metadata::IdOnly,
    };
    GraphRecipe {
        id: id.into(),
        kind: "powah:energizing".into(),
        inputs: Some(
            inputs
                .iter()
                .map(|i| Input {
                    ingredient: item(i),
                    amount: Some(1),
                    consumption: Consumption::Consumed,
                })
                .collect(),
        ),
        outputs: Some(vec![Output {
            ingredient: item("test:crystal"),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId(ORB.into())),
        time_ticks: None,
        energy: Some(1000),
    }
}

#[test]
fn an_energizing_orb_batch_takes_one_item_per_slot() {
    let recipes = vec![
        orb_recipe("test:mixed", &["test:iron", "test:gold"]),
        orb_recipe("test:doubled", &["test:iron", "test:iron"]),
    ];
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    let registry = RecipeRegistry::new(graph, tags).unwrap();
    let stock: Counts = [("test:iron".to_owned(), 4), ("test:gold".to_owned(), 4)]
        .into_iter()
        .collect();
    let one = MachineBatch::from_recipe(&registry, "test:mixed", 1, &stock).unwrap();
    assert_eq!(one.inputs.len(), 2);
    assert!(one.powered);
    let twice = MachineBatch::from_recipe(&registry, "test:doubled", 1, &stock).unwrap();
    assert_eq!(twice.inputs, vec![("test:iron".to_owned(), 2)]);
    for id in ["test:mixed", "test:doubled"] {
        assert_eq!(
            MachineBatch::from_recipe(&registry, id, 2, &stock),
            Err(BatchError::Unsupported)
        );
    }

    let stack = |amount| Stack {
        ingredient: Ingredient::Item {
            id: "test:iron".into(),
            metadata: Metadata::IdOnly,
        },
        amount,
    };
    let step = |runs: u64| Step {
        recipe_id: "test:mixed".into(),
        machine: Machine {
            id: ORB.into(),
            kind: BlockId(ORB.into()),
        },
        runs,
        prerequisites: Vec::new(),
        allocations: vec![Allocation {
            id: 0,
            source: Source::Stock(0),
            stack: stack(runs),
            reusable: false,
            reserved_amount: runs,
        }],
        outputs: vec![stack(runs)],
    };
    let recipe = &registry.graph().recipes[0];
    assert!(MachineBatch::from_step(&step(1), recipe, registry.machines()).is_ok());
    assert_eq!(
        MachineBatch::from_step(&step(2), recipe, registry.machines()),
        Err(BatchError::Unsupported)
    );
}
