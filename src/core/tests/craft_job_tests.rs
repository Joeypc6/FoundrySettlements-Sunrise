use super::*;
use crate::core::craft_permission::{self, Answer};
use crate::core::ToolKind;
use crate::core::recipes::jobs::{CraftError, Requester, StepKind};
use crate::core::recipes::run::MachineBatch;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const TABLE: Pos = [-5, 64, -5];
const PRESS: Pos = [-5, 64, 5];
const MOLD: &str = "test:mold";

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

fn setup(colonists: usize) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(colonists, &mut m);
    for c in &mut camp.colonists {
        c.priorities.set(Work::Craft, 1);
    }
    m.blocks.insert(
        TABLE,
        BlockView::Block {
            id: "minecraft:crafting_table".into(),
            mature: false,
        },
    );
    let recipes = vec![
        recipe("test:a", &[("test:ore", 1)], "test:plate"),
        recipe("test:b", &[("test:wire_raw", 1)], "test:wire"),
        recipe(
            "test:c",
            &[("test:plate", 1), ("test:wire", 1)],
            "test:gear",
        ),
    ];
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    stock(&mut m, "test:ore", 1);
    stock(&mut m, "test:wire_raw", 1);
    camp.scan(&m);
    (m, camp)
}

fn allow(camp: &mut Camp) {
    for item in ["test:plate", "test:wire", "test:gear"] {
        camp.answer_craft(item, Some(Answer::Allowed));
    }
}

#[test]
fn permission_is_asked_once_and_materials_are_held_then_released() {
    let (m, mut camp) = setup(1);
    let ask = camp.request_craft_job(&m, "test:gear", 1, Requester::Build);
    assert!(matches!(ask, Err(CraftError::NeedsPermission(_))));
    allow(&mut camp);
    let id = camp
        .request_craft_job(&m, "test:gear", 1, Requester::Build)
        .unwrap();
    assert_eq!(camp.stock(&m, "test:ore"), 0, "held for the job");
    assert!(camp.cancel_craft_job(id));
    assert_eq!(camp.stock(&m, "test:ore"), 1);
}

#[test]
fn a_revoked_permission_cancels_the_colonys_job_but_not_a_players() {
    let (m, mut camp) = setup(1);
    allow(&mut camp);
    camp.request_craft_job(&m, "test:gear", 1, Requester::Build)
        .unwrap();
    camp.answer_craft("test:plate", None);
    assert!(camp.craft_jobs.is_empty());
    camp.request_craft_job(&m, "test:gear", 1, Requester::Player(1))
        .unwrap();
    camp.answer_craft("test:plate", Some(Answer::Refused));
    assert_eq!(camp.craft_jobs.len(), 1);
}

