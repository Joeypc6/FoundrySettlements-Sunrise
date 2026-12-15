use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::placement::block_blueprint;
use crate::core::preview;
use crate::core::screens::{Live, Screen};
use crate::core::ui::build;
use crate::core::ui::compose::{Cmd, Env, compose};
use crate::core::ui::paper::Row;
use crate::core::ui::paper_tests::english;
use crate::core::ui::view::Body;

#[test]
fn patient_meals_use_authorized_storage_and_prefer_stockpiles() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:bread".to_owned(), 1)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    camp.rt.stockpiles = vec![STOCK];
    assert_eq!(camp.patient_meal(&m, None, chest, 0).unwrap().0, Some(chest));
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 1);
    assert_eq!(camp.patient_meal(&m, None, chest, 0).unwrap().0, Some(STOCK));
    camp.colony_chests.toggle_keep_out(chest);
    m.containers.get_mut(&STOCK).unwrap().clear();
    assert!(camp.patient_meal(&m, None, chest, 0).is_none());
}

#[test]
fn queued_patient_meal_rechecks_storage_access() {
    for change in 0..4 {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        let chest = [2, 64, 2];
        let item = "minecraft:bread";
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [(item.to_owned(), 1)].into_iter().collect());
        camp.colony_chests.known.insert(chest);
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        let patient = camp.colonists[1].id.0;
        camp.stage_feeding(&m, 0, patient, &mut stages, &mut reserved).unwrap();
        camp.reserve(chest, item, 1);
        camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::FeedPatient { patient }), stages, reserved, 0));
        match change {
            0 => { camp.colony_chests.kept_out.insert(chest); }
            1 => m.foreign_storage.push(chest),
            2 => camp.rt.stations.push(chest),
            _ => { m.blocks.insert(chest, BlockView::Block { id: "minecraft:furnace".into(), mature: false }); }
        }
        camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
        assert_eq!(m.containers[&chest][item], 1);
        assert!(!camp.rt.reserved.contains_key(&(chest, item.to_owned())));
    }
}

#[test]
fn hunting_counts_food_in_permitted_colony_storage() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:bread".to_owned(), 32)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    camp.rt.wild.push(creature(1, "minecraft:pig", [4.5, 64.0, 4.5], false));
    let mut board = Vec::new();
    camp.plan_chores(&m, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Hunt { .. })));
    camp.colony_chests.toggle_keep_out(chest);
    board.clear();
    camp.plan_chores(&m, &mut board);
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Hunt { .. })));
}

#[test]
fn hunters_take_marked_wild_animals_even_with_food_in_store() {
    use crate::core::animals::{HerdAnimal, Marks, handle_of};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:bread".to_owned(), 64)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    camp.rt.animal_rules.animals = true;
    camp.rt.wild.push(creature(handle_of(5), "minecraft:pig", [4.5, 64.0, 4.5], false));
    camp.rt.wild.push(creature(handle_of(6), "minecraft:pig", [5.5, 64.0, 4.5], false));
    camp.herd.push(HerdAnimal { uuid: 6, marks: Marks { slaughter: true, ..Default::default() }, ..Default::default() });
    let mut board = Vec::new();
    camp.plan_chores(&m, &mut board);
    let hunts: Vec<_> = board.iter().filter_map(|j| match j.key { JobKey::Hunt { target } => Some(target), _ => None }).collect();
    assert_eq!(hunts, [handle_of(6)]);
    board.clear();
    crate::core::animals::pens::plan(&camp, &m, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Slaughter { .. })));
    camp.rt.animal_rules.animals = false;
    board.clear();
    camp.plan_chores(&m, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Hunt { .. })));
}

#[test]
fn eating_uses_authorized_colony_storage_and_prefers_stockpiles() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:bread".to_owned(), 2)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    camp.rt.stockpiles = vec![STOCK];
    assert_eq!(camp.plan_eat(0, &m, 0).unwrap().stages.front().unwrap().at, chest);
    camp.unreserve(chest, "minecraft:bread", 1);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 1);
    assert_eq!(camp.plan_eat(0, &m, 0).unwrap().stages.front().unwrap().at, STOCK);
}

