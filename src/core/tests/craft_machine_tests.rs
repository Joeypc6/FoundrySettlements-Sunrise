use super::*;
use crate::core::recipes::run::{BatchError, MachineBatch};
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