#[test]
fn two_colonists_share_a_tree() {
    let (mut m, mut camp) = setup(2);
    camp.request_craft_job(&m, "test:gear", 1, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 4000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:gear") == 1));
    assert_eq!(total(&m, "test:ore") + total(&m, "test:plate"), 0);
}

/// Ticks until the ordered gear is in stock.
fn ticks_for_gear(rows: std::sync::Arc<materials::MaterialData>) -> u64 {
    let (mut m, mut camp) = setup(1);
    m.material_rows = rows;
    camp.request_craft_job(&m, "test:gear", 1, Requester::Player(1)).unwrap();
    let start = m.time;
    assert!(run(&mut camp, &mut m, 6000, |c, m| c.craft_jobs.is_empty() && in_stock(m, "test:gear") == 1));
    m.time - start
}

#[test]
fn an_ordered_craft_takes_longer_with_a_slow_material() {
    let plain = ticks_for_gear(Default::default());
    let slow = ticks_for_gear(super::material_data_tests::mythril(&["test:ore", "test:plate"], &[]));
    assert!(slow >= plain + 20, "{plain} {slow}");
}

fn publish(m: &mut Mock, recipes: Vec<GraphRecipe>) {
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
}

fn machine(m: &mut Mock, camp: &mut Camp, block: &str) {
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        PRESS,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(PRESS, Counts::new());
    camp.scan(m);
}

/// An inscriber that casts ore into a cast and the cast into a rod, with one mold.
fn presses() -> (Mock, Camp) {
    let (mut m, mut camp) = setup(1);
    machine(&mut m, &mut camp, "ae2:inscriber");
    let press = |id: &str, input: &str, output: &str| {
        let mut r = recipe(id, &[(input, 1), (MOLD, 1)], output);
        r.kind = "ae2:inscriber".into();
        r.station = Some(BlockId("ae2:inscriber".into()));
        r.inputs.as_mut().unwrap()[1].consumption = Consumption::Reusable;
        r
    };
    publish(
        &mut m,
        vec![
            press("test:d", "test:ore", "test:cast"),
            press("test:e", "test:cast", "test:rod"),
        ],
    );
    stock(&mut m, MOLD, 1);
    (m, camp)
}

#[test]
fn a_mold_shared_by_two_machine_steps_is_held_once_and_returned() {
    let (mut m, mut camp) = presses();
    camp.request_craft_job(&m, "test:rod", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(camp.craft_jobs[0].held.get(MOLD), Some(&1));
    assert_eq!(camp.stock(&m, MOLD), 0);
    for (input, output) in [("test:ore", "test:cast"), ("test:cast", "test:rod")] {
        assert!(run(&mut camp, &mut m, 3000, |_, m| {
            let inside = &m.containers[&PRESS];
            inside.get(input) == Some(&1) && inside.get(MOLD) == Some(&1)
        }));
        let inside = m.containers.get_mut(&PRESS).unwrap();
        inside.remove(input);
        add(inside, output, 1);
        // The cast is also the next step's input: wait until it has left the machine.
        if output == "test:cast" {
            assert!(run(&mut camp, &mut m, 3000, |c, _| c.craft_jobs[0].steps
                [0]
            .done));
        }
    }
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:rod") == 1
        && in_stock(m, MOLD) == 1));
    assert_eq!(camp.stock(&m, MOLD), 1);
}

#[test]
fn a_mold_in_the_machine_does_not_also_hold_the_spare() {
    let (mut m, mut camp) = presses();
    stock(&mut m, MOLD, 1);
    camp.request_craft_job(&m, "test:cast", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(camp.stock(&m, MOLD), 1, "one of the two is held");
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&PRESS].get(MOLD)
        == Some(&1)
        && m.containers[&PRESS].get("test:ore") == Some(&1)));
    camp.hold_craft_stock(&m);
    assert_eq!(camp.stock(&m, MOLD), 1, "the spare stays free");
}

#[test]
fn a_silent_powered_machine_marks_its_run() {
    let (mut m, mut camp) = presses();
    camp.start_machine_run(MachineBatch {
        machine: "ae2:inscriber".into(),
        inputs: vec![("test:ore".into(), 1)],
        outputs: vec![("test:cast".into(), 1)],
        ticks: 200,
        powered: true,
        runs: 1,
        planned_on: None,
        reusable: Vec::new(),
        fuel: None,
    });
    assert!(!camp.station_unpowered("ae2:inscriber"));
    assert!(run(&mut camp, &mut m, 3000, |c, _| c.station_unpowered("ae2:inscriber")));
}

