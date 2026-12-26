//! TS3 at camp level: the ice box is a stockpile container whose ice is not stock, it burns and is
//! refilled by haulers through the board, a freezer room counts, and parts move into freezers.

use super::*;
use crate::core::icebox::{self, ICE_BOX, IceBox, IceKind};
use crate::core::jobs::{Action, Detail, JobKey};
use crate::core::modules::{RequestKind, RequestSource, Scope};
use crate::core::part_spoil;
use crate::core::rooms::{Hint, Role, Room, Stats};
use crate::core::temperature::Thermal;
use std::collections::HashSet;

const BOX: Pos = [12, 64, 10];
const FAR_BOX: Pos = [20, 64, 10];
const PACKED: &str = "minecraft:packed_ice";

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, [60.0, 64.0, 60.0]);
    place_box(&mut m, BOX);
    camp.plan(&m);
    (m, camp)
}

fn place_box(m: &mut Mock, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: ICE_BOX.into(), mature: false });
    m.containers.insert(at, Counts::new());
}

/// A cold room (t_c given) around `inside`.
fn room_at(inside: Pos, t_c: f32) -> Room {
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

fn pass(camp: &mut Camp, m: &mut Mock) {
    m.time += icebox::PASS;
    camp.step_iceboxes(m);
}

fn ask_open(camp: &Camp, pos: Pos) -> Option<u32> {
    camp.modules.board.list(Scope::From(RequestSource::Station(pos))).first().map(|r| r.qty)
}

#[test]
fn the_box_is_a_stockpile_but_its_ice_is_not_stock() {
    let (mut m, camp) = setup();
    assert!(camp.rt.stockpiles.contains(&BOX), "{:?}", camp.rt.stockpiles);
    assert!(camp.is_icebox(BOX));
    add(m.containers.get_mut(&BOX).unwrap(), PACKED, 3);
    add(m.containers.get_mut(&STOCK).unwrap(), PACKED, 2);
    assert_eq!(camp.stock(&m, PACKED), 2, "only the ice in the plain stockpile counts");
    add(m.containers.get_mut(&BOX).unwrap(), "minecraft:bread", 5);
    assert_eq!(camp.stock(&m, "minecraft:bread"), 5, "food in the box is stock");
}

#[test]
fn a_box_with_ice_burns_one_and_becomes_a_freezer_then_goes_dry() {
    let (mut m, mut camp) = setup();
    assert!(!camp.is_freezer(BOX));
    add(m.containers.get_mut(&BOX).unwrap(), PACKED, 1);
    pass(&mut camp, &mut m);
    assert!(camp.is_freezer(BOX), "ice burns");
    assert_eq!(m.containers[&BOX].get(PACKED), None, "the item was consumed");
    assert_eq!(camp.freezer.at(BOX).unwrap().kind, Some(IceKind::Packed));
    assert_eq!(camp.container_temp(&m, BOX), Some(-4.0));
    for _ in 0..400 {
        pass(&mut camp, &mut m);
    }
    assert!(!camp.is_freezer(BOX), "the ice ran out");
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.icebox_dry"));
}

#[test]
fn the_pass_follows_the_clock_not_the_call_count() {
    let (mut m, mut camp) = setup();
    add(m.containers.get_mut(&BOX).unwrap(), PACKED, 2);
    pass(&mut camp, &mut m);
    let left = camp.freezer.at(BOX).unwrap().left;
    camp.step_iceboxes(&mut m);
    camp.step_iceboxes(&mut m);
    assert_eq!(camp.freezer.at(BOX).unwrap().left, left, "no time passed: no burn");
    pass(&mut camp, &mut m);
    assert_eq!(camp.freezer.at(BOX).unwrap().left, left - 120);
}

#[test]
fn a_freezer_room_counts_and_outdoors_does_not() {
    let (m, mut camp) = setup();
    let _ = m;
    camp.rt.rooms.rooms.push(room_at(STOCK, -2.0));
    assert!(camp.is_freezer(STOCK), "a roofed room at -2 C");
    camp.rt.rooms.rooms[0].t_c = Some(0.0);
    assert!(!camp.is_freezer(STOCK), "0 C is not below 0");
    camp.rt.rooms.rooms.clear();
    assert!(!camp.is_freezer(STOCK), "no room: outdoors is never a freezer");
    // A dry ice box in a freezing room is not a freezer: only its own ice counts.
    camp.rt.rooms.rooms.push(room_at(BOX, -8.0));
    assert!(!camp.is_freezer(BOX));
}

#[test]
fn low_boxes_ask_for_ice_and_a_hauler_job_delivers_it() {
    let (mut m, mut camp) = setup();
    pass(&mut camp, &mut m);
    assert_eq!(ask_open(&camp, BOX), Some(4), "an empty box asks for 4 ice");
    let r = camp.modules.board.list(Scope::Kind(RequestKind::Item))[0].clone();
    assert_eq!(r.item, PACKED);
    // No ice in stock: no job, the request stays.
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert!(board.is_empty());
    assert!(ask_open(&camp, BOX).is_some());
    // Ice in the stockpile: a Supply job; its stages take it and put it in the box.
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:blue_ice", 6);
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].key, JobKey::Supply { station: BOX, item: "minecraft:blue_ice".into() }, "the best ice goes first");
    assert_eq!(board[0].detail, Detail::Supply { item: "minecraft:blue_ice".into(), count: 4 });
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.stage_supply(BOX, "minecraft:blue_ice", 4, &m, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert!(matches!(stages[0].action, Action::Take { from: STOCK, count: 4, .. }));
    assert!(matches!(stages[1].action, Action::Put { to: BOX, count: 4, .. }));
    // A delivery of 4 closes the request on the next pass.
    m.containers.get_mut(&STOCK).unwrap().clear();
    add(m.containers.get_mut(&BOX).unwrap(), "minecraft:blue_ice", 4);
    pass(&mut camp, &mut m);
    assert_eq!(ask_open(&camp, BOX), None, "stocked: the request closed");
    assert!(camp.freezer.at(BOX).unwrap().cold(), "and the box started burning");
}