#[test]
fn eating_rejects_private_foreign_and_station_storage() {
    for excluded in 0..4 {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let chest = [2, 64, 2];
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [("minecraft:bread".to_owned(), 1)].into_iter().collect());
        camp.colony_chests.known.insert(chest);
        match excluded {
            0 => { camp.colony_chests.kept_out.insert(chest); }
            1 => m.foreign_storage.push(chest),
            _ => {
                camp.rt.stations.push(chest);
                if excluded == 3 { camp.rt.stockpiles.push(chest); }
            }
        }
        assert!(camp.plan_eat(0, &m, 0).is_none());
    }
}

#[test]
fn queued_food_take_rechecks_station_and_access() {
    for excluded in 0..3 {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let chest = [2, 64, 2];
        let item = "minecraft:bread";
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [(item.to_owned(), 1)].into_iter().collect());
        camp.colony_chests.known.insert(chest);
        camp.colonists[0].task = Some(camp.plan_eat(0, &m, 0).unwrap());
        match excluded {
            0 => { camp.colony_chests.kept_out.insert(chest); }
            1 => m.foreign_storage.push(chest),
            _ => camp.rt.stations.push(chest),
        }
        camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
        assert_eq!(m.containers[&chest][item], 1);
        assert!(!camp.rt.reserved.contains_key(&(chest, item.to_owned())));
    }
}

fn planks_bp(n: usize) -> Blueprint {
    let parts = (0..n as i32)
        .map(|x| Part {
            at: [x, 0, 0],
            block: "minecraft:oak_planks".into(),
            item: "minecraft:oak_planks".into(),
            facing: None,
            props: Vec::new(),
        })
        .collect();
    Blueprint { name: "plank_wall".into(), parts, style: None, graves: Vec::new(), volume: None }
}

fn flat_floor(m: &mut Mock, min: Pos, max: Pos) {
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            m.blocks.insert([x, min[1] - 1, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

fn run_ticks(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    for _ in 0..ticks {
        camp.tick(m);
        m.advance();
    }
}

fn render_en(t: &crate::core::ui::view::Txt) -> String {
    let tr = english();
    t.render(&tr)
}

fn render_hall_en(t: &crate::core::hall::Txt) -> String {
    let tr = english();
    t.render(&tr)
}

#[test]
fn builder_fetches_planks_from_a_plain_colony_chest() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    let chest = [5, 64, 5];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:oak_planks".to_owned(), 1)].into_iter().collect());
    let claim = crate::core::claims::Claim::of(&camp);
    camp.rt.colony_chest_scan.refresh(&mut camp.colony_chests, &claim, &m, 0);
    camp.colony_chests.known.insert(chest);
    let id = camp.place_order(planks_bp(1), [8, 64, 8], 0, None, &[], None).unwrap();
    run_ticks(&mut camp, &mut m, 500);
    assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done);
    assert_eq!(m.block([8, 64, 8]).id(), Some("minecraft:oak_planks"));
}

#[test]
fn ordinary_chest_meals_do_not_satisfy_stockpile_cooking_target() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let chest = [2, 64, 2];
    let smoker = [3, 64, 3];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:bread".to_owned(), camp.meal_target)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
    m.containers.insert(smoker, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:beef", 2);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 2);
    camp.plan(&m);
    assert_eq!(camp.stock(&m, "minecraft:bread"), 0);
    assert_eq!(camp.stock_for_order(&m, "minecraft:bread", None), camp.meal_target);
    assert!(camp.rt.board.iter().any(|job| matches!(job.key, JobKey::CookLoad { station } if station == smoker)));
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", camp.meal_target);
    camp.plan(&m);
    assert!(!camp.rt.board.iter().any(|job| matches!(job.key, JobKey::CookLoad { station } if station == smoker)));
}

#[test]
fn stock_count_excludes_kept_out_stockpile_storage() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    m.blocks.insert(STOCK, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 3);
    camp.plan(&m);
    assert_eq!(camp.stock(&m, "minecraft:bread"), 3);
    camp.colony_chests.toggle_keep_out(STOCK);
    assert_eq!(camp.stock(&m, "minecraft:bread"), 0);
    assert_eq!(camp.stock_for_order(&m, "minecraft:bread", None), 0);
}

