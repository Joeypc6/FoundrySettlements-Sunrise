//! #706: planning spread over ticks, the late answer to a player, and planning again only on change.

use std::time::Duration;

use super::*;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::plan::{Machine, Producers, Searching, Slice, Stack, clock, test_clock};
use crate::core::recipes::planning::{ANSWER_TICKS, IDLE_TICKS, Planner};
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const TABLE: Pos = [-5, 64, -5];
const COBBLE: &str = "minecraft:cobblestone";
const SLAB: &str = "test:slab";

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

fn slab() -> (Mock, Camp) {
    setup(vec![recipe(SLAB, &[(COBBLE, 3)], SLAB)])
}

/// A slab order whose first slice does nothing, so its answer comes later.
fn asked_slowly(cobble: u32) -> (Mock, Camp, u32) {
    let (mut m, mut camp) = slab();
    if cobble > 0 {
        stock(&mut m, COBBLE, cobble);
    }
    camp.rt.craft_plans.step_limit = Some(0);
    let id = order(&mut camp, &m, SLAB, 1).unwrap();
    (m, camp, id)
}

fn order(camp: &mut Camp, m: &Mock, item: &str, n: u32) -> Result<u32, CraftError> {
    camp.request_craft_job(m, item, n, Requester::Player(1))
}

fn step(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    m.time += ticks;
    camp.step_craft_planning(m);
}

fn answers(camp: &Camp) -> Vec<(u128, &'static str)> {
    camp.rt
        .craft_answers
        .iter()
        .map(|(who, line)| (*who, line.key))
        .collect()
}

fn quarried(m: &mut Mock, camp: &mut Camp, blocks: i32) {
    for x in 0..blocks {
        block(m, [2 + x, 63, 2], "minecraft:stone");
    }
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [1 + blocks, 63, 2])
        .unwrap();
    stock(m, "minecraft:wooden_pickaxe", 1);
}

#[test]
fn what_can_be_gathered_is_not_counted_in_a_slice_already_used_up() {
    let (mut m, mut camp) = slab();
    quarried(&mut m, &mut camp, 6);
    let mut planner = Planner::new(&camp, &m, SLAB, 1, true, false).unwrap();
    let mut spent = Slice { steps: 0, until: None };
    let before = m.block_searches.get();
    assert!(camp.run_planner(&m, &mut planner, &mut spent).is_none());
    assert_eq!(m.block_searches.get(), before);
    let mut fresh = Slice::UNLIMITED;
    assert!(matches!(camp.run_planner(&m, &mut planner, &mut fresh), Some(Ok(_))));
    assert!(m.block_searches.get() > before);
}

#[test]
fn job_steps_are_not_built_in_a_slice_the_search_used_up() {
    let (mut m, mut camp) = slab();
    stock(&mut m, COBBLE, 3);
    for steps in 1..100 {
        let mut planner = Planner::new(&camp, &m, SLAB, 1, true, false).unwrap();
        let mut slice = Slice { steps, until: None };
        if camp.run_planner(&m, &mut planner, &mut slice).is_some() {
            assert!(slice.steps > 0, "the job steps had no time left");
            return;
        }
        let mut fresh = Slice::UNLIMITED;
        assert!(matches!(camp.run_planner(&m, &mut planner, &mut fresh), Some(Ok(_))));
    }
    panic!("no slice finished the order");
}

#[test]
fn a_search_stops_at_its_step_limit_and_goes_on_next_time() {
    let (m, _) = setup(vec![
        recipe("test:a", &[("test:dead", 1)], "test:out"),
        recipe("test:b", &[("test:mid", 1)], "test:out"),
        recipe("test:mid", &[("test:raw", 1)], "test:mid"),
    ]);
    let registry = m.registry.clone().unwrap();
    let stock = [Stack {
        ingredient: exact("test:raw"),
        amount: 1,
    }];
    let stations = [Machine {
        id: "table".into(),
        kind: BlockId("minecraft:crafting_table".into()),
    }];
    let target = Ingredient::Item {
        id: "test:out".into(),
        metadata: Metadata::IdOnly,
    };
    let mut search = Searching::new(&registry, 1, target, 1, &stock, &[], &stations, None).unwrap();
    let mut producers = Producers::default();
    let mut one_step = || {
        let mut slice = Slice {
            steps: 1,
            until: None,
        };
        search.run(&registry, &stations, &mut producers, &mut slice)
    };
    assert!(
        one_step().is_none(),
        "the first way fails and the slice is over"
    );
    let plan = one_step().expect("the second way ends it").unwrap();
    assert_eq!(plan.steps.len(), 2);
}

