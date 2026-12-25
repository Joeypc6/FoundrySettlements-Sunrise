//! #849: production bills (BILLS1 #878, BILLS2 #879): when a bill wants work, who may do it and from what, the
//! benches that work it, the window and its rights, and old saves.

use super::*;
use crate::core::bills::{Bench, BillClick, BillMode, IngredientFilter, OutputMode, ProductionBill, STOCK_EVERY};
use crate::core::craft_permission::{Candidate, Station};
use crate::core::jobs::{Detail, JobKey};
use crate::core::permissions::{Action as Right, Rank};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::build;

const FURNACE: Pos = [6, 64, 6];
const TABLE: Pos = [3, 64, 6];
const FAB: Pos = [3, 64, 3];
const BEEF: &str = "minecraft:beef";
const STEAK: &str = "minecraft:cooked_beef";
const STICK: &str = "minecraft:stick";
const OAK: &str = "minecraft:oak_planks";
const BIRCH: &str = "minecraft:birch_planks";

fn until(target: u32, unpause_at: u32) -> BillMode {
    BillMode::DoUntilCount { target, pause_when_satisfied: true, unpause_at, is_paused: false }
}

fn put(m: &mut Mock, at: Pos, id: &str) {
    m.blocks.insert(at, BlockView::Block { id: id.into(), mature: false });
}

/// `n` colonists who do `work` and nothing else, on firm ground, with a furnace, a table and a fabrication bench.
fn shop(n: usize, work: Work, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    for c in &mut camp.colonists {
        Work::ALL.into_iter().for_each(|w| {
            c.priorities.set(w, 0);
        });
        c.priorities.set(work, 1);
        c.set_skill(work, 5);
    }
    for x in 0..=20 {
        for z in 0..=20 {
            put(m, [x, 63, z], "minecraft:stone");
        }
    }
    put(m, FURNACE, "minecraft:furnace");
    m.containers.insert(FURNACE, Counts::new());
    put(m, TABLE, "minecraft:crafting_table");
    put(m, FAB, crate::core::bionics::BENCH);
    camp.meal_target = 0;
    camp
}

fn recipe(inputs: &[(&str, u32)], output: &str, count: u32) -> Recipe {
    Recipe { inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(), output: output.into(), count, execution: None }
}

fn sticks(m: &mut Mock) {
    m.making = [OAK, BIRCH].map(|p| Candidate { recipe: recipe(&[(p, 2)], STICK, 4), station: Station::Hand }).to_vec();
}

fn stocked(m: &mut Mock, items: &[(&str, u32)]) {
    for (item, n) in items {
        add(m.containers.get_mut(&STOCK).unwrap(), item, *n);
    }
}

fn bill(camp: &mut Camp, m: &Mock, bench: Bench, item: &str, mode: BillMode) -> u32 {
    camp.order_production(m, bench, item, mode).unwrap()
}

/// The bills the board has a job for, in its order.
fn jobs(camp: &mut Camp, m: &Mock) -> Vec<u32> {
    camp.plan(m);
    camp.rt.board.iter().filter_map(|j| if let JobKey::Bill { bill, .. } = j.key { Some(bill) } else { None }).collect()
}

fn holds(camp: &Camp, id: u32) -> String {
    camp.bill_state(camp.bills.get(id).unwrap()).to_string()
}

fn made(camp: &Camp, id: u32) -> bool {
    camp.bills.get(id).unwrap().mode == BillMode::DoXTimes(0)
}

// ---- the model

#[test]
fn a_bill_rests_from_its_target_down_to_where_it_goes_on() {
    let mut b = ProductionBill::new(1, Bench::Cook, STEAK, until(20, 5));
    for (stock, paused) in [(0, false), (19, false), (20, true), (25, true), (19, true), (6, true), (5, false), (12, false), (19, false), (20, true), (0, false)] {
        b.observe(stock);
        assert!(matches!(b.mode, BillMode::DoUntilCount { is_paused, .. } if is_paused == paused), "{stock}: {:?}", b.mode);
        assert_eq!(b.runs_wanted(stock, 1) > 0, !paused, "{stock}");
    }
}

#[test]
fn without_the_pause_a_bill_tops_the_stock_up() {
    let mut b = ProductionBill::new(1, Bench::Craft, STICK, BillMode::DoUntilCount { target: 20, pause_when_satisfied: false, unpause_at: 5, is_paused: true });
    b.observe(19);
    assert_eq!(b.runs_wanted(19, 4), 1);
    assert_eq!(b.runs_wanted(0, 4), 5);
    assert_eq!(b.runs_wanted(20, 4), 0);
    b.mode = until(10, 50);
    b.observe(10);
    b.observe(10);
    assert_eq!(b.runs_wanted(10, 1), 0, "a mark above the target does not make it flap");
    b.observe(9);
    assert_eq!(b.runs_wanted(9, 1), 1);
}

#[test]
fn a_suspended_bill_and_a_finished_one_want_nothing() {
    let mut b = ProductionBill::new(1, Bench::Craft, STICK, BillMode::DoXTimes(3));
    assert_eq!(b.runs_wanted(500, 4), 3);
    b.suspended = true;
    assert_eq!(b.runs_wanted(0, 4), 0);
    b.suspended = false;
    b.mode = BillMode::DoXTimes(0);
    assert_eq!(b.runs_wanted(0, 4), 0);
    b.mode = BillMode::DoForever;
    assert!(b.runs_wanted(9_999, 4) > 0);
}

