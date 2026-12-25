use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::craft_permission::{Answer, Candidate, Station};
use crate::core::colonist_requests::{def::{craft_kind, Registry}, run::{self, RequestError}};
use crate::core::jobs::{Detail, Job};
use crate::core::recipes::jobs::StepKind;
use crate::core::power_machines::{smelt_recipe, ConsumerKind, ConsumerState, ELECTRIC_FURNACE_SMELT_TICKS};
use crate::core::screens::{self, Click, Live, Screen};

fn flat_floor(m: &mut Mock, min: Pos, max: Pos) {
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            m.blocks.insert([x, min[1] - 1, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

const STAIRS: &str = "minecraft:oak_stairs";
const LOG: &str = "minecraft:oak_log";
const PLANKS: &str = "minecraft:oak_planks";

fn cand(inputs: &[(&str, u32)], output: &str, count: u32, station: Station) -> Candidate {
    Candidate { recipe: Recipe { inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(), output: output.to_owned(), count, execution: None }, station }
}

#[test]
fn saved_craft_recipe_without_execution_metadata_still_loads() {
    let recipe: Recipe = serde_json::from_str(r#"{"inputs":[["minecraft:oak_planks",2]],"output":"minecraft:stick","count":4}"#).unwrap();
    assert_eq!(recipe.inputs, vec![("minecraft:oak_planks".into(), 2)]);
    assert!(recipe.execution.is_none());
    let table: Recipe = serde_json::from_str(
        r#"{"inputs":[["minecraft:oak_planks",6]],"output":"minecraft:oak_stairs","count":4,"execution":{"id":"minecraft:oak_stairs","width":3,"height":3,"slots":["minecraft:oak_planks",null,null,"minecraft:oak_planks","minecraft:oak_planks",null,"minecraft:oak_planks","minecraft:oak_planks","minecraft:oak_planks"]}}"#,
    )
    .unwrap();
    assert!(matches!(table.execution, Some(RecipeExecution::Crafting(_))));
    let cut: Recipe = serde_json::from_str(
        r#"{"inputs":[["minecraft:stone",1]],"output":"minecraft:stone_bricks","count":1,"execution":{"id":"minecraft:stone_bricks_from_stone_stonecutting","input":"minecraft:stone"}}"#,
    )
    .unwrap();
    assert!(matches!(cut.execution, Some(RecipeExecution::Stonecutting(StonecutterRecipe { station: None, .. }))));
}

fn bp(item: &str, n: usize) -> Blueprint {
    let parts = (0..n as i32).map(|x| Part { at: [x, 0, 0], block: item.into(), item: item.into(), facing: None, props: Vec::new() }).collect();
    Blueprint { name: "wall".into(), parts, style: None, graves: Vec::new(), volume: None }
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
    m.making = vec![cand(&[(LOG, 1)], PLANKS, 4, Station::Hand), cand(&[(PLANKS, 6)], STAIRS, 4, Station::Table)];
    let id = camp.place_order(bp(STAIRS, 12), [4, 64, 4], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.asks.signals.clear();
    camp.rt.tables = if table { vec![[8, 64, 8]] } else { Vec::new() };
    (m, camp, id)
}

/// One planning pass of the builder crafts: work nobody took is planned afresh, then put on the board.
fn plan(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    camp.drop_idle_direct(|_| true);
    camp.hold_craft_stock(m);
    let mut board = Vec::new();
    camp.plan_permitted_crafts(m);
    camp.plan_direct_crafts(m, &mut board);
    board
}

fn direct(camp: &Camp, job: &Job) -> Option<(Recipe, u32)> {
    let Detail::CraftStep { job, step, .. } = &job.detail else { return None };
    let held = camp.craft_jobs.iter().find(|j| j.id == *job)?;
    match &held.steps[*step as usize].kind {
        StepKind::Direct { recipe, times, .. } => Some((recipe.clone(), *times)),
        _ => None,
    }
}

fn crafts(camp: &Camp, board: &[Job]) -> Vec<(String, u32)> {
    board.iter().filter_map(|j| direct(camp, j)).map(|(recipe, times)| (recipe.output, times)).collect()
}

#[test]
fn an_unasked_item_asks_once_and_crafts_nothing() {
    let (m, mut camp, id) = setup(&[(LOG, 5)], true);
    assert_eq!(camp.order_missing(id), &[(STAIRS.to_owned(), 12)]);
    assert!(plan(&mut camp, &m).is_empty());
    let kind = craft_kind(STAIRS);
    let signal = camp.rt.asks.signals.iter().find(|s| s.name == kind).unwrap();
    let ask = signal.craft.clone().unwrap();
    assert_eq!((ask.item.as_str(), ask.count, ask.lacks), (STAIRS, 12, None));
    assert_eq!(ask.from, vec![(LOG.to_owned(), 5)]);
    let mut reg = Registry::shipped();
    reg.add_craft_item(STAIRS).unwrap();
    let request = run::fire(&mut camp, &reg, &kind, 10).unwrap();
    let open = camp.asks.open.iter().find(|r| r.id == request).unwrap();
    assert_eq!(open.kind, kind);
    assert_eq!(open.craft.as_ref(), Some(&ask));
    assert_eq!(run::fire(&mut camp, &reg, &kind, 11), Err(RequestError::AlreadyOpen));
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.asks.open.len(), 1, "one request per item type");
}

#[test]
fn an_allowed_item_is_crafted_step_by_step_from_stock() {
    let (mut m, mut camp, _) = setup(&[(LOG, 5)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&camp, &board), vec![(PLANKS.to_owned(), 5)]);
    assert!(matches!(board[0].key, JobKey::Prepare { .. }));
    assert!(camp.rt.asks.signals.is_empty());
    m.containers.get_mut(&STOCK).unwrap().clear();
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 18);
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&camp, &board), vec![(STAIRS.to_owned(), 3)]);
    assert!(matches!(board[0].key, JobKey::Make { .. }));
    assert_eq!(board[0].at, [8, 64, 8]);
}

#[test]
fn permitted_craft_candidates_refresh_between_planning_passes() {
    let (mut m, mut camp, _) = setup(&[(PLANKS, 18)], true);
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    let first = plan(&mut camp, &m);
    let (recipe, _) = direct(&camp, &first[0]).expect("a craft order");
    assert_eq!(recipe.inputs, vec![(PLANKS.to_owned(), 6)]);

    m.making = vec![cand(&[("minecraft:stone", 1)], STAIRS, 4, Station::Table)];
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:stone", 3);
    let refreshed = plan(&mut camp, &m);
    let (recipe, _) = direct(&camp, &refreshed[0]).expect("a refreshed craft order");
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
    assert!(!run::eligible(&camp, &reg, 12).iter().any(|def| def.id == kind), "a refusal prevents a second ask");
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
    assert!(camp.rt.asks.signals.iter().any(|s| s.name == kind), "the planner can ask again after revocation");
}

#[test]
fn a_missing_station_is_named_in_the_ask_and_nothing_is_crafted() {
    let (m, mut camp, _) = setup(&[(LOG, 5)], false);
    assert!(plan(&mut camp, &m).is_empty());
    assert_eq!(camp.rt.asks.signals.iter().find(|s| s.name == craft_kind(STAIRS)).unwrap().craft.as_ref().unwrap().lacks, Some(Station::Table));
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
    let first = camp.place_order(bp(PLANKS, 20), [10, 64, 12], 0, None, &[], None).unwrap();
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
    assert!(!camp.rt.asks.signals.iter().any(|s| s.name == craft_kind(STAIRS)), "no craft ask while the logs are kept");
    camp.crafting.set_keep(LOG, 0);
    assert!(plan(&mut camp, &m).is_empty());
    assert!(camp.rt.asks.signals.iter().any(|s| s.name == craft_kind(STAIRS)));
}

#[test]
fn the_window_click_changes_only_listed_items_and_needs_manage_bills() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let flip = Click::CraftAnswer { item: STAIRS.into(), answer: Some(Answer::Refused) };
    assert_eq!(screens::click_needs(&flip), Some(crate::core::permissions::Action::ManageBills));
    screens::apply(&mut camp, Screen::CraftPermissions, &flip, false);
    assert_eq!(camp.crafting.answer(STAIRS), Some(Answer::Refused));
    screens::apply(&mut camp, Screen::CraftPermissions, &Click::CraftAnswer { item: "minecraft:tnt".into(), answer: Some(Answer::Allowed) }, false);
    assert_eq!(camp.crafting.answer("minecraft:tnt"), None, "a forged item is ignored");
    screens::apply(&mut camp, Screen::CraftPermissions, &Click::CraftAnswer { item: STAIRS.into(), answer: None }, false);
    assert_eq!(camp.crafting.answer(STAIRS), None);
}