#[test]
fn an_order_over_one_hand_batch_is_split_and_finished() {
    let (mut m, mut camp) = setup(2);
    stock(&mut m, "test:ore", 129);
    camp.request_craft_job(&m, "test:plate", 130, Requester::Player(1))
        .unwrap();
    let sizes: Vec<usize> = camp.craft_jobs[0]
        .steps
        .iter()
        .map(|s| match &s.kind {
            StepKind::Hand { runs, .. } => runs.len(),
            StepKind::Machine { .. } | StepKind::Direct { .. } => 0,
        })
        .collect();
    assert_eq!(sizes, [64, 64, 2]);
    assert!(run(&mut camp, &mut m, 8000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:plate") == 130));
}

#[test]
fn each_hand_craft_gets_one_of_every_ingredient() {
    let (mut m, mut camp) = setup(1);
    stock(&mut m, "test:plate", 2);
    stock(&mut m, "test:wire", 2);
    camp.request_craft_job(&m, "test:gear", 2, Requester::Player(1))
        .unwrap();
    let StepKind::Hand { runs, .. } = &camp.craft_jobs[0].steps[0].kind else {
        panic!("a hand step")
    };
    let one = vec![("test:plate".to_owned(), 1), ("test:wire".to_owned(), 1)];
    assert_eq!(runs, &vec![one.clone(), one]);
}

#[test]
fn an_orb_order_of_three_runs_is_done_as_three_single_batches() {
    let (mut m, mut camp) = setup(1);
    machine(&mut m, &mut camp, "powah:energizing_orb");
    let mut orb = recipe(
        "test:orb",
        &[("test:ore", 1), ("test:wire_raw", 1)],
        "test:crystal",
    );
    orb.kind = "powah:energizing".into();
    orb.station = Some(BlockId("powah:energizing_orb".into()));
    orb.energy = Some(100);
    publish(&mut m, vec![orb]);
    stock(&mut m, "test:ore", 2);
    stock(&mut m, "test:wire_raw", 2);
    camp.request_craft_job(&m, "test:crystal", 3, Requester::Player(1))
        .unwrap();
    assert_eq!(camp.craft_jobs[0].steps.len(), 3);
    for _ in 0..3 {
        assert!(run(&mut camp, &mut m, 3000, |_, m| {
            let inside = &m.containers[&PRESS];
            inside.get("test:ore") == Some(&1) && inside.get("test:wire_raw") == Some(&1)
        }));
        let inside = m.containers.get_mut(&PRESS).unwrap();
        inside.clear();
        add(inside, "test:crystal", 1);
    }
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:crystal") == 3));
}

#[test]
fn a_tool_is_the_smiths_work_and_the_crafters_when_nobody_smiths() {
    let (mut m, mut camp) = setup(1);
    publish(
        &mut m,
        vec![recipe(
            "test:pick",
            &[("test:ore", 3)],
            "minecraft:iron_pickaxe",
        )],
    );
    stock(&mut m, "test:ore", 2);
    camp.request_craft_job(&m, "minecraft:iron_pickaxe", 1, Requester::Player(1))
        .unwrap();
    let board = |camp: &mut Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_craft_jobs(m, &mut board);
        board.into_iter().map(|j| j.key).collect::<Vec<_>>()
    };
    let work = |keys: &[JobKey]| keys.iter().map(JobKey::work).collect::<Vec<_>>();
    let smiths = board(&mut camp, &m);
    assert_eq!(work(&smiths), [Work::Smith]);
    let id = camp.colonists[0].id;
    camp.rt.claims.insert(smiths[0].clone(), id);
    camp.colonists[0].priorities.set(Work::Smith, 0);
    assert_eq!(board(&mut camp, &m), smiths, "a claimed step keeps its key");
    camp.rt.claims.clear();
    assert_eq!(work(&board(&mut camp, &m)), [Work::Craft]);
}

#[test]
fn a_wanted_tool_is_crafted_through_its_whole_chain_once_allowed() {
    let (mut m, mut camp) = setup(1);
    publish(
        &mut m,
        vec![
            recipe(
                "test:planks",
                &[("minecraft:oak_log", 1)],
                "minecraft:oak_planks",
            ),
            recipe(
                "test:pick",
                &[("minecraft:oak_planks", 3)],
                "minecraft:wooden_pickaxe",
            ),
        ],
    );
    stock(&mut m, "minecraft:oak_log", 3);
    camp.rt.tool_demand.insert(ToolKind::Pickaxe, 1);
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert!(camp.rt.asks.signals.iter().all(|s| s.craft.is_none()), "no tool asks before Metallurgy");
    camp.research.grant("Metallurgy");
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty(), "nobody has allowed it yet");
    camp.answer_craft("minecraft:oak_planks", Some(Answer::Allowed));
    camp.answer_craft("minecraft:wooden_pickaxe", Some(Answer::Allowed));
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert_eq!(camp.craft_jobs.len(), 1);
    assert_eq!(camp.craft_jobs[0].item, "minecraft:wooden_pickaxe");
    assert_eq!(camp.craft_jobs[0].steps.len(), 2);
}