#[test]
fn an_order_not_done_in_its_first_slice_is_answered_later() {
    let (mut m, mut camp, id) = asked_slowly(3);
    assert!(camp.craft_jobs[0].working);
    assert!(camp.craft_jobs[0].held.is_empty());
    assert_eq!(
        camp.stock(&m, COBBLE),
        3,
        "nothing is reserved while working out"
    );
    assert_eq!(order(&mut camp, &m, SLAB, 1), Err(CraftError::Open));
    camp.rt.craft_plans.step_limit = None;
    step(&mut camp, &mut m, 1);
    assert_eq!(camp.craft_jobs[0].id, id);
    assert!(!camp.craft_jobs[0].working && !camp.craft_jobs[0].steps.is_empty());
    assert_eq!(camp.stock(&m, COBBLE), 0);
    assert_eq!(
        answers(&camp),
        [(1, "message.foundry_settlements.craft_job_started")]
    );
}

#[test]
fn a_late_refusal_names_what_is_missing_and_drops_the_order() {
    let (mut m, mut camp, _) = asked_slowly(0);
    camp.rt.craft_plans.step_limit = None;
    step(&mut camp, &mut m, 1);
    assert!(camp.craft_jobs.is_empty());
    assert_eq!(
        answers(&camp),
        [(1, "message.foundry_settlements.craft_job_missing")]
    );
    let said = format!("{:?}", camp.rt.craft_answers[0].1);
    assert!(said.contains(COBBLE) && said.contains('3'), "{said}");
}

#[test]
fn an_order_cancelled_while_working_out_is_gone_without_an_answer() {
    let (mut m, mut camp, id) = asked_slowly(3);
    assert!(camp.craft_jobs[0].working);
    assert!(camp.cancel_player_craft(id));
    camp.rt.craft_plans.step_limit = None;
    step(&mut camp, &mut m, 1);
    assert!(camp.craft_jobs.is_empty() && answers(&camp).is_empty());
}

#[test]
fn a_reload_while_working_out_searches_again() {
    let (mut m, camp, _) = asked_slowly(3);
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert!(loaded.craft_jobs[0].working);
    loaded.scan(&m);
    step(&mut loaded, &mut m, 1);
    assert!(!loaded.craft_jobs[0].working && !loaded.craft_jobs[0].steps.is_empty());
    assert_eq!(
        answers(&loaded),
        [(1, "message.foundry_settlements.craft_job_started")]
    );
}

#[test]
fn an_order_not_worked_out_in_time_says_so() {
    let (mut m, mut camp, _) = asked_slowly(3);
    // The clock starts when the search first goes on.
    step(&mut camp, &mut m, 1);
    step(&mut camp, &mut m, ANSWER_TICKS - 1);
    assert!(camp.craft_jobs[0].working);
    step(&mut camp, &mut m, 1);
    assert!(camp.craft_jobs.is_empty());
    assert_eq!(
        answers(&camp),
        [(1, "message.foundry_settlements.craft_job_timeout")]
    );
}

#[test]
fn a_refused_order_of_a_player_who_left_stays_and_shows_what_it_lacks() {
    let (mut m, mut camp, _) = asked_slowly(0);
    camp.rt.craft_plans.step_limit = None;
    camp.rt.craft_plans.online = Some(Vec::new());
    step(&mut camp, &mut m, 1);
    let job = &camp.craft_jobs[0];
    assert!(job.stuck && !job.working);
    assert_eq!(job.wants.get(COBBLE), Some(&3));
}

#[test]
fn a_waiting_order_is_not_planned_again_while_nothing_changes() {
    let (mut m, mut camp) = slab();
    quarried(&mut m, &mut camp, 6);
    order(&mut camp, &m, SLAB, 1).unwrap();
    let planned = camp.rt.craft_plans.started;
    for _ in 0..10 {
        step(&mut camp, &mut m, 100);
    }
    assert_eq!(camp.rt.craft_plans.started, planned);
    stock(&mut m, COBBLE, 1);
    step(&mut camp, &mut m, 100);
    assert_eq!(
        camp.rt.craft_plans.started,
        planned + 1,
        "the stock changed"
    );
    step(&mut camp, &mut m, IDLE_TICKS);
    assert_eq!(
        camp.rt.craft_plans.started,
        planned + 2,
        "now and then it looks anyway"
    );
}

