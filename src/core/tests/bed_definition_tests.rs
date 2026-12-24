use super::*;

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
fn adjacent_beds_are_distinct_claims_and_vanilla_is_taken_last() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let a = place_bed(&mut m, [2, 64, 2], "foundry_settlements:single_bed");
    let b = place_bed(&mut m, [3, 64, 2], "foundry_settlements:sleeping_spot");
    camp.claim_radius = 0;
    place_bed(&mut m, [16, 64, 2], "minecraft:red_bed");
    camp.scan(&m);
    assert_eq!(camp.rt.home_beds.len(), 3);
    assert!(camp.rt.home_beds.contains(&a) && camp.rt.home_beds.contains(&b));
    assert!(camp.plan_sleep(0, 0).is_some());
    assert!(camp.plan_sleep(1, 0).is_some());
    assert_ne!(camp.colonists[0].bed, camp.colonists[1].bed);
    assert!([a, b].contains(&camp.colonists[0].bed.unwrap()) && [a, b].contains(&camp.colonists[1].bed.unwrap()));
    assert!(camp.plan_sleep(2, 0).is_some());
    assert!(![Some(a), Some(b)].contains(&camp.colonists[2].bed));
}

#[test]
fn old_save_vanilla_claim_in_the_colony_drops_and_a_free_mod_bed_is_taken() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let old = place_bed(&mut m, [2, 64, 2], "minecraft:red_bed");
    camp.colonists[0].bed = Some(old);
    let mut loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_none());
    assert_eq!(loaded.colonists[0].bed, None);
    let own = place_bed(&mut m, [5, 64, 2], "foundry_settlements:single_bed");
    loaded.colonists[0].bed = Some(old);
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_some());
    assert_eq!(loaded.colonists[0].bed, Some(own));
    assert_eq!(m.block(old).id(), Some("minecraft:red_bed"));
}

#[test]
fn old_save_keeps_a_mod_bed_claim() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    place_bed(&mut m, [2, 64, 2], "foundry_settlements:single_bed");
    let own = place_bed(&mut m, [5, 64, 2], "foundry_settlements:single_bed");
    camp.colonists[0].bed = Some(own);
    let mut loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_some());
    assert_eq!(loaded.colonists[0].bed, Some(own));
}

#[test]
fn bedroll_claims_both_parts_and_has_intermediate_rest_and_comfort() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    let head = place_bed(&mut m, foot, "foundry_settlements:bedroll");
    assert_eq!(super::super::beds::claim_pos(&m, foot), Some(head));
    assert_eq!(super::super::beds::claim_pos(&m, head), Some(head));
    camp.scan(&m);
    assert!(camp.rt.home_beds.contains(&head));
    assert!(camp.plan_sleep(0, 0).is_some());
    let roll = super::super::beds::definition("foundry_settlements:bedroll").unwrap();
    let spot = super::super::beds::definition("foundry_settlements:sleeping_spot").unwrap();
    let bed = super::super::beds::definition("foundry_settlements:single_bed").unwrap();
    assert!(spot.comfort < roll.comfort && roll.comfort < bed.comfort);
    assert!(spot.rest_speed < roll.rest_speed && roll.rest_speed < bed.rest_speed);
    m.blocks.remove(&foot);
    assert_eq!(super::super::beds::claim_pos(&m, head), None);
}

#[test]
fn a_finished_building_gives_its_staging_chest_back_to_the_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:cooked_beef", 5);
    camp.add_order(Blueprint::named("workshop").unwrap(), [0, 64, 0], 0, Some(STOCK)).unwrap();
    camp.scan(&m);
    assert!(!camp.rt.stockpiles.contains(&STOCK));
    assert!(camp.plan_eat(0, &m, 0).is_some(), "food in an open staging chest of a stockpile zone is still food");
    camp.orders[0].done = true;
    camp.scan(&m);
    assert!(camp.rt.stockpiles.contains(&STOCK));
    assert!(camp.food_supply_containers(&m).contains(&STOCK));
}

fn place_double(m: &mut Mock, anchor: Pos, facing: Facing) -> [Pos; 4] {
    place_kind(m, &double::KINDS[0], anchor, facing)
}

fn place_kind(m: &mut Mock, kind: &double::Kind, anchor: Pos, facing: Facing) -> [Pos; 4] {
    let name = match facing { Facing::North => "north", Facing::East => "east", Facing::South => "south", Facing::West => "west" };
    Cell::ALL.map(|cell| {
        let pos = geometry::cell_pos(anchor, facing, cell);
        let (id, part) = match cell {
            Cell::LeftFoot => (kind.left, "foot"),
            Cell::RightFoot => (kind.right, "foot"),
            Cell::LeftHead => (kind.left, "head"),
            Cell::RightHead => (kind.right, "head"),
        };
        block(m, pos, id);
        m.props.insert((pos, "part".into()), part.into());
        m.props.insert((pos, "facing".into()), name.into());
        pos
    })
}

use super::super::beds::double;
use super::super::beds::geometry::{self, Cell, Facing};
use super::super::kinship::{Tie, TieKind};

const FACINGS: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

#[test]
fn double_bed_data_is_larger_and_better_than_a_single_bed() {
    let single = super::super::beds::definition("foundry_settlements:single_bed").unwrap();
    for side in ["left", "right"] {
        let double = super::super::beds::definition(&format!("foundry_settlements:double_bed_{side}")).unwrap();
        assert_eq!(double.size, 2);
        assert!(double.comfort > single.comfort && double.rest_speed >= single.rest_speed);
    }
}

