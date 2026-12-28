use super::*;
use crate::core::craft_permission::Answer;
use crate::core::recipes::jobs::{Requester, StepKind};
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const MACHINE: &str = "ae2:inscriber";
const METAL: &str = "test:metal";
const INGOT: &str = "test:ingot_mold";
const PLATE: &str = "test:plate_mold";

fn batch(mold: &str, output: &str) -> MachineBatch {
    MachineBatch {
        machine: MACHINE.into(),
        inputs: vec![(METAL.into(), 1)],
        outputs: vec![(output.into(), 1)],
        ticks: 200,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: vec![(mold.into(), 1)],
        fuel: None,
    }
}

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: MACHINE.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    for (item, n) in [(METAL, 2), (INGOT, 1), (PLATE, 1)] {
        stock(&mut m, item, n);
    }
    (m, camp)
}

fn inside(m: &Mock, item: &str) -> u32 {
    m.containers[&AT].get(item).copied().unwrap_or(0)
}

fn loads(camp: &mut Camp, m: &mut Mock, mold: &str) -> bool {
    run(camp, m, 3000, |_, m| {
        inside(m, mold) == 1 && inside(m, METAL) == 1
    })
}

fn process(m: &mut Mock, output: &str) {
    let c = m.containers.get_mut(&AT).unwrap();
    c.remove(METAL);
    add(c, output, 1);
}

#[test]
fn molds_are_swapped_between_steps_and_end_in_storage() {
    let (mut m, mut camp) = setup();
    camp.start_machine_run(batch(INGOT, "test:cast"));
    camp.start_machine_run(batch(PLATE, "test:plate"));
    assert!(loads(&mut camp, &mut m, INGOT));
    assert_eq!(inside(&m, PLATE), 0);
    process(&mut m, "test:cast");
    assert!(loads(&mut camp, &mut m, PLATE));
    assert_eq!(inside(&m, INGOT), 0);
    process(&mut m, "test:plate");
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, PLATE) == 1
        && in_stock(m, "test:plate") == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_tool_the_next_batch_needs_stays_in_until_that_batch_is_cancelled() {
    let (mut m, mut camp) = setup();
    camp.start_machine_run(batch(INGOT, "test:cast"));
    let second = camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(loads(&mut camp, &mut m, INGOT));
    process(&mut m, "test:cast");
    assert!(run(&mut camp, &mut m, 3000, |c, _| c.machine_runs.len() == 1));
    assert_eq!(inside(&m, INGOT), 1);
    assert_eq!(camp.machine_runs[0].held, vec![(INGOT.to_owned(), 1)]);
    assert!(camp.machine_runs[0].on.is_some(), "it knows which block holds the tool");
    assert!(camp.cancel_machine_run(second));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, METAL) == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_cancelled_loaded_batch_returns_its_mold() {
    let (mut m, mut camp) = setup();
    let id = camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(loads(&mut camp, &mut m, INGOT));
    camp.cancel_machine_run(id);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, METAL) == 2));
    assert!(m.containers[&AT].is_empty());
}