#[test]
fn a_huts_food_request_becomes_a_craft_job() {
    let (mut m, mut camp) = setup(1);
    let order = camp
        .place_order(
            crate::core::blueprint::hut(Work::Cook, 1),
            [40, 64, 40],
            0,
            None,
            &[],
            None,
        )
        .unwrap();
    camp.finish_order(order, 1);
    publish(
        &mut m,
        vec![recipe(
            "test:hay",
            &[("minecraft:hay_block", 1)],
            "minecraft:wheat",
        )],
    );
    stock(&mut m, "minecraft:hay_block", 4);
    camp.answer_craft("minecraft:wheat", Some(Answer::Allowed));
    crate::core::modules::sync_requests(&mut camp, &Counts::new(), 0);
    let mut board = vec![crate::core::jobs::Job {
        key: JobKey::Prepare { item: "minecraft:wheat".into() },
        at: STOCK,
        urgent: false,
        detail: crate::core::jobs::Detail::Patrol,
    }];
    camp.plan_craft_jobs(&m, &mut board);
    assert!(camp.craft_jobs.is_empty(), "the builder's job already makes wheat");
    camp.plan_craft_jobs(&m, &mut Vec::new());
    let jobs: Vec<(&str, u32)> = camp
        .craft_jobs
        .iter()
        .map(|j| (j.item.as_str(), j.count))
        .collect();
    assert_eq!(jobs, [("minecraft:wheat", 4)]);
}

#[test]
fn a_colony_short_of_meals_orders_bread() {
    let (mut m, mut camp) = setup(1);
    publish(
        &mut m,
        vec![recipe(
            "test:bread",
            &[("minecraft:wheat", 3)],
            "minecraft:bread",
        )],
    );
    stock(&mut m, "minecraft:wheat", 24);
    camp.answer_craft("minecraft:bread", Some(Answer::Allowed));
    camp.plan_craft_jobs(&m, &mut Vec::new());
    let jobs: Vec<(&str, u32)> = camp
        .craft_jobs
        .iter()
        .map(|j| (j.item.as_str(), j.count))
        .collect();
    assert_eq!(jobs, [("minecraft:bread", 8)]);
}

#[test]
fn a_paused_steak_bill_does_not_keep_the_bread_away() {
    use crate::core::bills::{Bench, BillMode};
    let (mut m, mut camp) = setup(1);
    publish(&mut m, vec![recipe("test:bread", &[("minecraft:wheat", 3)], "minecraft:bread")]);
    stock(&mut m, "minecraft:wheat", 24);
    stock(&mut m, "minecraft:beef", 9);
    stock(&mut m, "minecraft:cooked_beef", 2);
    camp.answer_craft("minecraft:bread", Some(Answer::Allowed));
    camp.colonists[0].priorities.set(Work::Cook, 1);
    camp.rt.stations = vec![[-5, 64, 0]];
    let paused = |is_paused| BillMode::DoUntilCount { target: 2, pause_when_satisfied: true, unpause_at: 1, is_paused };
    let id = camp.order_production(&m, Bench::Cook, "minecraft:cooked_beef", paused(false)).unwrap();
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty(), "steaks are on the way");
    camp.bills.get_mut(id).unwrap().mode = paused(true);
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert_eq!(camp.craft_jobs.iter().map(|j| j.item.as_str()).collect::<Vec<_>>(), ["minecraft:bread"]);
}