#[test]
fn ordinary_colony_chest_is_not_a_stockpile_destination() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    camp.zones.retain(|z| z.kind != ZoneKind::Stockpile);
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [("minecraft:oak_planks".to_owned(), 1)].into_iter().collect());
    camp.colony_chests.known.insert(chest);
    m.loose.push(Loose { handle: 201, item: "minecraft:oak_log".into(), count: 1, pos: [2.5, 64.0, 2.5] });
    camp.plan(&m);
    assert!(camp.supply_containers(&m).contains(&chest));
    assert!(!camp.rt.stockpiles.contains(&chest));
    assert_eq!(camp.deposit_dest("minecraft:oak_log", chest, &[]), None);
    assert!(!camp.rt.board.iter().any(|job| matches!(job.key, JobKey::Collect { handle: 201 })));
}

#[test]
fn marked_chest_take_rechecks_access_and_releases_its_reservation() {
    for replace in [false, true] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let chest = [2, 64, 2];
        let item = "minecraft:oak_planks";
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [(item.to_owned(), 1)].into_iter().collect());
        camp.colony_chests.known.insert(chest);
        let mut stage = jobs::Stage::new(chest, jobs::Action::Take { from: chest, face: Face::Up, item: item.into(), count: 1, plain: false });
        stage.colony_chest = true;
        camp.reserve(chest, item, 1);
        camp.colonists[0].task = Some(Task::new(TaskKind::Eat, vec![stage], vec![(chest, item.into(), 1)], 0));
        if replace {
            m.blocks.insert(chest, BlockView::Block { id: "minecraft:furnace".into(), mature: false });
        } else {
            camp.colony_chests.toggle_keep_out(chest);
        }
        camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
        assert_eq!(m.containers[&chest][item], 1);
        assert!(!camp.rt.reserved.contains_key(&(chest, item.to_owned())));
    }
}

#[test]
fn planned_stockpile_take_rechecks_claim_and_keep_out() {
    for change_claim in [false, true] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let chest = [2, 64, 2];
        let item = "minecraft:bread";
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [(item.to_owned(), 1)].into_iter().collect());
        camp.rt.stockpiles = vec![chest];
        let task = camp.plan_eat(0, &m, 0).expect("food is accessible at planning");
        assert!(task.stages.front().unwrap().colony_chest);
        camp.colonists[0].task = Some(task);
        if change_claim { camp.center = [1000, 64, 1000]; } else { camp.colony_chests.toggle_keep_out(chest); }
        camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
        assert_eq!(m.containers[&chest][item], 1);
        assert!(!camp.rt.reserved.contains_key(&(chest, item.to_owned())));
    }
}

#[test]
fn storage_access_updates_both_halves_and_rejects_stale_or_unauthorized_clicks() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let a = [2, 64, 2];
    let b = [3, 64, 2];
    for p in [a, b] { m.blocks.insert(p, BlockView::Block { id: "minecraft:chest".into(), mature: false }); }
    m.storage_pairs.insert(a, vec![a, b]);
    camp.permissions.set_rank(999, crate::core::permissions::Rank::Friend);
    assert!(!camp.toggle_storage_access(&m, 999, a));
    assert!(camp.colony_chests.kept_out.is_empty());
    let owner = camp.owner;
    assert!(camp.toggle_storage_access(&m, owner, a));
    assert!(camp.colony_chests.kept_out.contains(&a) && camp.colony_chests.kept_out.contains(&b));
    m.foreign_storage.push(b);
    assert!(!camp.toggle_storage_access(&m, owner, a));
    assert!(camp.colony_chests.kept_out.contains(&a) && camp.colony_chests.kept_out.contains(&b));
    m.foreign_storage.clear();
    m.blocks.insert(b, BlockView::Air);
    assert!(!camp.toggle_storage_access(&m, owner, a));
    assert!(camp.colony_chests.kept_out.contains(&a) && camp.colony_chests.kept_out.contains(&b));
    m.blocks.insert(b, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    assert!(camp.toggle_storage_access(&m, owner, a));
    assert!(camp.colony_chests.kept_out.is_empty());
}