const AT2: Pos = [-4, 64, -5];
const TABLE: Pos = [-5, 64, 5];
const FAR_STORE: Pos = [11, 64, 11];
const CLAY: &str = "test:clay";
const HAMMER: &str = "test:hammer";

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(
    kind: &str,
    station: &str,
    inputs: &[(&str, Consumption)],
    output: &str,
) -> GraphRecipe {
    GraphRecipe {
        id: format!("test:{output}"),
        kind: kind.into(),
        inputs: Some(
            inputs
                .iter()
                .map(|&(id, consumption)| Input {
                    ingredient: exact(id),
                    amount: Some(1),
                    consumption,
                })
                .collect(),
        ),
        outputs: Some(vec![Output {
            ingredient: exact(output),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId(station.into())),
        time_ticks: Some(10),
        energy: None,
    }
}

fn hand(inputs: &[(&str, Consumption)], output: &str) -> GraphRecipe {
    recipe("minecraft:crafting", "minecraft:crafting_table", inputs, output)
}

/// A camp with a crafting table, the machine, `stocked` items and `recipes`, but no mold.
fn workshop(colonists: usize, stocked: &[(&str, u32)], recipes: Vec<GraphRecipe>) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(colonists, &mut m);
    for c in &mut camp.colonists {
        c.priorities.set(Work::Operate, 1);
        c.priorities.set(Work::Craft, 1);
    }
    for (at, id) in [(AT, MACHINE), (TABLE, "minecraft:crafting_table")] {
        m.blocks.insert(
            at,
            BlockView::Block {
                id: id.into(),
                mature: false,
            },
        );
    }
    m.containers.insert(AT, Counts::new());
    for (item, n) in stocked {
        stock(&mut m, item, *n);
    }
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    run(&mut camp, &mut m, 1, |_, _| false);
    (m, camp)
}

fn mold_recipe() -> GraphRecipe {
    hand(&[(CLAY, Consumption::Consumed)], INGOT)
}

#[test]
fn the_most_durable_mold_is_taken_even_from_a_farther_store() {
    let (mut m, mut camp) = setup();
    m.containers.insert(FAR_STORE, Counts::new());
    add(m.containers.get_mut(&FAR_STORE).unwrap(), INGOT, 2);
    m.uses.insert((STOCK, INGOT.into()), vec![3]);
    m.uses.insert((FAR_STORE, INGOT.into()), vec![50, 7]);
    camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(loads(&mut camp, &mut m, INGOT));
    assert_eq!(m.uses[&(FAR_STORE, INGOT.to_owned())], vec![7]);
    assert_eq!(m.uses[&(STOCK, INGOT.to_owned())], vec![3]);
    assert_eq!(in_stock(&m, INGOT), 1);
}

#[test]
fn a_mold_that_is_nowhere_is_crafted_once_the_colony_may() {
    let (mut m, mut camp) = workshop(1, &[(METAL, 1), (CLAY, 1)], vec![mold_recipe()]);
    camp.start_machine_run(batch(INGOT, "test:cast"));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(camp.craft_jobs.is_empty(), "nobody has allowed it yet");
    assert_eq!(in_stock(&m, CLAY), 1);
    camp.answer_craft(INGOT, Some(Answer::Allowed));
    assert!(run(&mut camp, &mut m, 4000, |_, m| inside(m, INGOT) == 1
        && inside(m, METAL) == 1));
    assert_eq!(in_stock(&m, CLAY), 0);
}

#[test]
fn a_mold_another_colonist_is_using_is_waited_for_not_ordered() {
    let (mut m, mut camp) = workshop(
        2,
        &[(METAL, 2), (CLAY, 1), (INGOT, 1)],
        vec![mold_recipe()],
    );
    m.blocks.insert(
        AT2,
        BlockView::Block {
            id: MACHINE.into(),
            mature: false,
        },
    );
    m.containers.insert(AT2, Counts::new());
    camp.answer_craft(INGOT, Some(Answer::Allowed));
    camp.start_machine_run(batch(INGOT, "test:cast"));
    camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(!run(&mut camp, &mut m, 800, |c, _| !c.craft_jobs.is_empty()));
    assert_eq!(in_stock(&m, CLAY), 1);
    assert_eq!(camp.machine_runs.len(), 2);
}

#[test]
fn a_craft_job_makes_the_missing_mold_first_and_stores_it_after() {
    let cast = recipe(
        MACHINE,
        MACHINE,
        &[
            (METAL, Consumption::Consumed),
            (INGOT, Consumption::Reusable),
        ],
        "test:cast",
    );
    let (mut m, mut camp) = workshop(1, &[(METAL, 1), (CLAY, 1)], vec![mold_recipe(), cast]);
    camp.request_craft_job(&m, "test:cast", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(camp.craft_jobs[0].steps.len(), 2);
    assert!(run(&mut camp, &mut m, 4000, |_, m| inside(m, INGOT) == 1
        && inside(m, METAL) == 1));
    process(&mut m, "test:cast");
    assert!(run(&mut camp, &mut m, 4000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:cast") == 1
        && in_stock(m, INGOT) == 1));
    assert!(m.containers[&AT].is_empty());
    assert_eq!(total(&m, CLAY), 0);
}

fn hammering() -> (Mock, Camp) {
    let plate = hand(
        &[
            (METAL, Consumption::Consumed),
            (HAMMER, Consumption::Reusable),
        ],
        "test:plate",
    );
    workshop(1, &[(METAL, 2), (HAMMER, 1)], vec![plate])
}

#[test]
fn a_hand_recipe_uses_its_tool_for_every_craft_and_puts_it_back() {
    let (mut m, mut camp) = hammering();
    camp.request_craft_job(&m, "test:plate", 2, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 4000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:plate") == 2
        && in_stock(m, HAMMER) == 1));
    assert_eq!(total(&m, METAL), 0);
}

#[test]
fn a_cancelled_hand_job_still_returns_the_tool() {
    let (mut m, mut camp) = hammering();
    let id = camp
        .request_craft_job(&m, "test:plate", 2, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 4000, |_, m| in_stock(m, HAMMER) == 0));
    assert!(camp.cancel_craft_job(id));
    assert!(run(&mut camp, &mut m, 4000, |_, m| in_stock(m, HAMMER) == 1));
}

#[test]
fn a_hand_step_saved_before_tools_has_none() {
    let old = r#"{"Hand":{"station":"minecraft:crafting_table","runs":[[["test:ore",1]]],"output":"test:plate","count":1}}"#;
    let kind: StepKind = serde_json::from_str(old).unwrap();
    assert!(matches!(kind, StepKind::Hand { ref tools, .. } if tools.is_empty()));
}