#[test]
fn an_intact_double_bed_offers_two_heads_in_every_facing_and_a_broken_one_none() {
    for facing in FACINGS {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        let [lf, rf, lh, rh] = place_double(&mut m, [4, 64, 4], facing);
        for p in [lf, rf, lh, rh] {
            let head = super::super::beds::claim_pos(&m, p).unwrap();
            assert!(head == lh || head == rh);
        }
        camp.scan(&m);
        assert!(camp.rt.home_beds.contains(&lh) && camp.rt.home_beds.contains(&rh));
        assert_eq!(super::super::beds::mate_head(&m, lh), Some(rh));
        m.blocks.remove(&rf);
        assert_eq!(super::super::beds::claim_pos(&m, lh), None);
        camp.scan(&m);
        assert!(!camp.rt.home_beds.contains(&lh) && !camp.rt.home_beds.contains(&rh));
    }
}

#[test]
fn partners_share_a_double_bed_and_strangers_do_not() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let [_, _, lh, rh] = place_double(&mut m, [4, 64, 4], Facing::South);
    let (a, b, c) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });
    camp.scan(&m);
    assert!(camp.plan_sleep(0, 0).is_some());
    assert!(camp.plan_sleep(2, 0).is_none());
    assert_eq!(camp.colonists[2].bed, None);
    assert!(camp.plan_sleep(1, 0).is_some());
    let beds = [camp.colonists[0].bed, camp.colonists[1].bed];
    assert!(beds.contains(&Some(lh)) && beds.contains(&Some(rh)));
    let _ = c;
}

#[test]
fn a_partner_looks_for_the_double_bed_before_a_free_single_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let single = place_bed(&mut m, [10, 64, 10], "foundry_settlements:single_bed");
    let [_, _, lh, rh] = place_double(&mut m, [4, 64, 4], Facing::North);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });
    camp.colonists[0].bed = Some(lh);
    camp.scan(&m);
    assert!(camp.plan_sleep(1, 0).is_some());
    assert_eq!(camp.colonists[1].bed, Some(rh));
    assert_ne!(camp.colonists[1].bed, Some(single));
}

#[test]
fn old_saves_without_mates_still_load() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(loaded.rt.bed_mates.is_empty());
}

#[test]
fn every_double_kind_has_two_sized_beds_with_data_and_partners_share_them() {
    let bedroll = super::super::beds::definition("foundry_settlements:bedroll").unwrap();
    for side in ["left", "right"] {
        let d = super::super::beds::definition(&format!("foundry_settlements:double_bedroll_{side}")).unwrap();
        assert_eq!(d.size, 2);
        assert!(d.comfort > bedroll.comfort && d.rest_speed > bedroll.rest_speed);
        assert!(d.comfort < super::super::beds::definition("foundry_settlements:double_bed_left").unwrap().comfort);
    }
    let best = ["single_bed", "double_bed_left", "double_bedroll_left", "bedroll", "sleeping_spot"].map(|n| super::super::beds::definition(&format!("foundry_settlements:{n}")).unwrap());
    for side in ["left", "right"] {
        let royal = super::super::beds::definition(&format!("foundry_settlements:royal_bed_{side}")).unwrap();
        assert_eq!(royal.size, 2);
        assert!(best.iter().all(|b| royal.comfort > b.comfort && royal.rest_speed > b.rest_speed));
    }
    for kind in &double::KINDS {
        for facing in FACINGS {
            let mut m = Mock::default();
            let mut camp = camp_with(3, &mut m);
            let [lf, rf, lh, rh] = place_kind(&mut m, kind, [4, 64, 4], facing);
            assert_eq!(super::super::beds::mate_head(&m, lh), Some(rh));
            camp.kin.push(Tie { a: camp.colonists[0].id, b: camp.colonists[1].id, kind: TieKind::Lover });
            camp.scan(&m);
            assert!(camp.rt.home_beds.contains(&lh) && camp.rt.home_beds.contains(&rh));
            assert!(camp.plan_sleep(0, 0).is_some());
            assert!(camp.plan_sleep(2, 0).is_none());
            assert!(camp.plan_sleep(1, 0).is_some());
            let held = [camp.colonists[0].bed, camp.colonists[1].bed];
            assert!(held.contains(&Some(lh)) && held.contains(&Some(rh)));
            m.blocks.remove(&rf);
            assert_eq!(super::super::beds::claim_pos(&m, lf), None);
        }
    }
}

/// #503: a stone frame is less comfortable than wood, a metal one more, and each lies as high as wood.
#[test]
fn bed_materials_change_comfort_and_keep_the_wood_beds_height() {
    use super::super::beds::{definition, top};
    for kind in ["single_bed", "double_bed_left", "double_bed_right", "royal_bed_left", "royal_bed_right"] {
        let [wood, stone, metal] = ["", "stone_", "metal_"].map(|m| definition(&format!("foundry_settlements:{m}{kind}")).unwrap());
        assert!(stone.comfort < wood.comfort && wood.comfort < metal.comfort, "{kind}");
        assert!(stone.rest_speed <= wood.rest_speed && wood.rest_speed <= metal.rest_speed, "{kind}");
        assert_eq!([stone.size, metal.size], [wood.size, wood.size], "{kind}");
        let height = top(&format!("foundry_settlements:{kind}"));
        assert_eq!(top(&format!("foundry_settlements:stone_{kind}")), height, "{kind}");
        assert_eq!(top(&format!("foundry_settlements:metal_{kind}")), height, "{kind}");
    }
}