#[test]
fn skill_and_assignment_decide_who_may_work() {
    let mut b = ProductionBill::new(1, Bench::Cook, STEAK, BillMode::DoForever);
    let (a, z) = (ColonistId(1), ColonistId(2));
    assert!(b.takes(a, 1) && b.takes(a, 10));
    (b.min_skill, b.max_skill) = (4, 7);
    assert_eq!([3, 4, 7, 8].map(|s| b.takes(a, s)), [false, true, true, false]);
    b.assigned_worker = Some(z);
    assert!(!b.takes(a, 5) && b.takes(z, 5) && !b.takes(z, 3));
}

#[test]
fn the_filter_knows_items_and_tags_and_a_denial_wins() {
    let in_tag = |item: &str, tag: &str| tag == "minecraft:planks" && item.ends_with("_planks");
    let set = |x: &[&str]| x.iter().map(|s| (*s).to_owned()).collect();
    let all = IngredientFilter::default();
    assert!(all.allows(OAK, &in_tag));
    let planks = IngredientFilter { allow: set(&["#minecraft:planks"]), deny: set(&[BIRCH]), radius: None };
    assert!(planks.allows(OAK, &in_tag) && !planks.allows(BIRCH, &in_tag) && !planks.allows(STICK, &in_tag));
    let none = IngredientFilter { allow: set(&[OAK]), deny: set(&["#minecraft:planks"]), radius: Some(5) };
    assert!(!none.allows(OAK, &in_tag));
    assert!(none.reaches([0, 0, 0], [5, 0, 0]) && !none.reaches([0, 0, 0], [5, 1, 0]));
}

#[test]
fn bills_move_among_those_of_their_bench() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    let a = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    let steak = bill(&mut camp, &m, Bench::Cook, STEAK, BillMode::DoForever);
    let b = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    let order = |c: &Camp| c.bills.list.iter().map(|b| b.id).collect::<Vec<_>>();
    assert!(!camp.bills.shift(a, true) && !camp.bills.shift(b, false) && !camp.bills.shift(steak, true));
    assert!(camp.bills.shift(b, true));
    assert_eq!(order(&camp), [b, steak, a]);
    assert!(camp.bills.shift(b, false));
    assert_eq!(order(&camp), [a, steak, b]);
}

#[test]
fn bills_save_and_an_old_save_has_none() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    let old = serde_json::to_string(&camp).unwrap();
    assert!(!old.contains("\"bills\""), "nothing is written without bills");
    let loaded: Camp = serde_json::from_str(&old).unwrap();
    assert!(loaded.bills.is_empty());
    let id = bill(&mut camp, &m, Bench::Craft, STICK, until(20, 5));
    let b = camp.bills.get_mut(id).unwrap();
    b.assigned_worker = Some(ColonistId(1));
    b.allowed_ingredients = IngredientFilter { deny: [BIRCH.to_owned()].into(), radius: Some(16), ..Default::default() };
    b.output_mode = OutputMode::DropOnFloor;
    b.suspended = true;
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.bills, camp.bills);
}

#[test]
fn a_bill_saved_without_the_newer_fields_loads_with_their_defaults() {
    let b: ProductionBill = serde_json::from_str(r#"{"id":4,"bench":"cook","item":"minecraft:cooked_beef","mode":{"do_until_count":{"target":9}}}"#).unwrap();
    let mode = BillMode::DoUntilCount { target: 9, pause_when_satisfied: false, unpause_at: 0, is_paused: false };
    assert_eq!(b, ProductionBill::new(4, Bench::Cook, STEAK, mode));
    assert!(b.skill_fits(10));
}

#[test]
fn the_older_orders_of_a_save_stay_beside_the_bills() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Tailor, &mut m);
    let shirt = &garments::tailor_recipes()[0];
    let (kind, material) = garments::parse_item_id(&shirt.output).unwrap();
    camp.order_garment(kind, material, 2);
    camp.order_part("peg_leg", 1).unwrap();
    let mut back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!((back.sewing.clone(), back.fabrication.clone()), (camp.sewing.clone(), camp.fabrication.clone()));
    back.rt.rules = camp.rt.rules.clone();
    // Enough for the order's two pieces only: the bill waits for more.
    let (input, n) = shirt.inputs[0].clone();
    stocked(&mut m, &[(input.as_str(), n * 2)]);
    let id = bill(&mut back, &m, Bench::Tailor, &shirt.output, BillMode::DoForever);
    assert!(jobs(&mut back, &m).is_empty());
    assert!(back.rt.board.iter().any(|j| matches!(j.key, JobKey::SewOrder { .. })));
    stocked(&mut m, &[(input.as_str(), n)]);
    assert_eq!(jobs(&mut back, &m), [id]);
    let at = |f: fn(&JobKey) -> bool| back.rt.board.iter().position(|j| f(&j.key)).unwrap();
    assert!(at(|k| matches!(k, JobKey::SewOrder { .. })) < at(|k| matches!(k, JobKey::Bill { .. })));
}

// ---- planning

#[test]
fn the_stock_is_counted_every_few_seconds_and_a_craft_counts_at_once() {
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
    assert_eq!(jobs(&mut camp, &m), [id]);
    stocked(&mut m, &[(STEAK, 30)]);
    m.time += STOCK_EVERY - 1;
    assert_eq!(jobs(&mut camp, &m), [id], "the last count still stands");
    assert_eq!(camp.bill_stock_of(STEAK), Some(0));
    m.time += 1;
    assert!(jobs(&mut camp, &m).is_empty());
    assert_eq!(camp.bill_stock_of(STEAK), Some(30));
}