#[test]
fn the_list_shows_each_answer_with_a_switch_and_a_revoke() {
    let (_, mut camp, _) = setup(&[], true);
    camp.crafting.set(STAIRS, Answer::Allowed);
    let (_, t) = crate::core::ui::build::view(&camp, Screen::CraftPermissions, camp.owner, &Live::default(), 0).unwrap();
    assert!(t.rows.contains(&Click::CraftAnswer { item: STAIRS.into(), answer: Some(Answer::Refused) }));
    assert!(t.rows.contains(&Click::CraftAnswer { item: STAIRS.into(), answer: None }));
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
    let _id = camp.place_order(bp(BRICKS, 4), [4, 64, 4], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.asks.signals.clear();

    assert!(plan(&mut camp, &m).is_empty());
    let kind = craft_kind(BRICKS);
    assert_eq!(camp.rt.asks.signals.iter().find(|s| s.name == kind).unwrap().craft.as_ref().unwrap().lacks, Some(Station::Stonecutter));

    camp.answer_craft(BRICKS, Some(Answer::Allowed));
    assert!(plan(&mut camp, &m).is_empty(), "waits until a real stonecutter exists");

    let cutter = [7, 64, 9];
    m.blocks.insert(cutter, BlockView::Block { id: "minecraft:stonecutter".into(), mature: false });
    // A search that found nothing is remembered for a while.
    camp.rt.last_tick = camp.rt.last_tick.map(|t| t + crate::core::craft_orders::STATION_RESCAN_TICKS);
    let board = plan(&mut camp, &m);
    assert_eq!(crafts(&camp, &board), vec![(BRICKS.to_owned(), 4)]);
    assert!(matches!(board[0].key, JobKey::Make { .. }));
    assert_eq!(board[0].at, cutter);
    let (recipe, _) = direct(&camp, &board[0]).expect("a stonecutter craft job");
    assert!(matches!(
        &recipe.execution,
        Some(RecipeExecution::Stonecutting(StonecutterRecipe { station: Some(pos), .. })) if *pos == cutter
    ));

    camp.crafting.set_keep(STONE, 4);
    assert!(plan(&mut camp, &m).is_empty(), "kept stock is never used for stonecutting");
    camp.crafting.set_keep(STONE, 0);

    m.blocks.remove(&cutter);
    assert!(plan(&mut camp, &m).is_empty(), "stops planning once stonecutter is removed");
}

#[test]
fn a_cheaper_recipe_at_a_missing_station_does_not_block_one_the_colony_can_work() {
    for missing in [Station::Stonecutter, Station::Furnace] {
        let (mut m, mut camp, id) = setup(&[(PLANKS, 18), ("minecraft:stone", 3)], true);
        m.making.push(cand(&[("minecraft:stone", 1)], STAIRS, 4, missing));
        assert_eq!(camp.order_missing(id), &[(STAIRS.to_owned(), 12)]);
        assert!(plan(&mut camp, &m).is_empty());
        let ask = camp.rt.asks.signals.iter().find(|s| s.name == craft_kind(STAIRS)).unwrap().craft.clone().unwrap();
        assert_eq!((ask.lacks, ask.from), (None, vec![(PLANKS.to_owned(), 18)]));
        camp.answer_craft(STAIRS, Some(Answer::Allowed));
        let board = plan(&mut camp, &m);
        assert_eq!(crafts(&camp, &board), vec![(STAIRS.to_owned(), 3)]);
    }
}

/// The engine's furnace step over a mock container, with the core's power and recipe code.
fn run_machine(machine: &mut ConsumerState, m: &mut Mock, at: Pos, ticks: u32, powered: bool) {
    for _ in 0..ticks {
        machine.stored_eu = if powered { machine.capacity_eu() } else { 0 };
        let inside = m.containers.get_mut(&at).unwrap();
        let found = inside.keys().find_map(|i| smelt_recipe(i).map(|out| (i.clone(), out)));
        if !machine.advance_smelt(found.is_some(), 100) {
            continue;
        }
        let (input, out) = found.unwrap();
        *inside.get_mut(&input).unwrap() -= 1;
        inside.retain(|_, n| *n > 0);
        add(inside, out, 1);
    }
}

#[test]
fn a_powered_electric_furnace_takes_over_a_craft_and_survives_an_outage() {
    use crate::core::jobs::Action;
    use crate::core::power_machines::ELECTRIC_FURNACE;
    const SAND: &str = "minecraft:sand";
    const GLASS: &str = "minecraft:glass";
    const MACHINE: Pos = [9, 64, 8];
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), SAND, 12);
    m.making = vec![cand(&[(SAND, 1)], GLASS, 1, Station::Furnace)];
    camp.place_order(bp(GLASS, 12), [4, 64, 4], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    camp.research.grant("Metallurgy");
    camp.answer_craft(GLASS, Some(Answer::Allowed));
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.smelters = vec![MACHINE];
    m.blocks.insert(MACHINE, BlockView::Block { id: ELECTRIC_FURNACE.into(), mature: false });
    m.containers.insert(MACHINE, Counts::new());

    // Without power the colonist does the work by hand.
    let job = plan(&mut camp, &m).remove(0);
    let task = camp.stage_job(0, &job, &m, 0).unwrap();
    assert_eq!(task.stages.iter().filter(|s| matches!(s.action, Action::Craft { .. })).count(), 8);
    camp.colonists[0].task = Some(task);
    camp.abort(0);

    // Powered: take the input, hand it to the machine, done.
    camp.rt.powered_furnaces = vec![MACHINE];
    let job = plan(&mut camp, &m).remove(0);
    assert_eq!(job.at, MACHINE);
    let task = camp.stage_job(0, &job, &m, 0).unwrap();
    assert!(!task.stages.iter().any(|s| matches!(s.action, Action::Craft { .. })));
    assert!(matches!(&task.stages[task.stages.len() - 2].action, Action::Put { to: MACHINE, item, count: 8, .. } if item == SAND));
    assert_eq!(task.reserved, vec![(STOCK, SAND.to_owned(), 8)]);

    // The handoff happens, and priorities alone pick the worker's next job.
    let id = camp.colonists[0].id;
    for stage in &task.stages {
        match &stage.action {
            Action::Take { from, face, item, count, .. } => assert_eq!(m.take(id, *from, *face, item, *count), Ok(*count)),
            Action::Put { to, face, item, count } => assert_eq!(m.put(id, *to, *face, item, *count), Ok(*count)),
            Action::CraftDone { job, step } => camp.finish_craft_step(*job, *step),
            _ => {}
        }
    }
    let at = [3, 64, 3];
    camp.rt.board = vec![
        Job { key: JobKey::Dig { pos: at }, at, urgent: false, detail: Detail::Dig { tool: ToolKind::Pickaxe, ticks: 20 } },
        Job { key: JobKey::Tidy { pos: at }, at, urgent: false, detail: Detail::Tidy { block: "minecraft:dirt".into(), rank: 0 } },
    ];
    camp.colonists[0].priorities.set(Work::Mine, 3);
    camp.colonists[0].priorities.set(Work::Clean, 1);
    assert!(matches!(camp.choose(0, &m).map(|j| j.key), Some(JobKey::Tidy { .. })));
    camp.colonists[0].priorities.set(Work::Clean, 4);
    assert!(matches!(camp.choose(0, &m).map(|j| j.key), Some(JobKey::Dig { .. })));

    // The machine's own processing, cut off after three items.
    let mut machine = ConsumerState::new(ConsumerKind::ElectricFurnace);
    run_machine(&mut machine, &mut m, MACHINE, 3 * ELECTRIC_FURNACE_SMELT_TICKS + 1, true);
    assert_eq!(m.containers[&MACHINE], Counts::from([(SAND.into(), 5), (GLASS.into(), 3)]));
    camp.rt.powered_furnaces.clear();
    run_machine(&mut machine, &mut m, MACHINE, ELECTRIC_FURNACE_SMELT_TICKS, false);
    assert_eq!(m.containers[&MACHINE][GLASS], 3);
    let mut board = plan(&mut camp, &m);
    camp.plan_professions(&m, &mut board);
    assert!(crafts(&camp, &board).is_empty());
    assert!(!board.iter().any(|j| matches!(j.detail, Detail::SmeltUnload { .. })));

    // A full machine is emptied even with input left, so it cannot stall.
    m.full.push(MACHINE);
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(board.iter().any(|j| matches!(&j.detail, Detail::SmeltUnload { output, count: 3 } if output == GLASS)));
    m.full.clear();

    // Power returns: the batch finishes and is collected once.
    run_machine(&mut machine, &mut m, MACHINE, 5 * ELECTRIC_FURNACE_SMELT_TICKS, true);
    assert_eq!(m.containers[&MACHINE], Counts::from([(GLASS.into(), 8)]));
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(crafts(&camp, &board).is_empty());
    let unloads: Vec<_> = board.iter().filter(|j| matches!(&j.detail, Detail::SmeltUnload { output, count: 8 } if output == GLASS)).collect();
    assert_eq!(unloads.len(), 1);
}