#[test]
fn what_can_be_gathered_is_counted_once_in_a_while() {
    let (mut m, mut camp) = slab();
    quarried(&mut m, &mut camp, 6);
    order(&mut camp, &m, SLAB, 1).unwrap();
    stock(&mut m, COBBLE, 1);
    step(&mut camp, &mut m, 100);
    let now = m.time;
    assert!(camp.recently_found(now).is_some());
    assert!(camp.recently_found(now + 100).is_none());
    camp.mining.skip_ores = !camp.mining.skip_ores;
    assert!(
        camp.recently_found(now).is_none(),
        "another rule, another count"
    );
}

#[test]
fn an_order_larger_than_a_stack_or_four_waits_for_the_miners() {
    let (mut m, mut camp) = slab();
    quarried(&mut m, &mut camp, 600);
    order(&mut camp, &m, SLAB, 100).unwrap();
    assert_eq!(camp.craft_jobs[0].wants.get(COBBLE), Some(&300));
}

#[test]
fn a_stuck_order_asks_for_nothing_more() {
    let (mut m, mut camp) = slab();
    quarried(&mut m, &mut camp, 6);
    order(&mut camp, &m, SLAB, 1).unwrap();
    assert!(camp.order_wants(|item| item == COBBLE));
    camp.craft_jobs[0].stuck = true;
    assert!(!camp.order_wants(|item| item == COBBLE));
}

#[test]
fn a_cold_furnace_or_one_nobody_unloads_is_not_waited_for() {
    let raw = "minecraft:raw_iron";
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
    m.containers
        .insert(furnace, [(raw.to_owned(), 8)].into_iter().collect());
    camp.scan(&m);
    camp.colonists[0].priorities.set(Work::Smith, 1);
    let lacking = Err(CraftError::Missing(vec![(ingot.into(), 3)]));
    assert_eq!(order(&mut camp, &m, "test:plate", 1), lacking, "no fuel");
    add(m.containers.get_mut(&furnace).unwrap(), "minecraft:coal", 1);
    camp.colonists[0].priorities.set(Work::Smith, 0);
    assert_eq!(
        order(&mut camp, &m, "test:plate", 1),
        lacking,
        "nobody unloads"
    );
    camp.colonists[0].priorities.set(Work::Smith, 1);
    order(&mut camp, &m, "test:plate", 1).unwrap();
    assert_eq!(camp.craft_jobs[0].wants.get(ingot), Some(&3));
}

#[test]
fn a_beetroot_farm_is_something_an_order_can_wait_for() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:soup",
        &[("minecraft:beetroot", 2)],
        "test:soup",
    )]);
    camp.colonists[0].priorities.set(Work::Farm, 1);
    for x in 2..4 {
        block(&mut m, [x, 63, 8], "minecraft:farmland");
        block(&mut m, [x, 64, 8], "minecraft:beetroots");
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, 8], [3, 63, 8])
        .unwrap();
    order(&mut camp, &m, "test:soup", 1).unwrap();
    assert_eq!(camp.craft_jobs[0].wants.get("minecraft:beetroot"), Some(&2));
}

#[test]
fn an_ore_no_pickaxe_of_the_colonys_takes_is_not_counted() {
    let (mut m, mut camp) = setup(vec![recipe(
        "test:gem",
        &[("minecraft:diamond", 1)],
        "test:gem",
    )]);
    block(&mut m, [2, 63, 2], "minecraft:diamond_ore");
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [2, 63, 2])
        .unwrap();
    camp.mining.skip_ores = false;
    stock(&mut m, "minecraft:wooden_pickaxe", 1);
    assert_eq!(
        order(&mut camp, &m, "test:gem", 1),
        Err(CraftError::Missing(vec![("minecraft:diamond".into(), 1)]))
    );
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    order(&mut camp, &m, "test:gem", 1).unwrap();
}