#[test]
fn settlements_count_on_different_ticks() {
    let turns: std::collections::BTreeSet<u64> = (0..40u32)
        .map(|k| {
            let mut m = Mock::default();
            m.time = 10_000;
            let mut camp = shop(1, Work::Cook, &mut m);
            camp.rt.stagger = Some(k);
            bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
            camp.plan(&m);
            camp.rt.bill_stock.as_ref().unwrap().at
        })
        .collect();
    assert_eq!(turns.len(), 40);
}

#[test]
fn an_unloaded_chest_does_not_read_as_an_empty_one() {
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9), (STEAK, 10)]);
    bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
    assert!(jobs(&mut camp, &m).is_empty());
    m.time += STOCK_EVERY;
    camp.rt.stockpiles = vec![STOCK, [99, 64, 99]];
    let mut board = Vec::new();
    camp.plan_bills(&m, &mut board);
    assert!(board.is_empty());
    assert_eq!(camp.bill_stock_of(STEAK), Some(10));
}

#[test]
fn a_paused_bill_keeps_the_cook_from_making_the_item_unasked() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Cook, &mut m);
    camp.meal_target = 50;
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9), (STEAK, 5)]);
    let cooks = |c: &Camp| c.rt.board.iter().any(|j| matches!(j.key, JobKey::CookLoad { .. }));
    camp.plan(&m);
    assert!(cooks(&camp));
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(5, 2));
    camp.plan(&m);
    assert!(jobs(&mut camp, &m).is_empty() && !cooks(&camp));
    camp.bills.get_mut(id).unwrap().suspended = true;
    camp.plan(&m);
    assert!(cooks(&camp), "a suspended bill leaves the item to the cook");
}

#[test]
fn a_bill_uses_the_ingredients_it_may_and_only_from_nearby() {
    let mut m = Mock::default();
    sticks(&mut m);
    m.tagged.insert((OAK.into(), "minecraft:planks".into()));
    let mut camp = shop(1, Work::Craft, &mut m);
    stocked(&mut m, &[(OAK, 8), (BIRCH, 8)]);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoXTimes(4));
    let used = |c: &Camp| {
        c.rt.board.iter().find_map(|j| match &j.detail {
            Detail::Bill { work } => Some(work.recipe.inputs[0].0.clone()),
            _ => None,
        })
    };
    camp.plan(&m);
    assert_eq!(used(&camp).as_deref(), Some(OAK));
    camp.bills.get_mut(id).unwrap().allowed_ingredients.deny.insert("#minecraft:planks".into());
    camp.plan(&m);
    assert_eq!(used(&camp).as_deref(), Some(BIRCH));
    camp.bills.get_mut(id).unwrap().allowed_ingredients.deny.insert(BIRCH.into());
    camp.plan(&m);
    assert_eq!(used(&camp), None);
    camp.bills.get_mut(id).unwrap().allowed_ingredients = IngredientFilter { radius: Some(8), ..Default::default() };
    camp.plan(&m);
    assert_eq!(used(&camp), None, "the stockpile at {STOCK:?} is further from the table at {TABLE:?}");
    camp.bills.get_mut(id).unwrap().allowed_ingredients.radius = Some(11);
    camp.plan(&m);
    assert_eq!(used(&camp).as_deref(), Some(OAK));
}

#[test]
fn the_first_bill_a_colonist_may_work_comes_first() {
    let mut m = Mock::default();
    sticks(&mut m);
    m.making.push(Candidate { recipe: recipe(&[(OAK, 4)], "minecraft:crafting_table", 1), station: Station::Hand });
    let mut camp = shop(2, Work::Craft, &mut m);
    stocked(&mut m, &[(OAK, 64)]);
    let a = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    let b = bill(&mut camp, &m, Bench::Craft, "minecraft:crafting_table", BillMode::DoForever);
    let choice = |c: &mut Camp, i: usize| {
        c.plan(&m);
        c.choose(i, &m).and_then(|j| if let JobKey::Bill { bill, .. } = j.key { Some(bill) } else { None })
    };
    assert_eq!(choice(&mut camp, 0), Some(a));
    camp.bills.shift(b, true);
    assert_eq!(choice(&mut camp, 0), Some(b));
    camp.bills.get_mut(b).unwrap().min_skill = 8;
    camp.colonists[1].set_skill(Work::Craft, 9);
    assert_eq!((choice(&mut camp, 0), choice(&mut camp, 1)), (Some(a), Some(b)));
    camp.bills.get_mut(b).unwrap().assigned_worker = Some(camp.colonists[0].id);
    assert_eq!(choice(&mut camp, 1), Some(a), "an unskilled assignee is not replaced");
    assert_eq!(jobs(&mut camp, &m), [a]);
}

#[test]
fn a_full_stockpile_stops_a_bill_before_anything_is_made() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 64), ("minecraft:coal", 16)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(8, 2));
    m.full.push(STOCK);
    assert!(jobs(&mut camp, &m).is_empty());
    assert_eq!(holds(&camp, id), Reason::NoStorageSpace.line().to_string());
    camp.bills.get_mut(id).unwrap().output_mode = OutputMode::DropOnFloor;
    assert_eq!(jobs(&mut camp, &m), [id], "the floor has room");
    camp.bills.get_mut(id).unwrap().output_mode = OutputMode::TakeToBestStockpile;
    m.full.clear();
    // It fills up while the cook works: the product stays in the pack and is counted there.
    assert!(run(&mut camp, &mut m, 4_000, |_, m| m.cargo.values().any(|c| c.get(BEEF) == Some(&8))));
    m.full.push(STOCK);
    run(&mut camp, &mut m, 8_000, |_, _| false);
    assert_eq!(total(&m, STEAK) + m.eaten, 8, "{:?}", m.cargo);
}