#[test]
fn a_build_chain_saved_between_its_steps_is_finished_after_loading() {
    let (mut m, mut camp, _) = setup(&[(LOG, 5)], true);
    m.blocks.insert([8, 64, 8], BlockView::Block { id: "minecraft:crafting_table".into(), mature: false });
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    assert!(run(&mut camp, &mut m, 3000, |c, _| c.craft_jobs.iter().any(|j| j.steps.iter().any(|s| s.done))));
    let saved = serde_json::to_string(&camp).unwrap();
    let mut loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.craft_jobs, camp.craft_jobs);
    assert!(run(&mut loaded, &mut m, 6000, |c, m| c.craft_jobs.is_empty() && total(m, STAIRS) == 12));
    assert_eq!(total(&m, LOG) + total(&m, PLANKS), 2);
}

#[test]
fn two_colonists_on_two_builder_crafts_take_only_their_own_materials() {
    const SLAB: &str = "minecraft:oak_slab";
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    for c in &mut camp.colonists {
        c.priorities.set(Work::Build, 1);
    }
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 4);
    m.making = vec![cand(&[(PLANKS, 1)], STAIRS, 1, Station::Hand), cand(&[(PLANKS, 1)], SLAB, 1, Station::Hand)];
    let parts = [STAIRS, STAIRS, SLAB, SLAB]
        .into_iter()
        .enumerate()
        .map(|(x, block)| Part { at: [x as i32, 0, 0], block: block.into(), item: block.into(), facing: None, props: Vec::new() })
        .collect();
    let wall = Blueprint { name: "wall".into(), parts, style: None, graves: Vec::new(), volume: None };
    camp.place_order(wall, [4, 64, 4], 0, None, &[], None).unwrap();
    camp.answer_craft(STAIRS, Some(Answer::Allowed));
    camp.answer_craft(SLAB, Some(Answer::Allowed));
    assert!(run(&mut camp, &mut m, 6000, |c, m| c.craft_jobs.is_empty()
        && total(m, STAIRS) == 2
        && total(m, SLAB) == 2));
    assert_eq!(total(&m, PLANKS), 0);
}
