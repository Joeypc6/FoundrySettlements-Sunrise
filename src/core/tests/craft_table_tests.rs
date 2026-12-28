//! #706: machines added by a row of `foundry_machines`.

use super::*;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::machines::Machines;
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const CLAY: &str = "test:clay";
const BRICK: &str = "test:brick";
const KILN: &str =
    r#"[{"block": "test:kiln", "recipe": "test:firing", "input": [3], "output": [4]}]"#;

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(kind: &str, station: &str) -> GraphRecipe {
    GraphRecipe {
        id: "test:brick".into(),
        kind: kind.into(),
        inputs: Some(vec![Input {
            ingredient: exact(CLAY),
            amount: Some(1),
            consumption: Consumption::Consumed,
        }]),
        outputs: Some(vec![Output {
            ingredient: exact(BRICK),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId(station.into())),
        time_ticks: Some(200),
        energy: None,
    }
}

fn setup(block: &str, made: GraphRecipe, pack: Option<&str>) -> (Mock, Camp) {
    setup_with(block, made, pack.map_or_else(|| Machines::builtin().clone(), table))
}

fn setup_with(block: &str, made: GraphRecipe, rows: std::sync::Arc<Machines>) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for work in [Work::Operate, Work::Craft, Work::Smith] {
        camp.colonists[0].priorities.set(work, 1);
    }
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    stock(&mut m, CLAY, 1);
    stock(&mut m, "minecraft:coal", 1);
    let graph = RecipeGraph {
        generation: 1,
        recipes: vec![made],
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    let mut registry = RecipeRegistry::new(graph, tags).unwrap();
    registry.set_machines(rows);
    m.registry = Some(std::sync::Arc::new(registry));
    camp.scan(&m);
    (m, camp)
}

fn order(camp: &mut Camp, m: &Mock) -> Result<u32, CraftError> {
    camp.request_craft_job(m, BRICK, 1, Requester::Player(1))
}

#[test]
fn a_packs_row_makes_its_block_a_machine_loaded_by_its_slots() {
    let made = || recipe("test:firing", "test:kiln");
    let (m, mut camp) = setup("test:kiln", made(), None);
    assert!(order(&mut camp, &m).is_err(), "no row, no machine");
    let (mut m, mut camp) = setup("test:kiln", made(), Some(KILN));
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT]
        .contains_key(CLAY)));
    assert_eq!(m.slot_puts, [(CLAY.to_owned(), vec![3])]);
    m.containers
        .insert(AT, Counts::from([(BRICK.to_owned(), 1)]));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, BRICK) == 1));
}

#[test]
fn a_shipped_row_lets_an_iron_furnace_take_smelting_orders() {
    let made = recipe("minecraft:smelting", "minecraft:furnace");
    let (mut m, mut camp) = setup("ironfurnaces:iron_furnace", made, None);
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT]
        .contains_key(CLAY)));
    assert_eq!(
        m.slot_puts,
        [
            (CLAY.to_owned(), vec![0]),
            ("minecraft:coal".to_owned(), vec![1])
        ]
    );
}

#[test]
fn a_soul_campfire_cooks_campfire_orders() {
    let made = recipe("minecraft:campfire_cooking", "minecraft:campfire");
    let (mut m, mut camp) = setup("minecraft:soul_campfire", made, None);
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m
        .campfires
        .get(&AT)
        .is_some_and(|f| f.len() == 1)));
}

const ELECTRIC: &str =
    r#"{"block": "test:electric", "recipe": "test:firing", "input": [0], "output": [1], "power": true}"#;
const BURNER: &str =
    r#"{"block": "test:burner", "recipe": "test:firing", "input": [0], "output": [1], "fuel": 2}"#;
const NEAR: Pos = AT;
const FAR: Pos = [-9, 64, -9];
const SAND: &str = "minecraft:sand";

fn table(rows: &str) -> std::sync::Arc<Machines> {
    let mut table = (**Machines::builtin()).clone();
    table.insert_json(rows).unwrap();
    std::sync::Arc::new(table)
}