#[test]
fn the_request_follows_a_box_that_is_gone() {
    let (mut m, mut camp) = setup();
    pass(&mut camp, &mut m);
    assert!(ask_open(&camp, BOX).is_some());
    m.blocks.remove(&BOX);
    m.containers.remove(&BOX);
    camp.plan(&m);
    assert!(!camp.is_icebox(BOX));
    pass(&mut camp, &mut m);
    assert_eq!(ask_open(&camp, BOX), None);
}

#[test]
fn starved_haulers_get_the_thought_after_half_a_day() {
    let (mut m, mut camp) = setup();
    camp.colonists[0].priorities = crate::core::Priorities::starting();
    pass(&mut camp, &mut m);
    assert!(camp.colonists[0].thoughts.list.iter().all(|t| t.key != "no_ice"));
    m.time += icebox::STARVE_TICKS;
    pass(&mut camp, &mut m);
    let hauler = camp.colonists[0].priorities.get(Work::Haul).is_some();
    assert_eq!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "no_ice"), hauler);
}

/// A fresh heart standing on the floor at `at` (TS4: a part is a block, never in a chest).
fn floor_part(m: &mut Mock, at: Pos) {
    let heart = body::natural_part_items()[0];
    m.part_book.push(part_spoil::PlacedPart { pos: at, item: heart.into(), hp: 1.0, rot: 0.1, last: m.time, owner: None });
    m.blocks.insert(at, BlockView::Block { id: "foundry_settlements:placed_part_heart".into(), mature: false });
}

#[test]
fn a_part_on_the_floor_moves_to_a_freezer_cell_or_raises_one_complaint_a_day() {
    let (mut m, mut camp) = setup();
    let floor: Pos = [4, 64, 4];
    floor_part(&mut m, floor);
    // No freezer: a complaint, once.
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert!(board.is_empty());
    let asks = |camp: &Camp| camp.modules.board.list(Scope::Kind(RequestKind::Item)).iter().filter(|r| r.item == ICE_BOX).count();
    assert_eq!(asks(&camp), 1);
    camp.plan_freezer(&m, &mut board);
    assert_eq!(asks(&camp), 1, "the same asker raises one");
    // A cold box appears: the part is carried to the cell on top of it.
    place_box(&mut m, FAR_BOX);
    camp.freezer.boxes.push(IceBox { pos: FAR_BOX, kind: Some(IceKind::Packed), left: 10_000, queued: 0 });
    camp.rt.stockpiles.push(FAR_BOX);
    camp.plan_freezer(&m, &mut board);
    let top = [FAR_BOX[0], FAR_BOX[1] + 1, FAR_BOX[2]];
    assert_eq!(board.len(), 1, "{board:?}");
    assert_eq!(board[0].key, JobKey::ChillPart { from: part_spoil::PartSource::Block(floor), to: top });
    assert_eq!(asks(&camp), 0, "the complaint closes once a freezer has room");
    let mut stages = Vec::new();
    camp.stage_chill_part(part_spoil::PartSource::Block(floor), top, &m, &mut stages).unwrap();
    assert!(matches!(stages[0].action, Action::TakePart { pos } if pos == floor) && matches!(stages[1].action, Action::PlacePart { pos } if pos == top));
}

