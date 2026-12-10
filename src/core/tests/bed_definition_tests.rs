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
    place_bed(&mut m, [6, 64, 2], "minecraft:red_bed");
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
fn old_save_retains_existing_vanilla_claim_but_not_a_missing_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let old = place_bed(&mut m, [2, 64, 2], "minecraft:red_bed");
    camp.colonists[0].bed = Some(old);
    let mut loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_some());
    assert_eq!(loaded.colonists[0].bed, Some(old));
    m.blocks.remove(&old);
    m.blocks.remove(&[2, 64, 2]);
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_none());
    assert_eq!(loaded.colonists[0].bed, None);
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