#[test]
fn a_builds_missing_item_is_made_by_the_colony_and_asked_about_once() {
    let (mut m, mut camp) = setup(1);
    camp.rt
        .build_supply
        .set_order(1, Vec::new(), vec![("test:plate".into(), 1)]);
    let asks = |camp: &Camp| {
        let signals = camp.rt.asks.signals.iter();
        signals.filter(|s| s.craft.is_some()).count()
    };
    camp.plan_permitted_crafts(&m);
    camp.plan_permitted_crafts(&m);
    assert!(camp.craft_jobs.is_empty());
    assert_eq!(asks(&camp), 1);
    camp.answer_craft("test:plate", Some(Answer::Allowed));
    camp.plan_permitted_crafts(&m);
    assert_eq!((camp.craft_jobs.len(), asks(&camp)), (1, 0));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:plate") == 1));
}

#[test]
fn missing_tools_share_one_scan_and_an_item_without_a_recipe_reads_nothing() {
    let (mut m, mut camp) = setup(1);
    machine(&mut m, &mut camp, "ae2:inscriber");
    let pressed = |tool: &str| {
        let mut r = recipe(tool, &[("test:blank", 1)], tool);
        r.station = Some(BlockId("ae2:inscriber".into()));
        r
    };
    publish(
        &mut m,
        ["pickaxe", "axe", "shovel"]
            .map(|tool| pressed(&format!("minecraft:wooden_{tool}")))
            .to_vec(),
    );
    camp.research.grant("Metallurgy");
    for kind in [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel] {
        camp.rt.tool_demand.insert(kind, 1);
    }
    m.block_reads.set(0);
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert_eq!(camp.rt.craft_retry.keys().filter(|k| k.starts_with("tool:")).count(), 3);
    assert!(m.block_reads.get() < 100, "one walk of the area is 9801 reads: {}", m.block_reads.get());
    m.block_reads.set(0);
    assert_eq!(
        camp.request_craft_job(&m, "minecraft:potato", 4, Requester::Build),
        Err(CraftError::NoPlan)
    );
    assert_eq!(m.block_reads.get(), 0);
}

fn plate_on_the_build_list() -> (Mock, Camp) {
    let (mut m, mut camp) = setup(1);
    stock(&mut m, "test:ore", 1);
    m.making = vec![craft_permission::Candidate {
        recipe: Recipe {
            inputs: vec![("test:ore".into(), 1)],
            output: "test:plate".into(),
            count: 1,
            execution: None,
        },
        station: craft_permission::Station::Hand,
    }];
    camp.rt
        .build_supply
        .set_order(1, Vec::new(), vec![("test:plate".into(), 1)]);
    camp.answer_craft("test:plate", Some(Answer::Allowed));
    (m, camp)
}

