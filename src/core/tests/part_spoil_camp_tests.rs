//! TS4 at camp level: parts are carried in a Sim's hand and set down as blocks, never stored, they rot in
//! the hands at 4x, move to a freezer cell, stink when rotten, and the operations take them from hand or block.

use super::*;
use crate::core::icebox::{self, IceBox, IceKind};
use crate::core::jobs::{Action, Detail, JobKey};
use crate::core::part_spoil::{self, HeldPart, PartSource, PlacedPart};
use crate::core::rooms::{Hint, Role, Room, Stats};
use crate::core::temperature::Thermal;
use std::collections::HashSet;

const HEART: &str = "foundry_settlements:part_heart";
const BOX: Pos = [12, 64, 10];
const FLOOR: Pos = [4, 64, 4];

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 5.5]);
    camp.plan(&m);
    (m, camp)
}

fn cold_box(m: &mut Mock, camp: &mut Camp, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: icebox::ICE_BOX.into(), mature: false });
    m.containers.insert(at, Counts::new());
    camp.freezer.boxes.push(IceBox { pos: at, kind: Some(IceKind::Packed), left: 10_000, queued: 0 });
    camp.rt.stockpiles.push(at);
}

fn row(pos: Pos, rot: f32, last: u64) -> PlacedPart {
    PlacedPart { pos, item: HEART.into(), hp: 1.0, rot, last, owner: None }
}

fn freezer_room(inside: Pos, t_c: f32) -> Room {
    let cells: HashSet<Pos> = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |z| (0..3).map(move |y| [inside[0] + x, inside[1] + y, inside[2] + z]))).collect();
    Room {
        building: 1,
        role: Role::Room,
        cells: cells.into(),
        floor: 9,
        doors: vec![],
        beds: vec![],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Stats::default(),
        hint: Hint::default(),
        min: [inside[0] - 1, inside[1], inside[2] - 1],
        max: [inside[0] + 1, inside[1] + 2, inside[2] + 1],
        t_c: Some(t_c),
        thermal: Thermal::default(),
    }
}

#[test]
fn the_world_refuses_a_part_in_any_container() {
    let (mut m, camp) = setup();
    let id = camp.colonists[0].id;
    add(m.cargo.entry(id).or_default(), HEART, 1);
    assert!(m.put(id, STOCK, Face::Up, HEART, 1).is_err(), "no stockpile takes a part");
    assert_eq!(m.containers[&STOCK].get(HEART), None);
}

