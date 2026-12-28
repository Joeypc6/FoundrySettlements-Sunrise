//! Gear a colonist picks up goes to stock: what it keeps is what it wears, its work's tools, the weapon it
//! switches to and that weapon's arrows.

use super::*;
use crate::core::camp::TaskKind;

const SWORD: &str = "minecraft:iron_sword";
const PLATE: &str = "minecraft:iron_chestplate";
const LEATHER: &str = "minecraft:leather_chestplate";
const BOW: &str = "minecraft:bow";
const ARROW: &str = "minecraft:arrow";

fn carry(m: &mut Mock, camp: &Camp, i: usize, item: &str, n: u32) {
    add(m.cargo.entry(camp.colonists[i].id).or_default(), item, n);
}

fn wear(m: &mut Mock, camp: &Camp, i: usize, slot: Slot, item: &str) {
    m.equipment.entry(camp.colonists[i].id).or_default().insert(slot, item.into());
}

fn carried(m: &Mock, camp: &Camp, i: usize, item: &str) -> u32 {
    m.cargo.get(&camp.colonists[i].id).and_then(|c| c.get(item)).copied().unwrap_or(0)
}

fn worn<'a>(m: &'a Mock, camp: &Camp, i: usize, slot: Slot) -> Option<&'a str> {
    m.equipment.get(&camp.colonists[i].id).and_then(|c| c.get(&slot)).map(String::as_str)
}

fn stored(m: &Mock, item: &str) -> u32 {
    m.containers[&STOCK].get(item).copied().unwrap_or(0)
}

fn depositing(camp: &Camp) -> bool {
    matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Deposit))
}

#[test]
fn looted_armour_and_a_sword_go_to_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    wear(&mut m, &camp, 0, Slot::Chest, PLATE);
    carry(&mut m, &camp, 0, PLATE, 2);
    carry(&mut m, &camp, 0, SWORD, 2);
    carry(&mut m, &camp, 0, BOW, 1);
    carry(&mut m, &camp, 0, ARROW, 5);
    assert!(run(&mut camp, &mut m, 600, |_, m| stored(m, PLATE) == 2 && stored(m, SWORD) == 2 && stored(m, BOW) == 1 && stored(m, ARROW) == 5));
    assert_eq!(worn(&m, &camp, 0, Slot::Chest), Some(PLATE));
    assert!(m.cargo[&camp.colonists[0].id].values().all(|&n| n == 0));
}

#[test]
fn a_spare_piece_is_taken_once_by_somebody_who_wears_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    wear(&mut m, &camp, 0, Slot::Chest, PLATE);
    carry(&mut m, &camp, 0, PLATE, 1);
    assert!(run(&mut camp, &mut m, 900, |c, m| worn(m, c, 1, Slot::Chest) == Some(PLATE)));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(worn(&m, &camp, 1, Slot::Chest), Some(PLATE));
    assert_eq!(worn(&m, &camp, 0, Slot::Chest), Some(PLATE));
    assert_eq!((stored(&m, PLATE), carried(&m, &camp, 0, PLATE), carried(&m, &camp, 1, PLATE)), (0, 0, 0));
}

#[test]
fn better_armour_is_put_on_and_the_old_piece_goes_to_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    wear(&mut m, &camp, 0, Slot::Chest, LEATHER);
    carry(&mut m, &camp, 0, PLATE, 1);
    assert!(run(&mut camp, &mut m, 600, |c, m| worn(m, c, 0, Slot::Chest) == Some(PLATE) && stored(m, LEATHER) == 1));
    run(&mut camp, &mut m, 400, |_, _| false);
    assert_eq!((worn(&m, &camp, 0, Slot::Chest), stored(&m, LEATHER), stored(&m, PLATE)), (Some(PLATE), 1, 0));
}

#[test]
fn a_bow_holder_keeps_one_sidearm_and_a_bundle_of_arrows() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    wear(&mut m, &camp, 0, Slot::MainHand, BOW);
    carry(&mut m, &camp, 0, SWORD, 2);
    carry(&mut m, &camp, 0, ARROW, 40);
    assert!(run(&mut camp, &mut m, 600, |_, m| stored(m, SWORD) == 1 && stored(m, ARROW) == 40 - 16));
    assert_eq!((carried(&m, &camp, 0, SWORD), carried(&m, &camp, 0, ARROW)), (1, 16));
}

#[test]
fn a_stowed_bow_stays_while_the_blade_is_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    wear(&mut m, &camp, 0, Slot::MainHand, SWORD);
    m.stowed_ranged.insert(id, BOW.into());
    carry(&mut m, &camp, 0, BOW, 1);
    carry(&mut m, &camp, 0, "minecraft:stone_sword", 1);
    let unwanted = camp.unwanted_cargo(0, &m);
    assert_eq!(unwanted.keys().collect::<Vec<_>>(), ["minecraft:stone_sword"]);
}

#[test]
fn a_drafted_colonist_with_empty_hands_keeps_a_blade_and_a_bow() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].drafted = true;
    for item in [SWORD, "minecraft:stone_sword", BOW] {
        carry(&mut m, &camp, 0, item, 1);
    }
    carry(&mut m, &camp, 0, ARROW, 8);
    let unwanted = camp.unwanted_cargo(0, &m);
    assert_eq!(unwanted.keys().collect::<Vec<_>>(), ["minecraft:stone_sword"]);
}

