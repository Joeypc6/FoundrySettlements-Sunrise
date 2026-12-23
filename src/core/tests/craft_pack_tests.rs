//! #713: recipe JSON copied from AE2-Sunrise 4d199b69 `data/ae2/recipe/`, decoded and run by a colonist.

use serde_json::{Value, json};

use super::*;
use crate::core::recipes::jobs::Requester;
use crate::core::recipes::mod_decode::decode;
use crate::core::recipes::run::BatchError;
use crate::core::recipes::{
    Recipe as GraphRecipe, RecipeGraph, RecipeRegistry, TagMembership, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const SILICON_PRESS: &str = "ae2:silicon_press";
const LOGIC_PRESS: &str = "ae2:logic_processor_press";
const SILICON: &str = "ae2:silicon";
const GOLD: &str = "minecraft:gold_ingot";
const REDSTONE: &str = "minecraft:redstone";
const PRINTED_SILICON: &str = "ae2:printed_silicon";
const PRINTED_LOGIC: &str = "ae2:printed_logic_processor";
const PROCESSOR: &str = "ae2:logic_processor";

fn decoded(id: &str, kind: &str, value: Value) -> GraphRecipe {
    let d = decode(kind, &value).expect("known kind");
    GraphRecipe {
        id: id.into(),
        kind: kind.into(),
        inputs: Some(d.inputs),
        outputs: Some(d.outputs),
        station: d.station,
        time_ticks: d.time_ticks,
        energy: d.energy,
    }
}

fn registry() -> RecipeRegistry {
    let recipes = vec![
        decoded(
            "ae2:inscriber/silicon_print",
            "ae2:inscriber",
            json!({"type": "ae2:inscriber", "ingredients": {"middle": "#c:silicon",
                "top": "ae2:silicon_press"}, "mode": "inscribe",
                "result": {"id": "ae2:printed_silicon"}}),
        ),
        decoded(
            "ae2:inscriber/logic_processor_print",
            "ae2:inscriber",
            json!({"type": "ae2:inscriber", "ingredients": {"middle": "#c:gold_ingots",
                "top": "ae2:logic_processor_press"}, "mode": "inscribe",
                "result": {"id": "ae2:printed_logic_processor"}}),
        ),
        decoded(
            "ae2:inscriber/logic_processor",
            "ae2:inscriber",
            json!({"type": "ae2:inscriber", "ingredients": {"bottom": "ae2:printed_silicon",
                "middle": "minecraft:redstone", "top": "ae2:printed_logic_processor"},
                "mode": "press", "result": {"id": "ae2:logic_processor"}}),
        ),
        decoded(
            "ae2:charger/charged_certus_quartz_crystal",
            "ae2:charger",
            json!({"type": "ae2:charger", "ingredient": "ae2:certus_quartz_crystal",
                "result": {"id": "ae2:charged_certus_quartz_crystal"}}),
        ),
    ];
    let tags = [("c:silicon", SILICON), ("c:gold_ingots", GOLD)]
        .map(|(tag, item)| (tag.to_owned(), TagMembership::Members(vec![item.into()])));
    RecipeRegistry::new(
        RecipeGraph {
            generation: 1,
            recipes,
            diagnostics: Vec::new(),
        },
        TagSnapshot::new(1, tags.into_iter().collect(), Default::default()),
    )
    .unwrap()
}

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: "ae2:inscriber".into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    for item in [SILICON_PRESS, LOGIC_PRESS, SILICON, GOLD, REDSTONE] {
        stock(&mut m, item, 1);
    }
    run(&mut camp, &mut m, 1, |_, _| false);
    (m, camp)
}

fn holds(m: &Mock, items: &[&str]) -> bool {
    let inside = &m.containers[&AT];
    inside.len() == items.len() && items.iter().all(|i| inside.get(*i) == Some(&1))
}

fn process(m: &mut Mock, used: &[&str], made: &str) {
    let inside = m.containers.get_mut(&AT).unwrap();
    for item in used {
        inside.remove(*item);
    }
    add(inside, made, 1);
}

#[test]
fn pack_inscriber_recipes_make_a_processor_in_three_steps_with_a_press_swap() {
    let (mut m, mut camp) = setup();
    let recipes = registry();
    for id in ["silicon_print", "logic_processor_print"] {
        let id = format!("ae2:inscriber/{id}");
        camp.start_recipe_run(&m, &recipes, &id, 1).unwrap();
    }
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(
        m,
        &[SILICON_PRESS, SILICON]
    )));
    process(&mut m, &[SILICON], PRINTED_SILICON);
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(
        m,
        &[LOGIC_PRESS, GOLD]
    )));
    process(&mut m, &[GOLD], PRINTED_LOGIC);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, SILICON_PRESS) == 1
        && in_stock(m, LOGIC_PRESS) == 1
        && in_stock(m, PRINTED_SILICON) == 1
        && in_stock(m, PRINTED_LOGIC) == 1));
    camp.start_recipe_run(&m, &recipes, "ae2:inscriber/logic_processor", 1)
        .unwrap();
    let loaded = [PRINTED_SILICON, REDSTONE, PRINTED_LOGIC];
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(m, &loaded)));
    process(&mut m, &loaded, PROCESSOR);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, PROCESSOR) == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn an_inscriber_step_without_its_press_is_missing() {
    let (mut m, mut camp) = setup();
    m.containers
        .values_mut()
        .for_each(|c| _ = c.remove(SILICON_PRESS));
    assert_eq!(
        camp.start_recipe_run(&m, &registry(), "ae2:inscriber/silicon_print", 1),
        Err(BatchError::Missing)
    );
}

const CHARGER_RECIPE: &str = "ae2:charger/charged_certus_quartz_crystal";
const CERTUS: &str = "ae2:certus_quartz_crystal";
const CHARGED: &str = "ae2:charged_certus_quartz_crystal";

fn charger() -> (Mock, Camp) {
    let (mut m, mut camp) = setup();
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: "ae2:charger".into(),
            mature: false,
        },
    );
    camp.scan(&m);
    stock(&mut m, CERTUS, 1);
    m.registry = Some(std::sync::Arc::new(registry()));
    (m, camp)
}

fn charges(m: &mut Mock, camp: &mut Camp) {
    assert!(run(camp, m, 3000, |_, m| holds(m, &[CERTUS])));
    process(m, &[CERTUS], CHARGED);
    assert!(run(camp, m, 3000, |c, m| c.machine_runs.is_empty()
        && in_stock(m, CHARGED) == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_colonist_charges_a_crystal_in_the_pack_charger() {
    let (mut m, mut camp) = charger();
    camp.start_recipe_run(&m, &registry(), CHARGER_RECIPE, 1)
        .unwrap();
    charges(&mut m, &mut camp);
}

#[test]
fn a_craft_job_plans_the_pack_charger() {
    let (mut m, mut camp) = charger();
    camp.request_craft_job(&m, CHARGED, 1, Requester::Player(1))
        .unwrap();
    charges(&mut m, &mut camp);
}

#[test]
fn a_dead_pack_inscriber_reports_no_power() {
    let (mut m, mut camp) = setup();
    camp.start_recipe_run(&m, &registry(), "ae2:inscriber/silicon_print", 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |c, _| c
        .rt
        .backoff
        .values()
        .any(|(_, r)| *r == Reason::NoPower)));
    assert!(holds(&m, &[SILICON_PRESS, SILICON]), "the batch stays in");
}