#[test]
fn warehouse_stockpile_take_is_marked_for_access_recheck() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [2, 64, 2];
    let item = "minecraft:bread";
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(chest, [(item.to_owned(), 1)].into_iter().collect());
    camp.workplaces.push(Workplace { id: 1, work: Work::Haul, tier: 1, origin: chest, rot: 0, station: chest, upgrading: None, style: None, building: "warehouse".into() });
    camp.rt.stockpiles = vec![chest];
    let task = camp.plan_eat(0, &m, 0).expect("warehouse food is accessible");
    assert!(task.stages.front().unwrap().colony_chest);
    camp.colonists[0].task = Some(task);
    camp.colony_chests.toggle_keep_out(chest);
    camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
    assert_eq!(m.containers[&chest][item], 1);
}

#[test]
fn unmarked_machine_take_ignores_chest_keep_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let machine = [2, 64, 2];
    let item = "minecraft:iron_ingot";
    m.blocks.insert(machine, BlockView::Block { id: "minecraft:furnace".into(), mature: false });
    m.containers.insert(machine, [(item.to_owned(), 1)].into_iter().collect());
    camp.colony_chests.toggle_keep_out(machine);
    let stage = jobs::Stage::new(machine, jobs::Action::Take { from: machine, face: Face::Down, item: item.into(), count: 1, plain: false });
    assert!(!stage.colony_chest);
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(jobs::JobKey::MachineUnload { machine: 1 }), vec![stage], vec![], 0));
    camp.run_stage(0, &mut m, [2.5, 64.0, 2.5], 1);
    assert_eq!(m.cargo(camp.colonists[0].id).get(item), Some(&1));
}

#[test]
fn placed_bed_reserves_from_stockpile_and_builder_builds_with_empty_hands() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].traits.clear();
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), "foundry_settlements:single_bed", 1);

    let bp = block_blueprint("foundry_settlements:single_bed", "foundry_settlements:single_bed");
    let origin = [6, 64, 6];
    let id = camp.place_order(bp, origin, 0, None, &[], None).unwrap();

    // First tick scans stockpiles and reserves the bed for the order.
    camp.tick(&mut m);
    assert!(camp.order_missing(id).is_empty(), "bed is in stock");
    assert_eq!(camp.order_reserved(id, "foundry_settlements:single_bed"), 1);
    assert_eq!(camp.stock(&m, "foundry_settlements:single_bed"), 0, "reserved bed is not free stock for other orders");
    assert!(m.cargo(camp.colonists[0].id).is_empty(), "nobody starts carrying items");

    run_ticks(&mut camp, &mut m, 400);
    assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done, "builder fetched bed from stockpile and built it");
    assert_eq!(m.block(origin).id(), Some("foundry_settlements:single_bed"));
    assert_eq!(camp.order_reserved(id, "foundry_settlements:single_bed"), 0, "completed order releases reservations");
}

