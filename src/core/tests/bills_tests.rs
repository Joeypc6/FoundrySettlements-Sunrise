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
    assert!(run(&mut camp, &mut m, 12_000, |_, m| in_stock(m, STEAK) == 10));
    assert!(!run(&mut camp, &mut m, 3_000, |_, m| in_stock(m, STEAK) != 10));
    sub(m.containers.get_mut(&STOCK).unwrap(), STEAK, 6);
    assert!(!run(&mut camp, &mut m, 3_000, |_, m| in_stock(m, STEAK) != 4), "still above the mark");
    sub(m.containers.get_mut(&STOCK).unwrap(), STEAK, 1);
    assert!(run(&mut camp, &mut m, 12_000, |_, m| in_stock(m, STEAK) == 10));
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