#[test]
fn a_chest_kept_from_the_colony_is_no_room_for_a_product() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    stocked(&mut m, &[(OAK, 8)]);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    let kept: Pos = [9, 64, 9];
    m.containers.insert(kept, Counts::new());
    put(&mut m, kept, "minecraft:chest");
    m.full.push(STOCK);
    camp.plan(&m);
    assert!(camp.rt.stockpiles.contains(&kept));
    assert_eq!(jobs(&mut camp, &m), [id]);
    camp.colony_chests.toggle_keep_out(kept);
    assert!(jobs(&mut camp, &m).is_empty());
    assert_eq!(holds(&camp, id), Reason::NoStorageSpace.line().to_string());
}

#[test]
fn a_bill_never_counted_holds_nothing_back() {
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    camp.meal_target = 50;
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9)]);
    camp.plan(&m);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
    camp.rt.stockpiles = vec![STOCK, [99, 64, 99]];
    let mut board = Vec::new();
    camp.plan_bills(&m, &mut board);
    assert!(board.is_empty());
    assert_eq!(holds(&camp, id), Reason::Unloaded.line().to_string());
    assert_eq!(camp.bill_standing(STEAK), None);
    camp.plan_cooking(&m, &mut board);
    assert!(board.iter().any(|j| matches!(j.key, JobKey::CookLoad { .. })));
    camp.rt.stockpiles = vec![STOCK];
    camp.plan_bills(&m, &mut Vec::new());
    assert_eq!(camp.bill_standing(STEAK), Some(crate::core::bills::Standing::Worked));
}

#[test]
fn what_anyone_carries_counts_for_the_target() {
    let mut m = Mock::default();
    let mut camp = shop(2, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9)]);
    let idler = camp.colonists[1].id;
    m.cargo.insert(idler, [(STEAK.to_owned(), 10)].into());
    bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
    assert!(jobs(&mut camp, &m).is_empty());
    assert_eq!(camp.bill_stock_of(STEAK), Some(10));
}

/// A crafter whose bench stands at `at`, told to leave eight sticks on the floor there.
fn far_bench(at: Pos, m: &mut Mock) -> Camp {
    m.ranged_loose = true;
    sticks(m);
    let mut camp = shop(1, Work::Craft, m);
    camp.workplaces.push(crate::core::camp::Workplace { id: 1, work: Work::Craft, tier: 1, origin: at, rot: 0, station: at, upgrading: None, style: None, building: String::new() });
    stocked(m, &[(OAK, 32)]);
    let id = bill(&mut camp, m, Bench::Craft, STICK, until(8, 2));
    camp.bills.get_mut(id).unwrap().output_mode = OutputMode::DropOnFloor;
    camp
}

#[test]
fn a_product_left_at_a_far_bench_is_counted_and_hauled() {
    let at = [40, 64, 0];
    let mut m = Mock::default();
    let mut camp = far_bench(at, &mut m);
    let lying = |m: &Mock| m.loose.iter().filter(|l| l.item == STICK).map(|l| l.count).sum::<u32>();
    assert!(run(&mut camp, &mut m, 8_000, |_, m| lying(m) == 8), "{at:?} {:?} {}", m.loose, camp.colonists[0].status);
    assert!(m.items(CENTER, 24).is_empty(), "out of the usual reach");
    run(&mut camp, &mut m, 4_000, |_, _| false);
    assert_eq!((lying(&m), in_stock(&m, OAK)), (8, 28), "{at:?}: no more than asked");
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(run(&mut camp, &mut m, 8_000, |_, m| in_stock(m, STICK) == 8), "{at:?} {}", camp.colonists[0].status);
    assert_eq!(in_stock(&m, OAK), 28);
}

#[test]
fn only_a_product_out_of_the_haulers_reach_is_remembered() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for at in [[4, 64, 4], [20, 68, 20]] {
        camp.note_far_drop(at);
        assert!(camp.body_piles.is_empty(), "{at:?}");
    }
    // Haulers look only six blocks up and down.
    for at in [[4, 78, 4], [5, 78, 4], [40, 64, 0]] {
        camp.note_far_drop(at);
    }
    assert_eq!(camp.body_piles, [[4, 78, 4], [40, 64, 0]]);
}

#[test]
fn a_bill_nobody_can_work_leaves_the_item_to_the_smith() {
    const RAW: &str = "minecraft:raw_iron";
    const IRON: &str = "minecraft:iron_ingot";
    let mut m = Mock::default();
    let smelt = recipe(&[(RAW, 1)], IRON, 1);
    m.registered_recipes.insert(("smelting".into(), RAW.into()), smelt.clone());
    m.making = vec![Candidate { recipe: smelt, station: Station::Furnace }];
    let mut camp = shop(1, Work::Smith, &mut m);
    stocked(&mut m, &[(RAW, 9), ("minecraft:coal", 9)]);
    let smelts = |c: &mut Camp, m: &Mock| {
        c.plan(m);
        c.plan(m);
        c.rt.board.iter().any(|j| matches!(j.key, JobKey::SmeltLoad { .. }))
    };
    let id = bill(&mut camp, &m, Bench::Smith, IRON, BillMode::DoForever);
    assert!(smelts(&mut camp, &m), "the research is missing");
    camp.research.grant("Metallurgy");
    assert!(!smelts(&mut camp, &m), "the bill does it");
    camp.bills.get_mut(id).unwrap().assigned_worker = Some(ColonistId(999));
    assert!(smelts(&mut camp, &m), "its worker is gone");
    camp.bills.get_mut(id).unwrap().assigned_worker = None;
    camp.bills.get_mut(id).unwrap().allowed_ingredients.deny.insert(RAW.into());
    assert!(smelts(&mut camp, &m), "it may not use the ore");
    camp.bills.get_mut(id).unwrap().allowed_ingredients.deny.clear();
    camp.bills.get_mut(id).unwrap().mode = BillMode::DoUntilCount { target: 5, pause_when_satisfied: true, unpause_at: 2, is_paused: true };
    stocked(&mut m, &[(IRON, 5)]);
    assert!(!smelts(&mut camp, &m), "there is enough");
}