#[test]
fn waiting_order_reports_missing_in_build_window_work_orders_and_ghost_label_and_resumes_on_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].traits.clear();
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);

    let origin = [4, 64, 4];
    let id = camp.place_order(planks_bp(6), origin, 0, None, &[], None).unwrap();
    run_ticks(&mut camp, &mut m, 60);

    assert!(camp.order_waiting(id));
    assert_eq!(camp.order_missing(id), &[("minecraft:oak_planks".to_owned(), 6)]);

    // 1. Build window shows the waiting order and its shortfall, without truncation.
    let live = Live::default();
    let (category_view, _) = build::view(&camp, Screen::Build(0), camp.owner, &live, 0).unwrap();
    assert!(matches!(category_view.body, Body::BuildPalette(_)));
    let (build_view, _) = build::view(&camp, Screen::Build(crate::core::ui::build_window::PLACED_SLOT), camp.owner, &live, 0).unwrap();
    let Body::Build(ref paper) = build_view.body else { panic!("expected Body::Build") };
    let waiting_row = paper.rows.iter().find_map(|r| match r {
        Row::PlacedOrder { sub, .. } => Some(render_en(sub)),
        _ => None,
    });
    assert!(waiting_row.unwrap().contains("Needs 6 oak planks"));
    let en = english();
    let tr = |key: &str| en(key).or_else(|| (key == "block.minecraft.oak_planks").then(|| "Oak Planks".into()));
    let frame = compose(&build_view, 0, &Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
    for cmd in &frame.cmds {
        if let Cmd::Text { text, .. } = cmd {
            assert!(!text.ends_with("...") && !text.ends_with('…'), "truncated: {text}");
        }
    }

    // 2. Work orders window shows "Needs 6 oak planks".
    let (wo_view, _) = build::view(&camp, Screen::WorkOrders(0), camp.owner, &live, 0).unwrap();
    let Body::Orders(o) = wo_view.body else { panic!("expected Body::Orders") };
    assert_eq!(render_en(&o.rows[0].info), "Needs 6 oak planks");

    // 3. Ghost label shows "Needs 6 oak planks".
    let ghosts = preview::ghosts_near(&camp, [4.5, 64.0, 4.5], |_, _| false, preview::MAX_ORDER_PARTS);
    assert_eq!(ghosts.len(), 1);
    let label = render_hall_en(&ghosts[0].label);
    assert!(label.contains("Needs 6 oak planks"), "ghost label was: {label}");

    // Stock arrives: the waiting order reserves it and resumes automatically without waiting out backoff.
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 6);
    run_ticks(&mut camp, &mut m, 600);
    assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done, "order resumed and finished when stock arrived");
    assert!(!camp.order_waiting(id));
}

#[test]
fn multiple_orders_share_stock_by_priority_then_age() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    flat_floor(&mut m, [0, 64, 0], [30, 64, 30]);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 6);

    let older = camp.place_order(planks_bp(6), [2, 64, 2], 0, None, &[], None).unwrap();
    let newer = camp.place_order(planks_bp(4), [2, 64, 10], 0, None, &[], None).unwrap();

    // Equal priority: older order gets all 6 planks; newer waits for 4.
    camp.tick(&mut m);
    assert_eq!(camp.order_reserved(older, "minecraft:oak_planks"), 6);
    assert!(camp.order_missing(older).is_empty());
    assert_eq!(camp.order_reserved(newer, "minecraft:oak_planks"), 0);
    assert_eq!(camp.order_missing(newer), &[("minecraft:oak_planks".to_owned(), 4)]);

    // Raise newer's priority above older: newer now reserves 4, older gets the remaining 2 and waits for 4.
    camp.set_priority(newer, 5).unwrap();
    camp.rt.last_plan = None;
    camp.tick(&mut m);
    assert_eq!(camp.order_reserved(newer, "minecraft:oak_planks"), 4);
    assert!(camp.order_missing(newer).is_empty());
    assert_eq!(camp.order_reserved(older, "minecraft:oak_planks"), 2);
    assert_eq!(camp.order_missing(older), &[("minecraft:oak_planks".to_owned(), 4)]);
}

#[test]
fn b7_release_order_material_frees_reserved_stock_for_other_orders() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    flat_floor(&mut m, [0, 64, 0], [30, 64, 30]);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 4);

    let first = camp.place_order(planks_bp(4), [2, 64, 2], 0, None, &[], None).unwrap();
    let second = camp.place_order(planks_bp(2), [2, 64, 10], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    assert_eq!(camp.order_reserved(first, "minecraft:oak_planks"), 4);
    assert_eq!(camp.stock(&m, "minecraft:oak_planks"), 0);

    // Player contributes 2 blocks to `first`: 2 planks are freed back to stock immediately.
    let freed = camp.release_order_material(first, "minecraft:oak_planks", 2);
    assert_eq!(freed, 2);
    assert_eq!(camp.order_reserved(first, "minecraft:oak_planks"), 2);
    assert_eq!(camp.stock(&m, "minecraft:oak_planks"), 2);

    // Simulate those 2 blocks now standing in the world so replan allocates the freed 2 planks to `second`.
    let p0 = camp.orders[0].part_pos(0);
    let p1 = camp.orders[0].part_pos(1);
    m.blocks.insert(p0, BlockView::Block { id: "minecraft:oak_planks".into(), mature: false });
    m.blocks.insert(p1, BlockView::Block { id: "minecraft:oak_planks".into(), mature: false });
    camp.tick(&mut m);
    assert_eq!(camp.order_reserved(first, "minecraft:oak_planks"), 2);
    assert_eq!(camp.order_reserved(second, "minecraft:oak_planks"), 2);
    assert!(camp.order_missing(second).is_empty());
}