#[test]
fn a_hand_holds_a_part_then_sets_it_down_as_a_block_and_picks_it_up_again() {
    let (mut m, mut camp) = setup();
    m.blocks.insert([FLOOR[0], FLOOR[1] - 1, FLOOR[2]], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    camp.colonists[0].hand = Some(HeldPart::new(HEART, 0.8, 0.3, m.time));
    let t = m.time;
    assert_eq!(camp.do_place_part(0, &mut m, FLOOR, t), Ok(true));
    assert!(camp.colonists[0].hand.is_none());
    assert_eq!(m.blocks[&FLOOR].id(), Some("foundry_settlements:placed_part_heart"));
    let rows = m.placed_parts();
    assert_eq!(rows.len(), 1);
    assert!((rows[0].rot - 0.3).abs() < 1e-6 && (rows[0].hp - 0.8).abs() < 1e-6);
    // taking it back: the block goes, the hand has it with the rot
    let t = m.time;
    assert_eq!(camp.do_take_part(0, &mut m, FLOOR, t), Ok(true));
    let held = camp.colonists[0].hand.clone().unwrap();
    assert_eq!(held.item, HEART);
    assert!((held.rot - 0.3).abs() < 1e-6);
    assert_eq!(m.blocks[&FLOOR], BlockView::Air);
    assert!(m.placed_parts().is_empty());
    // a full hand takes no second part
    m.part_book.push(row([6, 64, 6], 0.0, m.time));
    m.blocks.insert([6, 64, 6], BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
    let t = m.time;
    assert!(camp.do_take_part(0, &mut m, [6, 64, 6], t).is_err());
}

#[test]
fn a_part_cannot_stand_on_a_part_or_in_the_air_or_over_the_cap() {
    let (mut m, mut camp) = setup();
    camp.colonists[0].hand = Some(HeldPart::new(HEART, 1.0, 0.0, m.time));
    m.blocks.insert(FLOOR, BlockView::Block { id: "minecraft:stone".into(), mature: false });
    let t = m.time;
    assert!(camp.do_place_part(0, &mut m, FLOOR, t).is_err(), "occupied cell");
    assert!(camp.colonists[0].hand.is_some(), "the part stays in the hand");
    for k in 0..part_spoil::MAX_PLACED {
        m.part_book.push(row([100 + k as i32, 64, 0], 0.0, m.time));
    }
    let t = m.time;
    assert!(camp.do_place_part(0, &mut m, [5, 64, 5], t).is_err(), "the cap");
}

#[test]
fn a_hand_rots_a_part_four_times_faster_and_freezing_stops_it() {
    let (mut m, mut camp) = setup();
    camp.colonists[0].hand = Some(HeldPart::new(HEART, 1.0, 0.0, m.time));
    m.time += part_spoil::PASS;
    let t = m.time;
    camp.step_hands(&mut m, t);
    let rot = camp.colonists[0].hand.as_ref().unwrap().rot;
    let want = 4.0 * part_spoil::PASS as f32 / 96_000.0;
    assert!((rot - want).abs() < 1e-5, "{rot} vs {want}");
    // into a freezer room: no more
    camp.rt.rooms.rooms.push(freezer_room([4, 64, 5], -6.0));
    m.time += part_spoil::PASS * 10;
    let t = m.time;
    camp.step_hands(&mut m, t);
    assert!((camp.colonists[0].hand.as_ref().unwrap().rot - rot).abs() < 1e-6, "frozen in a freezer room");
}

#[test]
fn a_rotten_part_in_the_hand_is_a_bad_thought() {
    let (mut m, mut camp) = setup();
    camp.colonists[0].hand = Some(HeldPart::new(HEART, 1.0, 0.99, m.time));
    m.time += 3_000;
    let t = m.time;
    camp.step_hands(&mut m, t);
    assert!(camp.colonists[0].hand.as_ref().unwrap().rot >= 1.0);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "carrying_rot"));
}

#[test]
fn a_rotten_part_stinks_at_a_quarter_to_colonists_near_it() {
    let (mut m, mut camp) = setup();
    m.part_book.push(row([4, 64, 6], 1.2, m.time));
    assert_eq!(camp.stink_sources(&m), vec![([4, 64, 6], part_spoil::STINK_STRENGTH)]);
    camp.stink_pass(&m, m.time);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "rot_stink"));
    // a fresh part does not
    let (mut m2, mut camp2) = setup();
    m2.part_book.push(row([4, 64, 6], 0.2, m2.time));
    camp2.stink_pass(&m2, m2.time);
    assert!(camp2.colonists[0].thoughts.list.iter().all(|t| t.key != "rot_stink"));
}

