//! #529: a colonist's shield in the camp: only a raised, ready one blocks, and it goes down with the colonist.

use super::*;

fn arrow(from: Vec3) -> Hit {
    Hit { raw: 6.0, fin: 6.0, source: "minecraft:arrow".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: Some(from), struck_as: None }
}

/// A one-colonist camp holding a shield, facing +Z at the origin, with a skeleton 9 blocks ahead.
fn guarded() -> (Mock, Camp, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [0.5, 64.0, 0.5]);
    m.yaw = Some(0.0);
    m.equipment.entry(id).or_default().insert(Slot::OffHand, "minecraft:shield".into());
    camp.rt.threats.push(Creature { handle: 5, kind: "minecraft:skeleton".into(), pos: [0.5, 64.0, 9.5], hostile: true, ..Default::default() });
    (m, camp, id)
}

#[test]
fn a_raised_shield_blocks_an_arrow_from_the_front_and_wears() {
    let (mut m, mut camp, id) = guarded();
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10);
    assert!(camp.rt.shield_raised.contains(&id));
    assert!(camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, 9.5]), 10));
    assert_eq!(m.shield_wear, vec![7]);
}

#[test]
fn a_shield_never_raised_or_lowered_does_not_block() {
    let (mut m, mut camp, id) = guarded();
    assert!(!camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, 9.5]), 10));
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10);
    camp.lower_shield(0, &mut m);
    assert_eq!(m.shield_lowered, vec![id]);
    assert!(!camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, 9.5]), 11));
}

#[test]
fn a_downed_colonist_does_not_block_and_the_shield_goes_down() {
    let (mut m, mut camp, id) = guarded();
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10);
    camp.rt.downed.push(id);
    assert!(!camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, 9.5]), 10));
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 11);
    assert!(!camp.rt.shield_raised.contains(&id));
    assert_eq!(m.shield_lowered, vec![id]);
}

#[test]
fn a_shooter_out_of_range_does_not_raise_the_shield() {
    let (mut m, mut camp, id) = guarded();
    camp.rt.threats[0].pos = [0.5, 64.0, 40.5];
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10);
    assert!(!camp.rt.shield_raised.contains(&id));
    assert!(!camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, 40.5]), 10));
}

#[test]
fn a_blow_from_behind_and_an_axe_cooldown() {
    let (mut m, mut camp, id) = guarded();
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10);
    assert!(!camp.shield_blocks(0, &mut m, &arrow([0.5, 64.0, -9.5]), 10));
    let axe = Hit { raw: 5.0, fin: 5.0, source: "minecraft:mob_attack".into(), weapon: Some("minecraft:iron_axe".into()), attacker: None, part: None, ray: None, height: None, aim: None, from: Some([0.5, 64.0, 2.5]), struck_as: None };
    assert!(camp.shield_blocks(0, &mut m, &axe, 10));
    assert!(!camp.rt.shield_raised.contains(&id));
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 20);
    assert!(!camp.rt.shield_raised.contains(&id), "still disabled");
    camp.guard_tick(0, &mut m, [0.5, 64.0, 0.5], 10 + shield::DISABLE_TICKS);
    assert!(camp.rt.shield_raised.contains(&id));
}

#[test]
fn a_sleeping_or_carried_colonist_raises_no_shield_near_a_hostile() {
    let (mut m, mut camp, id) = guarded();
    camp.colonists[0].task = Some(Task::new(TaskKind::Sleep, vec![], vec![], 0));
    camp.guard_upkeep(&mut m, 10);
    assert!(!camp.rt.shield_raised.contains(&id));
    camp.colonists[0].task = None;
    camp.rt.carrying.push((id, ColonistId(999)));
    camp.guard_upkeep(&mut m, 11);
    assert!(!camp.rt.shield_raised.contains(&id));
    camp.rt.carrying.clear();
    camp.guard_upkeep(&mut m, 12);
    assert!(camp.rt.shield_raised.contains(&id));
}

#[test]
fn a_removed_colonist_leaves_the_hop_list() {
    let (mut m, mut camp, id) = guarded();
    camp.rt.hopped.insert(id);
    camp.rt.hopped.insert(ColonistId(999));
    camp.guard_upkeep(&mut m, 10);
    assert!(camp.rt.hopped.contains(&id) && !camp.rt.hopped.contains(&ColonistId(999)));
}