#[test]
fn warehouse_container_serves_as_colony_stock_without_stockpile_zone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.zones.clear();
    camp.rt.stockpiles.clear();
    let wh_chest = [14, 64, 14];
    m.blocks.insert(wh_chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    let mut contents = Counts::new();
    add(&mut contents, "foundry_settlements:single_bed", 1);
    m.containers.insert(wh_chest, contents);
    camp.workplaces.push(Workplace {
        id: 99,
        work: Work::Haul,
        tier: 1,
        origin: wh_chest,
        rot: 0,
        station: wh_chest,
        upgrading: None,
        style: None,
        building: "warehouse".into(),
    });
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);

    let id = camp.place_order(block_blueprint("foundry_settlements:single_bed", "foundry_settlements:single_bed"), [6, 64, 6], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    assert!(camp.rt.stockpiles.contains(&wh_chest), "warehouse container scanned as colony stock");
    assert_eq!(camp.order_reserved(id, "foundry_settlements:single_bed"), 1);
    assert!(camp.order_missing(id).is_empty());
}

const PLANKS: &str = "minecraft:oak_planks";

fn loose_planks(handle: u64, pos: Vec3, count: u32) -> Loose {
    Loose { handle, item: PLANKS.into(), count, pos }
}

#[test]
fn ground_stock_counts_only_unclaimed_stacks_on_stockpile_cells() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 3), loose_planks(2, [30.5, 64.0, 30.5], 9)];
    assert_eq!(camp.ground_available(&m, PLANKS), 3);
    assert_eq!(camp.ground_source(&m, PLANKS, [10, 64, 10], 64).map(|l| l.handle), Some(1));
    let mut camp = camp;
    camp.rt.claims.insert(JobKey::Collect { handle: 1 }, camp.colonists[0].id);
    assert_eq!(camp.ground_available(&m, PLANKS), 0);
}

#[test]
fn order_is_not_waiting_when_the_planks_lie_on_the_stockpile() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 1)];
    let id = camp.place_order(planks_bp(1), [8, 64, 8], 0, None, &[], None).unwrap();
    run_ticks(&mut camp, &mut m, 60);
    assert!(!camp.order_waiting(id));
    run_ticks(&mut camp, &mut m, 500);
    assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done);
    assert_eq!(m.block([8, 64, 8]).id(), Some(PLANKS));
}

#[test]
fn cancelled_order_releases_its_stock_and_task_reservations() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 4);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.place_order(planks_bp(4), [8, 64, 8], 0, None, &[], None).unwrap();
    run_ticks(&mut camp, &mut m, 3);
    assert!(camp.rt.build_supply.reserved_at(STOCK, PLANKS) > 0 || camp.rt.reserved.contains_key(&(STOCK, PLANKS.to_owned())));
    assert!(camp.cancel_order(id));
    assert_eq!(camp.rt.build_supply.reserved_at(STOCK, PLANKS), 0);
    assert!(!camp.rt.reserved.contains_key(&(STOCK, PLANKS.to_owned())), "an aborted job frees its reservation");
    assert_eq!(camp.available(&m, STOCK, PLANKS), 4);
}

#[test]
fn waiting_status_shows_the_item_display_name() {
    assert_eq!(Reason::WaitingFor(PLANKS.into()).line().to_english(), "Waiting for oak planks");
}