#[test]
fn a_fresh_part_on_the_floor_is_carried_to_the_cell_over_a_cold_ice_box() {
    let (mut m, mut camp) = setup();
    cold_box(&mut m, &mut camp, BOX);
    m.part_book.push(row(FLOOR, 0.1, m.time));
    m.blocks.insert(FLOOR, BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    let job = board.iter().find(|j| matches!(j.key, JobKey::ChillPart { .. })).expect("a chill job");
    assert_eq!(job.key, JobKey::ChillPart { from: PartSource::Block(FLOOR), to: [BOX[0], BOX[1] + 1, BOX[2]] });
    assert!(matches!(job.detail, Detail::ChillPart { .. }));
    let mut stages = Vec::new();
    camp.stage_chill_part(PartSource::Block(FLOOR), [BOX[0], BOX[1] + 1, BOX[2]], &m, &mut stages).unwrap();
    assert!(matches!(stages[0].action, Action::TakePart { pos: FLOOR }) && matches!(stages[1].action, Action::PlacePart { .. }));
}

#[test]
fn a_part_that_is_already_cold_or_rotten_is_not_moved() {
    let (mut m, mut camp) = setup();
    cold_box(&mut m, &mut camp, BOX);
    let on_box = [BOX[0], BOX[1] + 1, BOX[2]];
    m.part_book.push(row(on_box, 0.1, m.time));
    m.blocks.insert(on_box, BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
    m.part_book.push(row(FLOOR, 1.5, m.time));
    m.blocks.insert(FLOOR, BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert!(board.iter().all(|j| !matches!(j.key, JobKey::ChillPart { .. })), "{board:?}");
}

#[test]
fn no_freezer_cell_raises_one_complaint_instead() {
    let (mut m, mut camp) = setup();
    m.part_book.push(row(FLOOR, 0.1, m.time));
    m.blocks.insert(FLOOR, BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert!(board.iter().all(|j| !matches!(j.key, JobKey::ChillPart { .. })));
    assert!(!camp.modules.board.list(crate::core::modules::Scope::Kind(crate::core::modules::RequestKind::Item)).is_empty(), "a request for an ice box");
}

#[test]
fn a_part_item_on_the_ground_is_never_collected_into_a_stockpile() {
    let (mut m, mut camp) = setup();
    m.loose.push(Loose { handle: 5, item: HEART.into(), count: 1, pos: [3.5, 64.0, 3.5] });
    camp.plan(&m);
    let mut board = Vec::new();
    camp.plan_collecting(&m, &mut board);
    assert!(board.is_empty(), "{board:?}");
}

#[test]
fn a_part_stores_cold_only_in_a_freezer() {
    let (mut m, mut camp) = setup();
    assert_eq!(camp.part_storage(STOCK), crate::core::body::Storage::Container);
    cold_box(&mut m, &mut camp, BOX);
    assert_eq!(camp.part_storage(BOX), crate::core::body::Storage::Cold);
    assert_eq!(camp.part_storage([BOX[0], BOX[1] + 1, BOX[2]]), crate::core::body::Storage::Cold, "on top of the active box");
    camp.rt.rooms.rooms.push(freezer_room([30, 64, 30], -5.0));
    assert_eq!(camp.part_storage([30, 64, 30]), crate::core::body::Storage::Cold, "in a freezer room");
    camp.rt.rooms.rooms.push(freezer_room([40, 64, 40], 15.0));
    assert_eq!(camp.part_storage([40, 64, 40]), crate::core::body::Storage::Container, "a warm room is no freezer");
}

#[test]
fn an_install_part_must_be_fresh_enough_and_comes_from_a_block_or_a_hand() {
    let (mut m, camp) = setup();
    m.part_book.push(row(FLOOR, 0.95, m.time));
    assert!(camp.free_parts(&m, HEART, part_spoil::INSTALL_MAX_ROT).is_empty(), "0.95 is over 0.9");
    m.part_book.push(row([6, 64, 6], 0.5, m.time));
    assert_eq!(camp.free_parts(&m, HEART, part_spoil::INSTALL_MAX_ROT).len(), 1);
    assert!(camp.free_parts(&m, "foundry_settlements:part_lung", 1.0).is_empty(), "another kind");
}

#[test]
fn a_hand_with_a_part_saves_and_loads() {
    let (m, mut camp) = setup();
    camp.colonists[0].hand = Some(HeldPart::new(HEART, 0.7, 0.4, m.time));
    let text = crate::core::camp::encode_all(&[camp]);
    let back = crate::core::camp::decode_all(&text).unwrap();
    let held = back[0].colonists[0].hand.clone().unwrap();
    assert_eq!((held.item.as_str(), held.hp, held.rot), (HEART, 0.7, 0.4));
}

#[test]
fn placed_parts_are_decor_in_a_room_and_a_rotten_one_costs_beauty_and_cleanliness() {
    use crate::core::rooms::{Cls, Item};
    assert!(matches!(crate::core::rooms::classify("foundry_settlements:placed_part_heart"), Cls::Furn(Item::Decor)));
    assert!(matches!(crate::core::rooms::classify(part_spoil::ROTTEN_BLOCK), Cls::Furn(Item::Decor)));
    assert_eq!(crate::core::beauty::cleanliness_of(part_spoil::ROTTEN_BLOCK), part_spoil::ROTTEN_CLEANLINESS);
    assert_eq!(crate::core::beauty::cleanliness_of("foundry_settlements:placed_part_heart"), 0.0);
}