#[test]
fn furnace_and_smithy_orders_keep_their_materials() {
    const IRON: &str = "minecraft:iron_ingot";
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 8), ("minecraft:coal", 9)]);
    camp.furnace_orders.push(crate::core::furnace_orders::FurnaceOrder { item: BEEF.into(), count: 8 });
    let steak = bill(&mut camp, &m, Bench::Cook, STEAK, BillMode::DoForever);
    assert!(jobs(&mut camp, &m).is_empty());
    stocked(&mut m, &[(BEEF, 1)]);
    assert_eq!(jobs(&mut camp, &m), [steak]);

    m.making = vec![
        Candidate { recipe: recipe(&[(IRON, 2)], "minecraft:shears", 1), station: Station::Hand },
        Candidate { recipe: recipe(&[(IRON, 5)], "minecraft:iron_helmet", 1), station: Station::Table },
    ];
    let mut camp = shop(1, Work::Smith, &mut m);
    camp.research.grant("Metallurgy");
    let shears = bill(&mut camp, &m, Bench::Smith, "minecraft:shears", BillMode::DoForever);
    assert_eq!(camp.order_smith("minecraft:iron_pickaxe", false, 1), 1);
    // Four ingots for the repair.
    stocked(&mut m, &[(IRON, 5)]);
    assert!(jobs(&mut camp, &m).is_empty());
    stocked(&mut m, &[(IRON, 1)]);
    assert_eq!(jobs(&mut camp, &m), [shears]);
    // Five more for the helmet.
    assert_eq!(camp.order_make(&m, "minecraft:iron_helmet", 1), 1);
    stocked(&mut m, &[(IRON, 4)]);
    assert!(jobs(&mut camp, &m).is_empty());
    stocked(&mut m, &[(IRON, 1)]);
    assert_eq!(jobs(&mut camp, &m), [shears]);
}

#[test]
fn a_pass_reads_a_chest_as_often_with_many_items_as_with_few() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    stocked(&mut m, &[(OAK, 8), ("minecraft:wheat_seeds", 8)]);
    camp.add_zone(ZoneKind::Farm, [30, 64, 30], [31, 64, 31]).unwrap();
    bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    camp.plan(&m);
    let reads = |c: &mut Camp, m: &Mock| {
        m.container_reads.set(0);
        c.plan_bills(m, &mut Vec::new());
        m.container_reads.get()
    };
    let few = reads(&mut camp, &m);
    (0..40).for_each(|k| stocked(&mut m, &[(&format!("test:item_{k}"), 3)]));
    assert_eq!(reads(&mut camp, &m), few);
    assert_eq!(few, 1);
}

#[test]
fn a_changed_target_or_mark_ends_the_pause() {
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9), (STEAK, 9)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(9, 2));
    for click in [BillClick::Count { id }, BillClick::Unpause { id }] {
        camp.bills.get_mut(id).unwrap().mode = until(9, 2);
        assert!(jobs(&mut camp, &m).is_empty());
        assert!(matches!(camp.bills.get(id).unwrap().mode, BillMode::DoUntilCount { is_paused: true, .. }));
        if let BillClick::Unpause { .. } = click {
            sub(m.containers.get_mut(&STOCK).unwrap(), STEAK, 3);
        }
        camp.click_bill(&click, false);
        assert_eq!(jobs(&mut camp, &m), [id], "{click:?}");
    }
}

#[test]
fn storage_blocks_and_bottles_are_the_last_resort() {
    let mut m = Mock::default();
    let candidate = |input: &str, output: &str, count: u32, station| Candidate { recipe: recipe(&[(input, 1)], output, count), station };
    m.making = vec![
        candidate("minecraft:iron_block", "minecraft:iron_ingot", 9, Station::Hand),
        candidate("minecraft:raw_iron", "minecraft:iron_ingot", 1, Station::Furnace),
        candidate("minecraft:honey_bottle", "minecraft:sugar", 3, Station::Hand),
        candidate("minecraft:sugar_cane", "minecraft:sugar", 1, Station::Hand),
    ];
    m.leaving.push("minecraft:honey_bottle".into());
    let mut camp = shop(1, Work::Smith, &mut m);
    camp.colonists[0].priorities.set(Work::Cook, 1);
    camp.research.grant("Metallurgy");
    stocked(&mut m, &[("minecraft:iron_block", 2), ("minecraft:raw_iron", 2), ("minecraft:honey_bottle", 2), ("minecraft:sugar_cane", 2), ("minecraft:coal", 4)]);
    bill(&mut camp, &m, Bench::Smith, "minecraft:iron_ingot", BillMode::DoForever);
    bill(&mut camp, &m, Bench::Cook, "minecraft:sugar", BillMode::DoForever);
    let used = |c: &mut Camp, m: &Mock| {
        c.plan(m);
        c.rt.board.iter().filter_map(|j| if let Detail::Bill { work } = &j.detail { Some(work.recipe.inputs[0].0.clone()) } else { None }).collect::<Vec<_>>()
    };
    assert_eq!(used(&mut camp, &m), ["minecraft:raw_iron", "minecraft:sugar_cane"]);
    for item in ["minecraft:raw_iron", "minecraft:sugar_cane"] {
        sub(m.containers.get_mut(&STOCK).unwrap(), item, 2);
    }
    assert_eq!(used(&mut camp, &m), ["minecraft:iron_block", "minecraft:honey_bottle"]);
}