#[test]
fn a_worker_keeps_one_of_each_tool_of_its_work() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hired = Some(Work::Mine);
    wear(&mut m, &camp, 0, Slot::MainHand, "minecraft:iron_pickaxe");
    for item in ["minecraft:stone_pickaxe", "minecraft:iron_shovel", "minecraft:wooden_shovel", "minecraft:iron_hoe"] {
        carry(&mut m, &camp, 0, item, 1);
    }
    let unwanted = camp.unwanted_cargo(0, &m);
    assert_eq!(unwanted.keys().collect::<Vec<_>>(), ["minecraft:iron_hoe", "minecraft:stone_pickaxe", "minecraft:wooden_shovel"]);
}

#[test]
fn a_prisoner_keeps_its_gear() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    carry(&mut m, &camp, 0, PLATE, 2);
    carry(&mut m, &camp, 0, SWORD, 2);
    assert!(camp.unwanted_cargo(0, &m).is_empty());
}

#[test]
fn without_a_store_the_gear_stays_and_no_trip_is_planned() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.zones.clear();
    wear(&mut m, &camp, 0, Slot::Chest, PLATE);
    carry(&mut m, &camp, 0, PLATE, 1);
    assert!(!run(&mut camp, &mut m, 400, |c, _| depositing(c)));
    assert_eq!(carried(&m, &camp, 0, PLATE), 1);
}

#[test]
fn a_full_store_is_not_tried_forever() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.full.push(STOCK);
    wear(&mut m, &camp, 0, Slot::Chest, PLATE);
    carry(&mut m, &camp, 0, PLATE, 1);
    let mut trips = 0;
    let mut was = false;
    for _ in 0..800 {
        camp.tick(&mut m);
        trips += u32::from(depositing(&camp) && !was);
        was = depositing(&camp);
        m.advance();
    }
    assert!(trips <= 2 && !was, "{trips} trips");
    assert_eq!(carried(&m, &camp, 0, PLATE), 1);
    m.full.clear();
    assert!(run(&mut camp, &mut m, 3000, |_, m| stored(m, PLATE) == 1), "stored once there is room");
}

#[test]
fn tainted_clothes_are_a_line_on_the_mood_page_with_their_number() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let line = |c: &Camp| c.colonists[0].mood_lines(0).into_iter().find(|(l, _)| l.to_english() == "Tainted clothes").map(|(_, v)| v);
    wear(&mut m, &camp, 0, Slot::Chest, PLATE);
    m.tainted_slots.insert((id, Slot::Chest));
    assert!(run(&mut camp, &mut m, 500, |c, _| line(c) == Some(crate::core::garments::TAINTED_MOOD)), "{:?}", line(&camp));
    m.tainted_slots.clear();
    assert!(run(&mut camp, &mut m, 500, |c, _| line(c).is_none()), "{:?}", line(&camp));
}

#[test]
fn a_hunter_with_a_blade_that_is_no_sword_does_not_go_for_one() {
    use crate::core::jobs::{Action, Detail, Job};
    let hunt = Job { key: JobKey::Hunt { target: 1 }, at: [0, 64, 0], urgent: false, detail: Detail::Hunt { kind: "cow".into() } };
    for (held, carried, goes) in [(Some("minecraft:iron_axe"), None, false), (None, Some("minecraft:iron_axe"), false), (None, None, true)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.rt.stockpiles.push(STOCK);
        stock(&mut m, SWORD, 1);
        camp.colonists[0].hired = Some(Work::Hunt);
        if let Some(item) = held {
            wear(&mut m, &camp, 0, Slot::MainHand, item);
        }
        if let Some(item) = carried {
            carry(&mut m, &camp, 0, item, 1);
        }
        let task = camp.stage_job(0, &hunt, &m, 0).unwrap();
        assert_eq!(task.stages.iter().any(|s| matches!(s.action, Action::Take { .. })), goes, "{held:?} {carried:?}");
    }
}

#[test]
fn a_defender_keeps_its_blade_while_there_are_threats() {
    use crate::core::hostility::Response;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    carry(&mut m, &camp, 0, SWORD, 1);
    assert!(camp.unwanted_cargo(0, &m).contains_key(SWORD), "handed in in peacetime");
    camp.rt.threats.push(Creature { handle: 7, hostile: true, ..Default::default() });
    assert!(camp.unwanted_cargo(0, &m).is_empty());
    camp.colonists[0].response = Some(Response::Flee);
    assert!(camp.unwanted_cargo(0, &m).contains_key(SWORD), "one who runs has no use for it");
}

#[test]
fn a_tainted_tool_in_the_hand_is_not_tainted_clothes() {
    let after = |tainted: bool| {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        wear(&mut m, &camp, 0, Slot::MainHand, "minecraft:iron_pickaxe");
        if tainted {
            m.tainted_slots.insert((id, Slot::MainHand));
        }
        // The first tick runs the mood pass, before the hand can change.
        camp.tick(&mut m);
        assert_eq!(m.equipment[&id].get(&Slot::MainHand).map(String::as_str), Some("minecraft:iron_pickaxe"));
        let line = camp.colonists[0].mood_lines(0).into_iter().any(|(l, _)| l.to_english() == "Tainted clothes");
        (line, camp.colonists[0].mood)
    };
    assert_eq!(after(true), after(false));
}