#[test]
fn a_stack_larger_than_the_need_is_fetched_whole_and_the_order_completes() {
    for (stack, need) in [(8u32, 2usize), (64, 40)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.colonists[0].priorities.set(Work::Build, 1);
        flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
        m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], stack)];
        let id = camp.place_order(planks_bp(need), [8, 64, 8], 0, None, &[], None).unwrap();
        run_ticks(&mut camp, &mut m, 5000);
        assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done, "stack {stack}, need {need}");
        assert!(m.loose.is_empty(), "the whole stack was picked up");
    }
}

#[test]
fn ground_stack_selection_resumes_with_a_reachable_alternative_for_build_fill_and_delivery() {
    use crate::core::jobs::{Action, Detail, Job};
    for kind in 0..3 {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.rt.rules.task_queue = true;
        let id = camp.colonists[0].id;
        camp.colonists[0].priorities = Priorities([0; WORKS]);
        camp.colonists[0].priorities.set(Work::Build, 1);
        flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
        camp.add_zone(ZoneKind::Stockpile, [3,61,3], [5,61,5]).unwrap();
        for y in 61..64 { m.blocks.insert([4,y,4], BlockView::Air); }
        m.loose = vec![loose_planks(1, [4.5,61.,4.5], 4), loose_planks(2, [10.5,64.,10.5], 2)];
        let at = [5,64,5];
        assert_eq!(camp.ground_source(&m, PLANKS, at, 64).unwrap().handle, 1);
        if kind == 0 {
            let order = camp.place_order(planks_bp(1), at, 0, None, &[], None).unwrap();
            for _ in 0..500 {
                camp.tick(&mut m);
                assert!(camp.rt.reserved.is_empty());
                assert!(!camp.rt.backoff.contains_key(&JobKey::Place { order, part: 0 }));
                if camp.orders.iter().any(|o| o.id == order && o.done) { break; }
                m.advance();
            }
            assert!(camp.orders.iter().any(|o| o.id == order && o.done));
            assert_eq!(m.block(at).id(), Some(PLANKS));
            assert_eq!(camp.rt.build_supply.reserved_total(PLANKS), 0);
        } else {
            let mut job = Job {
                key: JobKey::Fill { order: 42, pos: at }, at, urgent: false,
                detail: Detail::Place { pos: at, item: PLANKS.into(), block: PLANKS.into(), yaw: None, stand: at, props: vec![] },
            };
            if kind == 2 {
                m.containers.insert(at, Counts::new());
                job.key = JobKey::Deliver { order: 42, item: PLANKS.into(), batch: 0 };
                job.detail = Detail::Deliver { item: PLANKS.into(), count: 4, to: at };
            }
            camp.rt.reach.begin(1);
            assert!(matches!(camp.stage_job(0, &job, &m, 1), Err(Reason::NoPath)));
            assert!(camp.rt.reach.route_waits(id) && !camp.retry_later(id, &job.key));
            assert!(camp.rt.reserved.is_empty() && camp.claimed_pickups().is_empty());
            // Even after a terrain notification invalidates the first result,
            // resume the untested stack and reserve its actual amount.
            camp.rt.reach.touch([4,63,4]);
            camp.rt.reach.begin(2);
            let task = camp.stage_job(0, &job, &m, 2).unwrap();
            assert!(matches!(task.stages[0].action, Action::PickUp { handle: 2 }));
            if kind == 2 { assert!(matches!(task.stages[1].action, Action::Put { count: 2, .. })); }
            camp.colonists[0].task = Some(task);
            camp.rt.claims.insert(job.key.clone(), id);
            assert_eq!(camp.claimed_pickups().into_iter().collect::<Vec<_>>(), vec![2]);
            for tick in 3..250 {
                if camp.colonists[0].task.is_none() { break; }
                let pos=m.pos[&id];
                camp.run_stage(0, &mut m, pos, tick);
                m.advance();
            }
            assert!(camp.colonists[0].task.is_none() && !camp.rt.claims.contains_key(&job.key));
            if kind == 2 { assert_eq!(m.containers[&at].get(PLANKS), Some(&2)); }
            else { assert_eq!(m.block(at).id(), Some(PLANKS)); }
        }
        assert_eq!(m.loose.len(), 1);
        assert_eq!((m.loose[0].handle, m.loose[0].count), (1, 4));
        assert!(camp.claimed_pickups().is_empty());
    }
}

