//! Jade's hut card, the block card's toggles and the wounded colonist's line.

use crate::core::Pos;
use crate::core::blueprint;
use crate::core::body::{Damage, Kind, Side};
use crate::core::camp::{Camp, Workplace};
use crate::core::construction;
use crate::core::jade_view::{BlockShow, block_card, health_line, hut_card};
use crate::core::room_info::tests::camp_with_rooms;
use crate::core::rooms::{Hint, scan};
use crate::core::Work;

const HUT: Pos = [20, 64, 20];

fn camp() -> Camp {
    Camp::new(7, "Dawn", [0, 64, 0])
}

fn english(lines: &[crate::core::hall::Txt]) -> Vec<String> {
    lines.iter().map(|l| l.english()).collect()
}

fn order(camp: &mut Camp, name: &str) -> u32 {
    let mut bp = blueprint::workshop();
    bp.name = name.into();
    camp.add_order(bp, HUT, 0, None).unwrap()
}

fn finish(camp: &mut Camp, id: u32) {
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
}

fn baker(camp: &mut Camp, station: Pos) {
    camp.workplaces.push(Workplace { id: 99, work: Work::Cook, tier: 2, origin: HUT, rot: 0, station, upgrading: None, style: None, building: "baker".into() });
}

#[test]
fn hut_block_card_names_building_level_and_workers() {
    let mut camp = camp();
    camp.recruit(11, "Ada", 0).unwrap();
    baker(&mut camp, [21, 64, 20]);
    camp.colonists[0].workplace = Some(99);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Bakery, level 2", "1 of 3 workers Ada"]);
    assert_eq!(hut_card(&camp, HUT)[0].args[0].key, "block.foundry_settlements.hut_baker");
    assert!(hut_card(&camp, [21, 64, 20]).is_empty());
    camp.workplaces[0].upgrading = Some(5);
    assert_eq!(english(&hut_card(&camp, HUT)).last().unwrap(), "Upgrading to level 3");
}

#[test]
fn hut_block_card_replaces_the_station_lines_on_a_shared_block() {
    let mut camp = camp();
    baker(&mut camp, HUT);
    assert_eq!(english(&block_card(&camp, HUT, BlockShow::ALL)), ["Bakery, level 2", "0 of 3 workers "]);
}

#[test]
fn hut_block_card_while_building() {
    let mut camp = camp();
    let id = order(&mut camp, "residence_1");
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence".to_owned(), format!("Waiting for a builder (order #{id})")]);
    assert!(!english(&block_card(&camp, HUT, BlockShow::ALL)).iter().any(|l| l.starts_with("Being built: ")));
}

#[test]
fn residence_card_has_no_staff_line_and_takes_the_highest_level() {
    let mut camp = camp();
    let first = order(&mut camp, "residence_1");
    finish(&mut camp, first);
    let mut second = camp.orders[0].clone();
    second.id = first + 1;
    second.blueprint.name = "residence_2".into();
    second.done = false;
    camp.orders.push(second);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence, level 1".to_owned(), format!("Waiting for a builder (order #{})", first + 1)]);
    finish(&mut camp, first + 1);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence, level 2"]);
    let mut gone = camp.orders[1].clone();
    gone.id = first + 2;
    gone.kind = construction::Kind::Remove;
    camp.orders.push(gone);
    assert!(hut_card(&camp, HUT).is_empty());
}

#[test]
fn block_card_toggles() {
    let (mut camp, mut grid) = camp_with_rooms(&[]);
    let bounds = grid.hut(0);
    camp.rt.rooms.rooms = scan(&grid, bounds, Hint::default(), 1).unwrap().rooms;
    let at = [2, 64, 2];
    camp.workplaces.push(Workplace { id: 99, work: Work::Smith, tier: 1, origin: at, rot: 0, station: at, upgrading: None, style: None, building: String::new() });
    let card = |building, room| english(&block_card(&camp, at, BlockShow { building, room }));
    let (all, no_building, no_room) = (card(true, true), card(false, true), card(true, false));
    assert!(card(false, false).is_empty(), "{:?}", card(false, false));
    assert_eq!(all, [no_room.clone(), no_building.clone()].concat());
    assert_eq!(no_room[0], "Smith hut, level 1");
    assert!(no_building[0].starts_with("Room: "), "{no_building:?}");
}

#[test]
fn health_line_only_for_a_wounded_colonist_on_its_feet() {
    let mut camp = camp();
    let id = camp.recruit(11, "Ada", 0).unwrap();
    assert!(health_line(&camp, &camp.colonists[0]).is_none());
    let torso = camp.colonists[0].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 12.0, Damage::Blunt);
    let want = format!("Health {:.0}%%", camp.colonists[0].body.health_fraction() * 100.0);
    assert_eq!(health_line(&camp, &camp.colonists[0]).unwrap().to_english(), want);
    camp.rt.downed.push(id);
    assert!(health_line(&camp, &camp.colonists[0]).is_none());
}