#[test]
fn a_second_slow_order_gets_its_own_time() {
    let (mut m, mut camp) = setup(vec![
        recipe(SLAB, &[(COBBLE, 3)], SLAB),
        recipe("test:wall", &[(COBBLE, 1)], "test:wall"),
    ]);
    stock(&mut m, COBBLE, 4);
    camp.rt.craft_plans.step_limit = Some(0);
    order(&mut camp, &m, SLAB, 1).unwrap();
    order(&mut camp, &m, "test:wall", 1).unwrap();
    for _ in 0..ANSWER_TICKS - 2 {
        step(&mut camp, &mut m, 1);
    }
    camp.rt.craft_plans.step_limit = None;
    for _ in 0..3 {
        step(&mut camp, &mut m, 1);
    }
    assert_eq!(
        answers(&camp),
        [(1, "message.foundry_settlements.craft_job_started"); 2]
    );
}

#[test]
fn an_order_already_known_to_be_impossible_is_not_called_too_slow() {
    let (mut m, mut camp, _) = asked_slowly(0);
    // The stock and the gatherables are tried; naming what is missing gets no step.
    camp.rt.craft_plans.step_limit = Some(1);
    step(&mut camp, &mut m, 1);
    camp.rt.craft_plans.step_limit = Some(0);
    step(&mut camp, &mut m, ANSWER_TICKS);
    assert_eq!(
        answers(&camp),
        [(1, "message.foundry_settlements.craft_job_impossible")]
    );
}

#[test]
fn a_slice_ends_when_its_time_is_up() {
    let (m, _) = setup(vec![
        recipe("test:a", &[("test:dead", 1)], "test:out"),
        recipe("test:b", &[("test:raw", 1)], "test:out"),
    ]);
    let registry = m.registry.clone().unwrap();
    let stock = [Stack {
        ingredient: exact("test:raw"),
        amount: 1,
    }];
    let stations = [Machine {
        id: "table".into(),
        kind: BlockId("minecraft:crafting_table".into()),
    }];
    let target = Ingredient::Item {
        id: "test:out".into(),
        metadata: Metadata::IdOnly,
    };
    let mut search = Searching::new(&registry, 1, target, 1, &stock, &[], &stations, None).unwrap();
    test_clock::set_step(Duration::from_millis(1));
    let mut slice = Slice {
        steps: usize::MAX,
        until: clock().checked_add(Duration::from_millis(1)),
    };
    let done = search.run(&registry, &stations, &mut Producers::default(), &mut slice);
    test_clock::set_step(Duration::ZERO);
    assert!(done.is_none());
}

#[test]
fn colonies_planning_at_once_share_one_slice() {
    let (_, mut camp) = slab();
    let alone = camp.craft_slice().steps;
    camp.rt.craft_plans.share = 4;
    assert_eq!(camp.craft_slice().steps, alone / 4);
}

#[test]
fn an_order_worked_out_later_uses_the_count_taken_a_moment_ago() {
    let (mut m, mut camp) = setup(vec![
        recipe(SLAB, &[(COBBLE, 3)], SLAB),
        recipe("test:wall", &[(COBBLE, 1)], "test:wall"),
    ]);
    quarried(&mut m, &mut camp, 6);
    camp.rt.craft_plans.step_limit = Some(0);
    order(&mut camp, &m, SLAB, 1).unwrap();
    order(&mut camp, &m, "test:wall", 1).unwrap();
    // As after a reload: both searches start over, one a tick.
    camp.rt.craft_plans = Default::default();
    step(&mut camp, &mut m, 1);
    for x in 0..6 {
        m.blocks.remove(&[2 + x, 63, 2]);
    }
    step(&mut camp, &mut m, 1);
    assert_eq!(camp.craft_jobs[1].wants.get(COBBLE), Some(&1));
}

#[test]
fn counting_stops_checking_cells_once_a_drop_has_enough() {
    let reads = |rows: i32| {
        let (m, mut camp) = slab();
        camp.add_zone(ZoneKind::Mine, [2, 63, 2], [65, 63, 1 + rows])
            .unwrap();
        m.block_reads.set(0);
        // A big order still counts on every cell.
        assert_eq!(
            camp.can_gather(&m).get("minecraft:dirt"),
            Some(&(64 * rows as u32))
        );
        m.block_reads.get()
    };
    // Twice the cells cost the look for them, not the check of whether they may be dug.
    assert!(reads(64) - reads(32) <= 2 * 2_048);
}