#[test]
fn the_builder_planner_leaves_an_item_a_craft_job_makes() {
    let (m, mut camp) = plate_on_the_build_list();
    let planned = |camp: &mut Camp| {
        let mut board = Vec::new();
        camp.plan_permitted_crafts(&m);
        camp.plan_direct_crafts(&m, &mut board);
        board.len()
    };
    assert_eq!(planned(&mut camp), 1);
    camp.request_craft_job(&m, "test:plate", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(planned(&mut camp), 0);
}

#[test]
fn an_item_a_colonist_or_furnace_is_making_is_not_ordered_again() {
    use crate::core::ui::recipe_tree::{Offer, RecipeRef, gather, hash};
    let (mut m, mut camp) = plate_on_the_build_list();
    let target = RecipeRef::Missing { order: 1, hash: hash("test:plate") };
    let offer = |camp: &Camp, m: &Mock| {
        gather(camp, m, m.registry.as_deref(), target).unwrap().offer
    };
    assert_eq!(offer(&camp, &m), Offer::Order);
    let who = camp.colonists[0].id;
    camp.rt.claims.insert(JobKey::Prepare { item: "test:plate".into() }, who);
    assert_eq!(offer(&camp, &m), Offer::Making { cancel: None });
    assert_eq!(
        camp.request_craft_job(&m, "test:plate", 1, Requester::Player(1)),
        Err(CraftError::Open)
    );
    let furnace = [-3, 64, 5];
    block(&mut m, furnace, crate::core::power_machines::ELECTRIC_FURNACE);
    m.containers.insert(furnace, Counts::from([("minecraft:sand".to_owned(), 1)]));
    camp.rt.smelters = vec![furnace];
    assert_eq!(
        camp.request_craft_job(&m, "minecraft:glass", 1, Requester::Player(1)),
        Err(CraftError::Open)
    );
}

#[test]
fn a_tool_being_made_is_not_made_by_the_other_planner() {
    let (mut m, mut camp) = setup(1);
    publish(
        &mut m,
        vec![recipe("test:pick", &[("test:ore", 1)], "minecraft:wooden_pickaxe")],
    );
    stock(&mut m, "minecraft:cobblestone", 3);
    stock(&mut m, "minecraft:stick", 2);
    camp.research.grant("Metallurgy");
    camp.answer_craft("minecraft:wooden_pickaxe", Some(Answer::Allowed));
    camp.rt.tool_demand.insert(ToolKind::Pickaxe, 1);
    let table_jobs = |camp: &mut Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_professions(m, &mut board);
        board.iter().filter(|j| matches!(j.key, JobKey::Craft { .. })).count()
    };
    assert_eq!(table_jobs(&mut camp, &m), 1);
    let ordered = camp
        .request_craft_job(&m, "minecraft:wooden_pickaxe", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(table_jobs(&mut camp, &m), 0);
    assert!(camp.cancel_craft_job(ordered));
    // Without cobblestone the table has no pickaxe to make, only the craft jobs do.
    m.containers.get_mut(&STOCK).unwrap().remove("minecraft:cobblestone");
    camp.rt.craft_retry.clear();
    let who = camp.colonists[0].id;
    camp.rt.claims.insert(JobKey::Craft { item: "minecraft:stone_pickaxe".into() }, who);
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty(), "a colonist has a pickaxe in hand");
    camp.rt.claims.clear();
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert_eq!(camp.craft_jobs.len(), 1);
}