#[test]
fn fuel_and_power_come_from_the_row_of_the_machine_there_is() {
    for rows in [[ELECTRIC, BURNER], [BURNER, ELECTRIC]] {
        // The graph's station is the block of the type's first row, standing or not.
        let station = if rows[0] == ELECTRIC { "test:electric" } else { "test:burner" };
        let pack = format!("[{},{}]", rows[0], rows[1]);

        let (mut m, mut camp) = setup("test:electric", recipe("test:firing", station), Some(&pack));
        m.containers.get_mut(&STOCK).unwrap().remove("minecraft:coal");
        order(&mut camp, &m).unwrap();
        assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT].contains_key(CLAY)));
        assert_eq!(m.slot_puts, [(CLAY.to_owned(), vec![0])], "no coal for the powered one");

        let (mut m, mut camp) = setup("test:burner", recipe("test:firing", station), Some(&pack));
        order(&mut camp, &m).unwrap();
        assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT].contains_key(CLAY)));
        assert_eq!(
            m.slot_puts,
            [(CLAY.to_owned(), vec![0]), ("minecraft:coal".to_owned(), vec![2])],
            "the burner is fuelled"
        );
    }
}

#[test]
fn a_packs_powered_smelter_and_a_vanilla_furnace_are_each_loaded_by_their_own_row() {
    let smelter = r#"[{"block": "test:smelter", "recipe": "minecraft:smelting", "input": [0], "output": [1], "power": true}]"#;
    let vanilla = include_str!("../../../data/foundry_settlements/foundry_machines/vanilla.json");
    for (files, station) in [([vanilla, smelter], "minecraft:furnace"), ([smelter, vanilla], "test:smelter")] {
        let mut rows = Machines::default();
        for json in files {
            rows.insert_json(json).unwrap();
        }
        assert_eq!(rows.station("minecraft:smelting"), Some(station));
        let made = recipe("minecraft:smelting", station);
        let (mut m, mut camp) = setup_with("test:smelter", made, std::sync::Arc::new(rows));
        m.blocks.insert(FAR, BlockView::Block { id: "minecraft:furnace".into(), mature: false });
        m.containers.insert(FAR, Counts::new());
        camp.scan(&m);
        // The station block refuses, so the batch goes to the other one.
        let (refusing, other) = if station == "test:smelter" { (AT, FAR) } else { (FAR, AT) };
        m.full.push(refusing);
        order(&mut camp, &m).unwrap();
        assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&other].contains_key(CLAY)));
        assert_eq!(
            m.containers[&other].contains_key("minecraft:coal"),
            other == FAR,
            "only the vanilla furnace is fuelled"
        );
    }
}

/// Two machines, `near` the camp's centre and `far` from it, and a sand batch for a furnace.
fn two_machines(near: &str, far: &str) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    for (at, id) in [(NEAR, near), (FAR, far)] {
        m.blocks.insert(at, BlockView::Block { id: id.into(), mature: false });
        m.containers.insert(at, Counts::new());
    }
    stock(&mut m, SAND, 1);
    stock(&mut m, "minecraft:coal", 2);
    camp.scan(&m);
    camp.start_machine_run(MachineBatch {
        machine: "minecraft:furnace".into(),
        inputs: vec![(SAND.into(), 1)],
        outputs: vec![("minecraft:glass".into(), 1)],
        ticks: 200,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    (m, camp)
}

fn sand_in(m: &Mock, at: Pos) -> bool {
    m.containers[&at].contains_key(SAND)
}

#[test]
fn a_machine_that_refuses_a_batch_is_left_for_another() {
    let (mut m, mut camp) = two_machines("minecraft:furnace", "minecraft:furnace");
    m.full.push(NEAR);
    assert!(run(&mut camp, &mut m, 600, |_, m| sand_in(m, FAR)));
}

#[test]
fn the_station_block_itself_comes_before_a_stand_in() {
    let (mut m, mut camp) = two_machines("ironfurnaces:iron_furnace", "minecraft:furnace");
    assert!(run(&mut camp, &mut m, 600, |_, m| sand_in(m, FAR)));
    assert!(!sand_in(&m, NEAR));
}

#[test]
fn a_machine_that_never_cooks_gives_the_batch_to_another() {
    let (mut m, mut camp) = two_machines("minecraft:furnace", "minecraft:furnace");
    assert!(run(&mut camp, &mut m, 600, |_, m| sand_in(m, NEAR)));
    assert!(run(&mut camp, &mut m, 3000, |_, m| sand_in(m, FAR)));
    assert!(!sand_in(&m, NEAR), "what it took came back out");
}

#[test]
fn a_new_row_is_seen_by_the_next_scan() {
    let (mut m, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), None);
    assert!(!camp.rt.slot_machines.contains(&AT));
    m.rows = Some(table(KILN));
    camp.scan(&m);
    assert!(camp.rt.slot_machines.contains(&AT));
}

