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
fn adjacent_beds_are_distinct_claims_and_vanilla_is_not_new_claim() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let a = place_bed(&mut m, [2, 64, 2], "foundry_settlements:single_bed");
    let b = place_bed(&mut m, [3, 64, 2], "foundry_settlements:sleeping_spot");
    place_bed(&mut m, [5, 64, 2], "minecraft:red_bed");
    camp.scan(&m);
    assert_eq!(camp.rt.home_beds.len(), 2);
    assert!(camp.rt.home_beds.contains(&a) && camp.rt.home_beds.contains(&b));
    assert!(camp.plan_sleep(0, 0).is_some());
    assert!(camp.plan_sleep(1, 0).is_some());
    assert_ne!(camp.colonists[0].bed, camp.colonists[1].bed);
    assert!(camp.plan_sleep(2, 0).is_none());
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
    loaded.scan(&m);
    assert!(loaded.plan_sleep(0, 0).is_none());
    assert_eq!(loaded.colonists[0].bed, None);
}