#[test]
fn the_complaint_comes_back_the_next_day_only() {
    let (mut m, mut camp) = setup();
    floor_part(&mut m, [4, 64, 4]);
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    let id = camp.modules.board.list(Scope::Kind(RequestKind::Item))[0].id;
    camp.modules.board.cancel(id, m.time).unwrap();
    m.time += 1000;
    camp.plan_freezer(&m, &mut board);
    assert!(camp.modules.board.list(Scope::Kind(RequestKind::Item)).is_empty(), "not again within a day");
    m.time += icebox::COMPLAIN_EVERY;
    camp.plan_freezer(&m, &mut board);
    assert_eq!(camp.modules.board.list(Scope::Kind(RequestKind::Item)).len(), 1);
}

#[test]
fn hauls_never_put_parts_into_a_dry_container() {
    let (_m, camp) = setup();
    let heart = body::natural_part_items()[0];
    assert_eq!(camp.deposit_dest(heart, CENTER, &[]), None, "no freezer: nowhere to go");
    assert!(camp.deposit_dest("minecraft:bread", CENTER, &[]).is_some());
    let mut cold = camp;
    cold.freezer.boxes.iter_mut().for_each(|b| {
        b.kind = Some(IceKind::Blue);
        b.left = 1000;
    });
    assert_eq!(cold.deposit_dest(heart, CENTER, &[]), None, "TS4: no container takes a part, not even a cold box");
}

#[test]
fn perishable_food_moves_into_a_cold_box_with_ice_and_room() {
    let (mut m, mut camp) = setup();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:beef", 8);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 8);
    add(m.containers.get_mut(&BOX).unwrap(), PACKED, 2);
    pass(&mut camp, &mut m);
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    let chills: Vec<_> = board.iter().filter(|j| matches!(j.key, JobKey::Chill { .. })).collect();
    assert_eq!(chills.len(), 2, "beef (2 days) and bread (4 days) both rot soon: {board:?}");
    assert_eq!(chills[0].key, JobKey::Chill { from: STOCK, to: BOX, item: "minecraft:beef".into() }, "the shortest rot life first");
    // A nearly full box takes none.
    let mut crowd = Counts::new();
    for i in 0..22 {
        add(&mut crowd, &format!("minecraft:thing_{i}"), 1);
    }
    add(&mut crowd, PACKED, 1);
    *m.containers.get_mut(&BOX).unwrap() = crowd;
    let mut board = Vec::new();
    camp.plan_freezer(&m, &mut board);
    assert!(board.iter().all(|j| !matches!(j.key, JobKey::Chill { .. })), "no room to spare: {board:?}");
}

#[test]
fn the_requests_screen_names_the_box() {
    let (mut m, mut camp) = setup();
    pass(&mut camp, &mut m);
    let (view, _) = crate::core::ui::build::view(&camp, crate::core::screens::Screen::Requests, camp.owner, &crate::core::screens::Live::default(), 0).unwrap();
    let crate::core::ui::view::Body::Requests(q) = view.body else { panic!("the requests window") };
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    let who = q.rows[0].who.render(&|k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned));
    assert!(who.starts_with("Ice box at (12 64 10)"), "{who}");
}

#[test]
fn boxes_survive_a_save() {
    let (mut m, mut camp) = setup();
    add(m.containers.get_mut(&BOX).unwrap(), PACKED, 1);
    pass(&mut camp, &mut m);
    let saved = serde_json::to_string(&camp.freezer).unwrap();
    let back: icebox::Freezer = serde_json::from_str(&saved).unwrap();
    assert_eq!(back.boxes, camp.freezer.boxes);
    assert_eq!(back.last, None, "the pass clock is not saved");
    let old: icebox::Freezer = serde_json::from_str("{}").unwrap();
    assert!(old.boxes.is_empty());
}