fn kiln_batch() -> MachineBatch {
    MachineBatch {
        machine: "test:kiln".into(),
        inputs: vec![(CLAY.into(), 1)],
        outputs: vec![(BRICK.into(), 1)],
        ticks: 200,
        powered: false,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    }
}

#[test]
fn a_loaded_pack_run_goes_on_while_the_recipes_are_captured_again() {
    let (mut m, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), None);
    m.rows = Some(table(KILN));
    m.registry = None;
    camp.scan(&m);
    camp.start_machine_run(kiln_batch());
    assert!(run(&mut camp, &mut m, 600, |_, m| m.containers[&AT].contains_key(CLAY)));
    m.containers.insert(AT, Counts::from([(BRICK.to_owned(), 1)]));
    assert!(run(&mut camp, &mut m, 600, |c, m| c.machine_runs.is_empty() && in_stock(m, BRICK) == 1));
}

#[test]
fn a_batch_whose_row_is_taken_away_comes_back_out() {
    let (mut m, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), Some(KILN));
    camp.start_machine_run(kiln_batch());
    assert!(run(&mut camp, &mut m, 600, |_, m| m.containers[&AT].contains_key(CLAY)));
    m.rows = Some(Machines::builtin().clone());
    assert!(run(&mut camp, &mut m, 600, |_, m| in_stock(m, CLAY) == 1));
    assert!(m.containers[&AT].is_empty());
    assert_eq!(camp.machine_runs.len(), 1, "the batch waits for a machine");
    assert!(!camp.machine_runs[0].loaded);
}

#[test]
fn a_machine_that_refuses_a_batch_keeps_its_own_fuel() {
    let (mut m, mut camp) = two_machines("minecraft:furnace", "minecraft:furnace");
    m.full.push(NEAR);
    // One plank is too little for this batch, so the colony would swap it for coal.
    camp.machine_runs[0].batch.ticks = 2000;
    m.containers.get_mut(&NEAR).unwrap().insert("minecraft:oak_planks".into(), 1);
    assert!(run(&mut camp, &mut m, 600, |_, m| sand_in(m, FAR)));
    assert_eq!(m.containers[&NEAR].get("minecraft:oak_planks"), Some(&1));
}

#[test]
fn a_chest_put_where_a_machine_stood_is_left_alone() {
    let (mut m, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), Some(KILN));
    camp.start_machine_run(kiln_batch());
    assert!(run(&mut camp, &mut m, 600, |_, m| m.containers[&AT].contains_key(CLAY)));
    m.blocks.insert(AT, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    let own = Counts::from([(CLAY.to_owned(), 5), (BRICK.to_owned(), 5)]);
    m.containers.insert(AT, own.clone());
    assert!(run(&mut camp, &mut m, 600, |c, _| !c.machine_runs[0].loaded));
    assert_eq!(m.containers[&AT], own);
}

#[test]
fn a_row_taken_from_a_machine_that_only_holds_tools_gives_only_those() {
    let press = "test:press".to_owned();
    let (mut m, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), Some(KILN));
    camp.start_machine_run(MachineBatch { reusable: vec![(press.clone(), 1)], ..kiln_batch() });
    let waiting = &mut camp.machine_runs[0];
    (waiting.at, waiting.on) = (Some(AT), Some("test:kiln".into()));
    waiting.held = vec![(press.clone(), 1)];
    m.containers.insert(AT, Counts::from([(press.clone(), 1), (CLAY.to_owned(), 5)]));
    m.rows = Some(Machines::builtin().clone());
    assert!(run(&mut camp, &mut m, 600, |_, m| in_stock(m, &press) == 1));
    assert_eq!(m.containers[&AT], Counts::from([(CLAY.to_owned(), 5)]));
}

#[test]
fn a_run_saved_before_it_named_its_block_still_loads() {
    let (_, mut camp) = setup("test:kiln", recipe("test:firing", "test:kiln"), Some(KILN));
    camp.start_machine_run(kiln_batch());
    let mut saved = serde_json::to_value(&camp.machine_runs[0]).unwrap();
    saved.as_object_mut().unwrap().remove("on").unwrap();
    let old: crate::core::recipes::run::MachineRun = serde_json::from_value(saved).unwrap();
    assert_eq!(old, camp.machine_runs[0]);
}