#[test]
fn a_builder_stores_surplus_before_taking_a_whole_ground_stack() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    let id = camp.colonists[0].id;
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.cargo.entry(id).or_default(), "minecraft:dirt", 8);
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 64)];
    let order = camp.place_order(planks_bp(2), [8, 64, 8], 0, None, &[], None).unwrap();
    for _ in 0..500 {
        camp.tick(&mut m);
        assert!(m.cargo(id).values().sum::<u32>() <= camp::BUILDER_LOAD);
        assert!(camp.rt.backoff.keys().all(|k| !matches!(k, JobKey::Place { order: o, .. } if *o == order)));
        m.advance();
        if camp.orders.iter().any(|o| o.id == order && o.done) { break; }
    }
    assert!(camp.orders.iter().any(|o| o.id == order && o.done));
    assert!(m.loose.is_empty());
    assert_eq!(m.containers[&STOCK].get("minecraft:dirt"), Some(&8));
    let left = |bag: &Counts| bag.get(PLANKS).copied().unwrap_or(0);
    assert_eq!(left(&m.cargo(id)) + left(&m.containers[&STOCK]), 62);
}

#[test]
fn ground_stock_is_what_is_left_after_another_orders_reservation() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 4);
    camp.rt.stockpiles = vec![STOCK];
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 3)];
    camp.rt.build_supply.set_order(1, vec![(STOCK, PLANKS.into(), 4)], Vec::new());
    assert_eq!(camp.available_for_order(&m, STOCK, PLANKS, Some(2)), 0);
    assert_eq!(camp.stock_for_order(&m, PLANKS, Some(2)), 3);
    assert_eq!(camp.stock_for_order(&m, PLANKS, Some(1)), 4, "containers cover the need, the ground is not added");
}

#[test]
fn completed_order_releases_its_reservations() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    add(m.containers.get_mut(&STOCK).unwrap(), PLANKS, 4);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.place_order(planks_bp(2), [8, 64, 8], 0, None, &[], None).unwrap();
    run_ticks(&mut camp, &mut m, 3);
    assert!(camp.finish_order(id, 0));
    assert_eq!(camp.rt.build_supply.reserved_at(STOCK, PLANKS), 0);
    assert!(!camp.order_waiting(id));
}

#[test]
fn a_pickup_with_no_room_fails_instead_of_looping() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 2)];
    m.pickup_full = true;
    let stages = vec![crate::core::jobs::Stage::new([10, 64, 10], crate::core::jobs::Action::PickUp { handle: 1 })];
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::Collect { handle: 1 }), stages, Vec::new(), 0));
    camp.run_stage(0, &mut m, [10.5, 64.0, 10.5], 1);
    assert_eq!(m.loose.len(), 1, "the stack stays on the ground");
    assert!(camp.colonists[0].task.is_none(), "the failed task is dropped, not retried in place");
}

#[test]
fn delivering_a_ground_stack_beyond_the_haulers_room_does_not_underflow() {
    use crate::core::jobs::{Action, Detail, Job};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    m.loose = vec![loose_planks(1, [10.5, 64.0, 10.5], 64)];
    let to = [4, 64, 4];
    let job = Job { key: JobKey::Deliver { order: 99, item: PLANKS.into(), batch: 0 }, at: to, urgent: false, detail: Detail::Deliver { item: PLANKS.into(), count: 16, to } };
    let task = camp.stage_job(0, &job, &m, 0).expect("the stack is fetched");
    assert!(matches!(task.stages.front().map(|s| &s.action), Some(Action::PickUp { handle: 1 })));
    assert_eq!(task.stages.len(), 2, "pickup and one put: nothing combined onto a full hauler");
}