#[test]
fn a_huts_rod_waits_for_metallurgy() {
    let (mut m, mut camp) = setup(1);
    camp.workplaces.push(crate::core::camp::Workplace {
        id: 2,
        work: Work::Fish,
        tier: 1,
        origin: [0, 64, 0],
        rot: 0,
        station: [0, 64, 0],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    publish(
        &mut m,
        vec![recipe("test:rod", &[("test:ore", 1)], "minecraft:fishing_rod")],
    );
    camp.answer_craft("minecraft:fishing_rod", Some(Answer::Allowed));
    crate::core::modules::sync_requests(&mut camp, &Counts::new(), 0);
    camp.plan_craft_jobs(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty());
    camp.research.grant("Metallurgy");
    camp.plan_craft_jobs(&m, &mut Vec::new());
    let jobs: Vec<&str> = camp.craft_jobs.iter().map(|j| j.item.as_str()).collect();
    assert_eq!(jobs, ["minecraft:fishing_rod"]);
}

fn orb_recipe(inputs: &[(&str, u64)]) -> GraphRecipe {
    let mut orb = recipe("test:orb", inputs, "test:crystal");
    orb.kind = "powah:energizing".into();
    orb.station = Some(BlockId("powah:energizing_orb".into()));
    orb.energy = Some(100);
    orb
}

#[test]
fn a_large_orb_order_leaves_room_for_other_machine_work_and_still_finishes() {
    let (mut m, mut camp) = setup(1);
    machine(&mut m, &mut camp, "powah:energizing_orb");
    let furnace = [-3, 64, 5];
    block(&mut m, furnace, "minecraft:furnace");
    m.containers.insert(furnace, Counts::new());
    camp.scan(&m);
    let mut smelt = recipe("test:glass", &[("minecraft:sand", 1)], "minecraft:glass");
    smelt.kind = "minecraft:smelting".into();
    smelt.station = Some(BlockId("minecraft:furnace".into()));
    publish(
        &mut m,
        vec![orb_recipe(&[("test:ore", 1), ("test:wire_raw", 1)]), smelt],
    );
    stock(&mut m, "test:ore", 4);
    stock(&mut m, "test:wire_raw", 4);
    stock(&mut m, "minecraft:sand", 1);
    stock(&mut m, "minecraft:coal", 1);
    camp.request_craft_job(&m, "test:crystal", 5, Requester::Player(1))
        .unwrap();
    let glass = camp
        .request_craft_job(&m, "minecraft:glass", 1, Requester::Player(1))
        .unwrap();
    camp.plan_craft_jobs(&m, &mut Vec::new());
    let runs: Vec<&str> = camp.machine_runs.iter().map(|r| r.batch.machine.as_str()).collect();
    assert_eq!(
        runs,
        ["powah:energizing_orb", "powah:energizing_orb", "minecraft:furnace"]
    );
    assert!(camp.cancel_craft_job(glass));
    for _ in 0..5 {
        assert!(run(&mut camp, &mut m, 3000, |_, m| {
            let inside = &m.containers[&PRESS];
            inside.get("test:ore") == Some(&1) && inside.get("test:wire_raw") == Some(&1)
        }));
        let inside = m.containers.get_mut(&PRESS).unwrap();
        inside.clear();
        add(inside, "test:crystal", 1);
    }
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:crystal") == 5));
}

#[test]
fn an_orb_recipe_listing_an_item_twice_is_fed_one_to_a_slot() {
    let (mut m, mut camp) = setup(1);
    machine(&mut m, &mut camp, "powah:energizing_orb");
    publish(&mut m, vec![orb_recipe(&[("test:ore", 1), ("test:ore", 1)])]);
    stock(&mut m, "test:ore", 1);
    camp.request_craft_job(&m, "test:crystal", 1, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&PRESS].get("test:ore")
        == Some(&2)));
    assert_eq!(m.apart, [("test:ore".to_owned(), 2)]);
    let inside = m.containers.get_mut(&PRESS).unwrap();
    inside.clear();
    add(inside, "test:crystal", 1);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:crystal") == 1));
}

fn wants_a_pickaxe() -> (Mock, Camp) {
    let (mut m, mut camp) = setup(1);
    camp.research.grant("Metallurgy");
    stock(&mut m, "minecraft:cobblestone", 3);
    stock(&mut m, "minecraft:stick", 2);
    camp.rt.tool_demand.insert(ToolKind::Pickaxe, 1);
    (m, camp)
}

#[test]
fn a_table_tool_is_a_craft_job_holding_its_materials_without_asking() {
    let (mut m, mut camp) = wants_a_pickaxe();
    camp.plan_professions(&m, &mut Vec::new());
    let jobs: Vec<(&str, bool)> = camp.craft_jobs.iter().map(|j| (j.item.as_str(), j.direct())).collect();
    assert_eq!(jobs, [("minecraft:stone_pickaxe", true)]);
    assert_eq!(camp.stock(&m, "minecraft:cobblestone"), 0, "held for the tool");
    assert!(camp.rt.asks.signals.iter().all(|s| s.craft.is_none()));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && total(m, "minecraft:stone_pickaxe") == 1));
    assert_eq!(total(&m, "minecraft:cobblestone"), 0);
}

