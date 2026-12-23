use super::*;
use crate::core::beds::{self, HOSPITAL_BED, HOSPITAL_BED_INFECTION};
use crate::core::rooms::{Hint, Role, Space, scan};
use std::collections::HashMap;

const PLAIN: &str = "foundry_settlements:single_bed";

fn place_bed(m: &mut Mock, foot: Pos, id: &str) -> Pos {
    let head = [foot[0], foot[1], foot[2] + 1];
    for (p, part) in [(foot, "foot"), (head, "head")] {
        block(m, p, id);
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    head
}

#[test]
fn a_hospital_bed_is_a_patient_bed_outside_a_doctors_hut_and_is_taken_first() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let plain = place_bed(&mut m, [2, 64, 2], PLAIN);
    let hospital = place_bed(&mut m, [5, 64, 2], HOSPITAL_BED);
    camp.scan(&m);
    assert_eq!(camp.hospital_beds(), vec![hospital]);
    camp.rt.doctor_beds = vec![plain];
    assert_eq!(camp.hospital_beds(), vec![hospital, plain]);
    assert!(camp.plan_sickbed(0, 0).is_some());
    assert_eq!(camp.colonists[0].sickbed, Some(hospital));
}

#[test]
fn a_hospital_bed_is_nobodys_own_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    place_bed(&mut m, [2, 64, 2], HOSPITAL_BED);
    camp.scan(&m);
    assert!(camp.plan_sleep(0, 0).is_none());
    assert_eq!(camp.colonists[0].bed, None);
}

#[test]
fn a_patient_in_a_hospital_bed_rests_as_one_and_in_a_plain_bed_does_not() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let plain = place_bed(&mut m, [2, 64, 2], PLAIN);
    let hospital = place_bed(&mut m, [5, 64, 2], HOSPITAL_BED);
    camp.scan(&m);
    camp.settle_in_bed(0, hospital, 0);
    camp.settle_in_bed(1, plain, 0);
    assert_eq!(camp.colonists[0].sickbed, Some(hospital));
    assert_eq!(camp.colonists[1].sickbed, None);
}

#[test]
fn a_wound_tended_in_a_hospital_bed_is_less_likely_to_get_infected() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let plain = place_bed(&mut m, [2, 64, 2], PLAIN);
    let hospital = place_bed(&mut m, [5, 64, 2], HOSPITAL_BED);
    camp.scan(&m);
    camp.rt.doctor_beds = vec![plain];
    camp.settle_in_bed(0, hospital, 0);
    camp.settle_in_bed(1, plain, 0);
    let ordinary = camp.tend_room_factor(&m, 1).unwrap();
    assert_eq!(
        camp.tend_room_factor(&m, 0),
        Some(ordinary * HOSPITAL_BED_INFECTION)
    );
    assert!(HOSPITAL_BED_INFECTION < 1.0);
}

#[test]
fn an_old_save_finds_its_hospital_bed_again() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let hospital = place_bed(&mut m, [2, 64, 2], HOSPITAL_BED);
    let mut loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    loaded.scan(&m);
    camp.scan(&m);
    assert_eq!(loaded.hospital_beds(), vec![hospital]);
    assert_eq!(loaded.hospital_beds(), camp.hospital_beds());
}

struct Hut(HashMap<Pos, &'static str>);

impl Space for Hut {
    fn block(&self, p: Pos) -> BlockView {
        match self.0.get(&p) {
            Some(id) => BlockView::Block {
                id: (*id).to_owned(),
                mature: false,
            },
            None if p[1] < 64 => BlockView::Block {
                id: "minecraft:stone".into(),
                mature: false,
            },
            None => BlockView::Air,
        }
    }
}

fn room_with(beds: &[(i32, &'static str)]) -> (Role, usize) {
    let mut blocks = HashMap::new();
    for x in -1..=5 {
        for z in -1..=5 {
            for y in 64..67 {
                if x == -1 || x == 5 || z == -1 || z == 5 {
                    blocks.insert([x, y, z], "minecraft:oak_planks");
                }
            }
            blocks.insert([x, 67, z], "minecraft:oak_planks");
        }
    }
    for &(x, id) in beds {
        blocks.insert([x, 64, 1], id);
        blocks.insert([x, 64, 2], id);
    }
    let rooms = scan(&Hut(blocks), ([-1, 64, -1], [5, 67, 5]), Hint::default(), 1)
        .unwrap()
        .rooms;
    (rooms[0].role, rooms[0].bed_count())
}

#[test]
fn the_rooms_panel_counts_hospital_beds_and_names_their_room() {
    assert_eq!(room_with(&[(1, HOSPITAL_BED)]), (Role::Hospital, 1));
    assert_eq!(
        room_with(&[(1, HOSPITAL_BED), (3, HOSPITAL_BED)]),
        (Role::Hospital, 2)
    );
    assert_eq!(
        room_with(&[(1, HOSPITAL_BED), (3, "minecraft:red_bed")]),
        (Role::Barracks, 2)
    );
}

#[test]
fn bed_materials_change_comfort_and_rest_and_keep_the_frame() {
    let wood = beds::definition(PLAIN).unwrap();
    let stone = beds::definition("foundry_settlements:stone_single_bed").unwrap();
    let metal = beds::definition("foundry_settlements:metal_single_bed").unwrap();
    assert!(stone.comfort < wood.comfort && wood.comfort < metal.comfort);
    assert!(stone.rest_speed < wood.rest_speed);
    for variant in [stone, metal] {
        assert_eq!(
            (
                variant.size,
                variant.claim_part.as_str(),
                variant.pose_part.as_str()
            ),
            (wood.size, "head", "head")
        );
    }
    assert!(beds::definition("foundry_settlements:stone_hospital_bed").is_none());
}