#[test]
fn a_resting_bill_shows_its_ingredients_after_a_restart() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoXTimes(0));
    camp.click_bill(&BillClick::Ingredient { id, item: BIRCH.into() }, false);
    let mut back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    let shown = |c: &Camp| c.bill_ingredients(c.bills.get(id).unwrap()).into_iter().collect::<Vec<_>>();
    assert_eq!(shown(&back), [BIRCH], "what was denied can be allowed at once");
    back.plan(&m);
    assert_eq!(shown(&back), [BIRCH, OAK]);
}

#[test]
fn an_edit_keeps_the_last_count_while_a_chest_is_unloaded() {
    let mut m = Mock::default();
    m.time = 10_000;
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9), (STEAK, 4)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 2));
    assert_eq!(jobs(&mut camp, &m), [id]);
    camp.rt.stockpiles = vec![STOCK, [99, 64, 99]];
    camp.click_bill(&BillClick::Count { id }, false);
    let mut board = Vec::new();
    camp.plan_bills(&m, &mut board);
    assert_eq!((camp.bill_stock_of(STEAK), board.len()), (Some(4), 1));
    // An item never counted does not read as none.
    let other = bill(&mut camp, &m, Bench::Cook, "minecraft:cooked_chicken", until(10, 2));
    stocked(&mut m, &[("minecraft:chicken", 9)]);
    let mut board = Vec::new();
    camp.plan_bills(&m, &mut board);
    assert_eq!(camp.bill_stock_of("minecraft:cooked_chicken"), None);
    assert!(board.iter().all(|j| !matches!(j.key, JobKey::Bill { bill, .. } if bill == other)));
}

#[test]
fn ingredient_rules_take_only_what_the_game_has() {
    let mut m = Mock::default();
    sticks(&mut m);
    m.installed.push(OAK.into());
    m.tagged.insert((OAK.into(), "minecraft:planks".into()));
    let mut camp = shop(1, Work::Craft, &mut m);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoForever);
    use crate::core::bills::RuleRefusal;
    assert_eq!(camp.set_bill_ingredient(&m, id, "deny", "junk:1"), Err(RuleRefusal::Unknown));
    assert_eq!(camp.set_bill_ingredient(&m, id, "allow_tag", "junk:1"), Err(RuleRefusal::Unknown));
    assert_eq!(camp.set_bill_ingredient(&m, id, "eat", OAK), Err(RuleRefusal::NoRule));
    assert_eq!(camp.set_bill_ingredient(&m, 99, "deny", OAK), Err(RuleRefusal::NoBill));
    assert_eq!(camp.bills.get(id).unwrap().allowed_ingredients, IngredientFilter::default());
    camp.set_bill_ingredient(&m, id, "deny", OAK).unwrap();
    camp.set_bill_ingredient(&m, id, "allow_tag", "minecraft:planks").unwrap();
    let filter = &camp.bills.get(id).unwrap().allowed_ingredients;
    assert!(filter.deny.contains(OAK) && filter.allow.contains("#minecraft:planks"));
    camp.set_bill_ingredient(&m, id, "clear", OAK).unwrap();
    assert!(camp.bills.get(id).unwrap().allowed_ingredients.deny.is_empty());
}

#[test]
fn two_tailors_work_at_two_places() {
    let mut m = Mock::default();
    let mut camp = shop(2, Work::Tailor, &mut m);
    let shirt = &garments::tailor_recipes()[0];
    let (input, n) = shirt.inputs[0].clone();
    stocked(&mut m, &[(input.as_str(), n * 32)]);
    for _ in 0..2 {
        bill(&mut camp, &m, Bench::Tailor, &shirt.output, BillMode::DoForever);
    }
    let spots = |c: &Camp| c.rt.board.iter().filter(|j| matches!(j.key, JobKey::Bill { .. })).map(|j| j.at).collect::<Vec<_>>();
    camp.plan(&m);
    assert_eq!(spots(&camp), [TABLE, STOCK]);
    let benches = |c: &Camp| c.colonists.iter().filter_map(|c| c.task.as_ref().and_then(|t| t.bench)).collect::<std::collections::BTreeSet<_>>();
    assert!(run(&mut camp, &mut m, 4_000, |c, _| benches(c).len() == 2));
}

#[test]
fn a_past_that_rules_the_work_out_rules_out_its_bills() {
    let mut m = Mock::default();
    let mut camp = shop(2, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 9), ("minecraft:coal", 9)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, BillMode::DoForever);
    let (first, second) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[0].disabled_work = 1 << Work::Cook.index();
    camp.plan(&m);
    assert!(!camp.may_work_bill(&camp.colonists[0], id) && camp.choose(0, &m).is_none_or(|j| !matches!(j.key, JobKey::Bill { .. })));
    assert!(matches!(camp.choose(1, &m).map(|j| j.key), Some(JobKey::Bill { .. })));
    camp.click_bill(&BillClick::Worker { id }, false);
    assert_eq!(camp.bills.get(id).unwrap().assigned_worker, Some(second), "the first is not offered");
    // Assigned before its past was known.
    camp.bills.get_mut(id).unwrap().assigned_worker = Some(first);
    assert!(jobs(&mut camp, &m).is_empty());
    assert!(holds(&camp, id).contains("No colonist"), "{}", holds(&camp, id));
    assert_eq!(camp.bill_standing(STEAK), None, "the other cook goes on unasked");
}