#[test]
fn a_refused_tool_gets_no_craft_job() {
    let (m, mut camp) = wants_a_pickaxe();
    camp.answer_craft("minecraft:stone_pickaxe", Some(Answer::Refused));
    camp.plan_professions(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty());
}

#[test]
fn cancelling_a_table_craft_stops_the_worker_and_keeps_the_materials() {
    let (mut m, mut camp) = wants_a_pickaxe();
    let who = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.cargo(who).contains_key("minecraft:cobblestone")));
    let id = camp.craft_jobs[0].id;
    camp.rt.tool_demand.clear();
    assert!(camp.cancel_craft_job(id));
    assert!(camp.colonists[0].task.is_none());
    assert_eq!(total(&m, "minecraft:cobblestone"), 3);
    assert_eq!(total(&m, "minecraft:stone_pickaxe"), 0);
}

fn direct_step(output: &str, input: &str) -> StepKind {
    StepKind::Direct {
        key: JobKey::Prepare { item: output.into() },
        station: craft_permission::Station::Hand,
        spot: None,
        recipe: Recipe { inputs: vec![(input.into(), 1)], output: output.into(), count: 1, execution: None },
        times: 1,
        tool: false,
    }
}

/// A two step chain with its first step done: the bronze it made is what the second still needs.
fn half_done_chain(camp: &mut Camp, m: &mut Mock) {
    let steps = vec![direct_step("test:bronze", "test:ore"), direct_step("test:frame", "test:bronze")];
    assert!(camp.start_direct_craft(&*m, steps));
    let id = camp.craft_jobs[0].id;
    m.containers.get_mut(&STOCK).unwrap().remove("test:ore");
    camp.finish_craft_step(id, 0);
}

#[test]
fn a_half_done_chain_whose_materials_vanished_is_planned_anew() {
    let (mut m, mut camp) = setup(1);
    half_done_chain(&mut camp, &mut m);
    camp.plan_direct_crafts(&m, &mut Vec::new());
    assert!(camp.craft_jobs.is_empty());
}

#[test]
fn in_a_fight_a_guards_weapon_takes_materials_from_work_nobody_does() {
    let (mut m, mut camp) = setup(1);
    camp.research.grant("Metallurgy");
    camp.colonists[0].hired = Some(Work::Guard);
    m.melee_ranks.insert("test:blade".into(), 4);
    m.melee_recipes.push(Recipe {
        inputs: vec![("test:bronze".into(), 1)],
        output: "test:blade".into(),
        count: 1,
        execution: None,
    });
    half_done_chain(&mut camp, &mut m);
    stock(&mut m, "test:bronze", 1);
    let made = |camp: &mut Camp, m: &Mock| {
        camp.hold_craft_stock(m);
        camp.plan_professions(m, &mut Vec::new());
        camp.craft_jobs.iter().map(|j| j.item.clone()).collect::<Vec<_>>()
    };
    assert_eq!(made(&mut camp, &m), ["test:frame"]);
    camp.rt.threats.push(Creature { handle: 7, hostile: true, ..Default::default() });
    assert_eq!(made(&mut camp, &m), ["test:blade"]);
}

#[test]
fn work_nobody_took_neither_fills_the_queue_nor_blocks_a_players_order() {
    let (mut m, mut camp) = setup(1);
    allow(&mut camp);
    for n in 0..8 {
        stock(&mut m, &format!("test:in{n}"), 1);
        let step = direct_step(&format!("test:out{n}"), &format!("test:in{n}"));
        assert!(camp.start_direct_craft(&m, vec![step]));
    }
    assert!(camp.request_craft_job(&m, "test:gear", 1, Requester::Build).is_ok());
    assert!(camp.start_direct_craft(&m, vec![direct_step("test:frame", "test:ore")]));
    stock(&mut m, "test:wire_raw", 1);
    camp.request_craft_job(&m, "test:wire", 1, Requester::Player(1)).unwrap();
    assert!(camp.craft_jobs.iter().all(|j| !j.direct()));
}