// ---- the benches

#[test]
fn a_cook_works_a_bill_with_the_furnace_fuel() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 10), ("minecraft:coal", 4)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, BillMode::DoXTimes(10));
    assert!(run(&mut camp, &mut m, 12_000, |c, m| made(c, id) && in_stock(m, STEAK) > 0), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
    // The cook packs some of them for later.
    assert_eq!(total(&m, STEAK) + m.eaten, 10, "{:?}", m.cargo);
    assert_eq!((in_stock(&m, BEEF), in_stock(&m, "minecraft:coal")), (0, 2), "one coal for eight, one for the last two");
}

#[test]
fn a_cook_stops_at_the_target_and_goes_on_at_the_lower_mark() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 40), ("minecraft:coal", 9)]);
    bill(&mut camp, &m, Bench::Cook, STEAK, until(10, 3));
    // What the cook packs for itself counts too.
    assert!(run(&mut camp, &mut m, 12_000, |_, m| total(m, STEAK) == 10));
    assert!(!run(&mut camp, &mut m, 3_000, |_, m| total(m, STEAK) > 10));
    let leave = |m: &mut Mock, n: u32| {
        let over = total(m, STEAK) - n;
        assert_eq!(sub(m.containers.get_mut(&STOCK).unwrap(), STEAK, over), over);
    };
    leave(&mut m, 4);
    assert!(!run(&mut camp, &mut m, 1_000, |_, m| total(m, STEAK) != 4), "still above the mark");
    leave(&mut m, 3);
    assert!(run(&mut camp, &mut m, 12_000, |_, m| total(m, STEAK) == 10));
}

#[test]
fn a_tailor_works_a_bill_and_the_piece_is_a_garment() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Tailor, &mut m);
    camp.colonists[0].outfit.allowed.clear();
    let shirt = &garments::tailor_recipes()[0];
    m.stack_sizes.insert(shirt.output.clone(), 1);
    let (input, n) = shirt.inputs[0].clone();
    stocked(&mut m, &[(input.as_str(), n * 2)]);
    let id = bill(&mut camp, &m, Bench::Tailor, &shirt.output, BillMode::DoXTimes(2));
    assert!(run(&mut camp, &mut m, 12_000, |c, m| made(c, id) && total(m, &shirt.output) == 2), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(camp.recent.made.as_ref().map(|x| x.item.clone()), Some(shirt.output.clone()));
}

#[test]
fn a_smith_works_a_bill_once_the_research_is_done() {
    let mut m = Mock::default();
    m.making = vec![Candidate { recipe: recipe(&[("minecraft:iron_ingot", 3), (STICK, 2)], "minecraft:iron_pickaxe", 1), station: Station::Table }];
    m.stack_sizes.insert("minecraft:iron_pickaxe".into(), 1);
    let mut camp = shop(1, Work::Smith, &mut m);
    stocked(&mut m, &[("minecraft:iron_ingot", 6), (STICK, 4)]);
    let id = bill(&mut camp, &m, Bench::Smith, "minecraft:iron_pickaxe", BillMode::DoXTimes(2));
    assert!(jobs(&mut camp, &m).is_empty());
    camp.research.grant("Metallurgy");
    assert!(run(&mut camp, &mut m, 12_000, |c, m| made(c, id) && total(m, "minecraft:iron_pickaxe") == 2), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
}

#[test]
fn a_smith_makes_a_part_at_the_fabrication_bench() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Smith, &mut m);
    let leg = "foundry_settlements:peg_leg";
    stocked(&mut m, &[(STICK, 12), ("minecraft:leather", 2)]);
    let id = bill(&mut camp, &m, Bench::Fabrication, leg, BillMode::DoXTimes(2));
    assert!(run(&mut camp, &mut m, 12_000, |c, m| made(c, id) && in_stock(m, leg) == 2), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
    let arm = bill(&mut camp, &m, Bench::Fabrication, "foundry_settlements:bionic_arm", BillMode::DoXTimes(1));
    assert!(jobs(&mut camp, &m).is_empty());
    assert!(camp.bill_state(camp.bills.get(arm).unwrap()).to_string().contains("research"));
}

#[test]
fn a_crafter_leaves_the_product_on_the_floor_when_told_to() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    stocked(&mut m, &[(OAK, 6)]);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoXTimes(3));
    camp.bills.get_mut(id).unwrap().output_mode = OutputMode::DropOnFloor;
    assert!(run(&mut camp, &mut m, 12_000, |c, m| made(c, id) && m.loose.iter().any(|l| l.item == STICK && l.count == 12)), "{:?} {}", m.loose, camp.colonists[0].status);
    assert_eq!(in_stock(&m, STICK), 0);
}

#[test]
fn a_bill_suspended_midway_uses_nothing_up() {
    let mut m = Mock::default();
    let mut camp = shop(1, Work::Cook, &mut m);
    stocked(&mut m, &[(BEEF, 8), ("minecraft:coal", 1)]);
    let id = bill(&mut camp, &m, Bench::Cook, STEAK, BillMode::DoForever);
    let gathered = |_: &Camp, m: &Mock| m.cargo.values().any(|c| c.get(BEEF) == Some(&8));
    assert!(run(&mut camp, &mut m, 4_000, gathered));
    camp.bills.get_mut(id).unwrap().suspended = true;
    assert!(run(&mut camp, &mut m, 6_000, |_, m| in_stock(m, BEEF) == 8));
    assert_eq!((total(&m, STEAK), total(&m, "minecraft:coal")), (0, 1));
}

// ---- the window

#[test]
fn the_window_adds_a_bill_and_sets_all_of_it() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(2, Work::Craft, &mut m);
    let press = |c: &mut Camp, click: BillClick, right: bool| screens::apply(c, Screen::Bills(None), &Click::Bill(click), right);
    let add = BillClick::Add { bench: Bench::Craft, item: STICK.into() };
    assert_eq!(press(&mut camp, add.clone(), false), Some(Screen::Bill(1)));
    assert_eq!(press(&mut camp, add, false), Some(Screen::Bill(2)));
    press(&mut camp, BillClick::Add { bench: Bench::Craft, item: "minecraft:bedrock".into() }, false);
    assert_eq!(camp.bills.list.len(), 2, "only what the page offers");
    let id = 2;
    press(&mut camp, BillClick::Count { id }, false);
    assert_eq!(camp.bills.get(id).unwrap().mode, BillMode::DoXTimes(2));
    press(&mut camp, BillClick::Mode { id }, false);
    (0..8).for_each(|_| { press(&mut camp, BillClick::Count { id }, false); });
    press(&mut camp, BillClick::Pause { id }, false);
    press(&mut camp, BillClick::Unpause { id }, false);
    assert_eq!(camp.bills.get(id).unwrap().mode, until(10, 2));
    (0..20).for_each(|_| { press(&mut camp, BillClick::Unpause { id }, false); });
    assert_eq!(camp.bills.get(id).unwrap().mode, until(10, 9), "it goes on below the target");
    press(&mut camp, BillClick::Count { id }, true);
    assert_eq!(camp.bills.get(id).unwrap().mode, until(9, 8));
    press(&mut camp, BillClick::MinSkill { id }, false);
    press(&mut camp, BillClick::MaxSkill { id }, true);
    press(&mut camp, BillClick::Worker { id }, false);
    press(&mut camp, BillClick::Radius { id }, false);
    press(&mut camp, BillClick::Output { id }, false);
    press(&mut camp, BillClick::Suspend { id }, false);
    press(&mut camp, BillClick::Ingredient { id, item: BIRCH.into() }, false);
    press(&mut camp, BillClick::Move { id, up: true }, false);
    let first = camp.colonists[0].id;
    let b = &camp.bills.list[0];
    assert_eq!((b.id, b.min_skill, b.max_skill, b.assigned_worker, b.suspended), (id, 1, 9, Some(first), true));
    assert_eq!((b.output_mode, b.allowed_ingredients.radius, b.allowed_ingredients.deny.contains(BIRCH)), (OutputMode::DropOnFloor, Some(8), true));
    camp.plan(&m);
    let owner = camp.owner;
    for screen in [Screen::Bills(None), Screen::Bills(Some(Bench::Craft)), Screen::BillAdd(Bench::Tailor), Screen::Bill(id)] {
        assert!(build::view(&camp, screen, owner, &Live::default(), 0).is_some(), "{screen:?}");
    }
    assert_eq!(press(&mut camp, BillClick::Delete { id }, false), Some(Screen::Bills(Some(Bench::Craft))));
    assert!(camp.bills.get(id).is_none() && build::view(&camp, Screen::Bill(id), owner, &Live::default(), 0).is_none());
}

#[test]
fn only_those_who_may_manage_bills_change_them() {
    let mut m = Mock::default();
    sticks(&mut m);
    let mut camp = shop(1, Work::Craft, &mut m);
    let id = bill(&mut camp, &m, Bench::Craft, STICK, BillMode::DoXTimes(2));
    let press = Click::Bill(BillClick::Count { id });
    for click in [BillClick::Add { bench: Bench::Cook, item: STEAK.into() }, BillClick::Move { id, up: true }, BillClick::Delete { id }, BillClick::Suspend { id }] {
        assert_eq!(screens::click_needs(&Click::Bill(click)), Some(Right::ManageBills));
    }
    assert_eq!(screens::click_needs(&Click::Open(Screen::Bill(id))), None, "anyone let in may look");
    let ranks = [(1, Rank::Officer), (2, Rank::Member), (3, Rank::Friend), (4, Rank::Visitor)];
    for (player, rank) in ranks {
        camp.permissions.set_rank(player, rank);
    }
    let may = |c: &Camp, player: u128| c.can(player, Right::ManageBills);
    assert!(may(&camp, camp.owner) && may(&camp, 1) && !may(&camp, 3) && !may(&camp, 4) && !may(&camp, 99));
    let enabled = |c: &Camp, who: u128| {
        let (view, t) = build::view(c, Screen::Bill(id), who, &Live::default(), 0).unwrap();
        let crate::core::ui::view::Body::Bench(paper) = view.body else { panic!("not a sheet") };
        let at = t.rows.iter().position(|x| *x == press).unwrap();
        matches!(&paper.rows[at], crate::core::ui::paper::Row::Goods { buttons, .. } if buttons.iter().all(|b| b.enabled))
    };
    assert!(enabled(&camp, camp.owner) && enabled(&camp, 1) && !enabled(&camp, 3) && !enabled(&camp, 4));
    // The owner can take the right from the members, and hand it to the friends.
    let member = may(&camp, 2);
    let toggle = |c: &mut Camp, rank: Rank| { screens::apply(c, Screen::Permissions(0), &Click::PermToggle { rank: rank.id() as u8, action: Right::ManageBills as u8 }, false); };
    toggle(&mut camp, Rank::Member);
    toggle(&mut camp, Rank::Friend);
    assert_eq!(may(&camp, 2), !member);
    assert_eq!(enabled(&camp, 2), !member);
    assert!(enabled(&camp, 3));
}
