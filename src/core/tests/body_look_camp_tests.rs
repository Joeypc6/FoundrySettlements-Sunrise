//! BN2: a colonist who lost a leg does not fetch or keep boots and leggings.

use super::*;
use crate::core::body::{Kind, Side, State};
use crate::core::jobs::{Action, Detail, Job};

fn lose(camp: &mut Camp, i: usize, kind: Kind, side: Side) {
    let c = &mut camp.colonists[i];
    let at = c.body.find(kind, side).unwrap();
    c.body.parts[at].state = State::Missing;
}

#[test]
fn configured_hand_threshold_changes_tool_and_combat_jobs_immediately() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles.push(STOCK);
    for side in [Side::Left, Side::Right] {
        let arm = camp.colonists[0].body.find(Kind::Arm, side).unwrap();
        camp.colonists[0].body.parts[arm].scar = 0.7;
    }
    stock(&mut m, "minecraft:iron_pickaxe", 4);
    stock(&mut m, "minecraft:iron_sword", 4);
    let dig = Job { key: JobKey::Hunt { target: 1 }, at: [0, 64, 0], urgent: false, detail: Detail::Dig { tool: ToolKind::Pickaxe, ticks: 10 } };
    let hunt = Job { key: JobKey::Hunt { target: 1 }, at: [0, 64, 0], urgent: false, detail: Detail::Hunt { kind: "cow".into() } };
    assert!(camp.stage_job(0, &dig, &m, 0).is_ok());
    assert!(camp.stage_job(0, &hunt, &m, 0).is_ok());
    camp.rt.rules.set("hand_min_efficiency_percent", "40").unwrap();
    assert!(camp.stage_job(0, &dig, &m, 0).is_err());
    assert!(camp.stage_job(0, &hunt, &m, 0).is_err());
    camp.rt.rules.set("hand_min_efficiency_percent", "20").unwrap();
    assert!(camp.stage_job(0, &dig, &m, 0).is_ok());
    assert!(camp.stage_job(0, &hunt, &m, 0).is_ok());
}

#[test]
fn handless_workers_reject_tool_and_melee_jobs_before_reserving() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles.push(STOCK);
    for side in [Side::Left, Side::Right] {
        lose(&mut camp, 0, Kind::Hand, side);
    }
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    stock(&mut m, "minecraft:iron_sword", 1);
    let dig = Job { key: JobKey::Hunt { target: 1 }, at: [0, 64, 0], urgent: false, detail: Detail::Dig { tool: ToolKind::Pickaxe, ticks: 10 } };
    let hunt = Job { key: JobKey::Hunt { target: 1 }, at: [0, 64, 0], urgent: false, detail: Detail::Hunt { kind: "cow".into() } };
    assert!(camp.stage_job(0, &dig, &m, 0).is_err());
    assert!(camp.stage_job(0, &hunt, &m, 0).is_err());
    assert_eq!(camp.stock(&m, "minecraft:iron_pickaxe"), 1);
    assert_eq!(camp.stock(&m, "minecraft:iron_sword"), 1);
    lose(&mut camp, 0, Kind::Arm, Side::Right);
    let left = camp.colonists[0].body.find(Kind::Hand, Side::Left).unwrap();
    camp.colonists[0].body.parts[left].state = State::Natural;
    let task = camp.stage_job(0, &hunt, &m, 0).unwrap();
    assert!(task.stages.iter().any(|s| matches!(&s.action, Action::Attack { .. })));
}

#[test]
fn handless_guard_still_equips_armour_without_fetching_weapon() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.colonists[0].hired = Some(Work::Guard);
    for side in [Side::Left, Side::Right] {
        lose(&mut camp, 0, Kind::Hand, side);
    }
    stock(&mut m, "minecraft:iron_helmet", 1);
    stock(&mut m, "minecraft:iron_sword", 1);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.equipment(id).contains_key(&Slot::Head)));
    assert!(!m.equipment(id).contains_key(&Slot::MainHand));
    assert_eq!(camp.stock(&m, "minecraft:iron_sword"), 1);
}

#[test]
fn plan_gear_skips_boots_when_legless() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    lose(&mut camp, 0, Kind::Leg, Side::Right);
    lose(&mut camp, 0, Kind::Leg, Side::Left);
    // A legless colonist is downed (C-downed-colonists); this test is about gear planning, so skip that read.
    camp.rt.downed_seen = true;
    for item in ["minecraft:iron_helmet", "minecraft:iron_leggings", "minecraft:iron_boots"] {
        stock(&mut m, item, 1);
    }
    // The helmet goes on; the leggings and boots stay in stock.
    let helmet = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c).contains_key(&Slot::Head));
    assert!(helmet, "{:?}", m.equipment(c));
    run(&mut camp, &mut m, 600, |_, _| false);
    let worn = m.equipment(c);
    assert!(!worn.contains_key(&Slot::Legs) && !worn.contains_key(&Slot::Feet), "{worn:?}");
}

#[test]
fn colonists_with_legs_still_wear_boots() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    // One natural leg is enough for leggings and boots.
    lose(&mut camp, 0, Kind::Leg, Side::Left);
    stock(&mut m, "minecraft:iron_boots", 1);
    stock(&mut m, "minecraft:iron_leggings", 1);
    let dressed = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c).len() == 2);
    assert!(dressed, "{:?}", m.equipment(c));
}

#[test]
fn strip_unwearable_removes_boots_after_leg_lost() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    m.equipment.entry(c).or_default().insert(Slot::Feet, "minecraft:iron_boots".into());
    m.equipment.entry(c).or_default().insert(Slot::Legs, "minecraft:iron_leggings".into());
    m.equipment.entry(c).or_default().insert(Slot::Head, "minecraft:iron_helmet".into());
    // One leg lost: leggings and boots stay (the other leg wears them).
    lose(&mut camp, 0, Kind::Leg, Side::Right);
    camp.strip_unwearable(0, &mut m);
    assert_eq!(m.equipment(c).len(), 3);
    // Both lost: they come off into cargo, the helmet stays.
    lose(&mut camp, 0, Kind::Leg, Side::Left);
    camp.strip_unwearable(0, &mut m);
    let worn = m.equipment(c);
    assert_eq!(worn.len(), 1, "{worn:?}");
    assert!(worn.contains_key(&Slot::Head));
    assert_eq!(m.cargo.get(&c).and_then(|k| k.get("minecraft:iron_boots")).copied(), Some(1));
    // A peg on the last leg: boots are unwearable, leggings still fit.
    let mut m2 = Mock::default();
    let mut camp2 = camp_with(1, &mut m2);
    let c2 = camp2.colonists[0].id;
    m2.equipment.entry(c2).or_default().insert(Slot::Feet, "minecraft:iron_boots".into());
    m2.equipment.entry(c2).or_default().insert(Slot::Legs, "minecraft:iron_leggings".into());
    for s in [Side::Right, Side::Left] {
        let at = camp2.colonists[0].body.find(Kind::Leg, s).unwrap();
        camp2.colonists[0].body.parts[at].state = State::Fitted { item: "foundry_settlements:peg_leg".into(), efficiency: 0.6 };
    }
    camp2.strip_unwearable(0, &mut m2);
    let worn = m2.equipment(c2);
    assert!(!worn.contains_key(&Slot::Feet) && worn.contains_key(&Slot::Legs), "{worn:?}");
}

#[test]
fn window_says_why_hands_limit_the_colonist() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let text = |camp: &Camp| crate::core::body_sheet::lines(camp, &camp.colonists[0]).iter().map(|l| l.to_english()).collect::<Vec<_>>().join("\n");
    assert!(!text(&camp).contains("hand"));
    for (side, want) in [(Side::Right, "needs two hands"), (Side::Left, "No working hand")] {
        let body = &mut camp.colonists[0].body;
        body.force_state(body.find(Kind::Arm, side).unwrap(), State::Missing);
        assert!(text(&camp).contains(want));
    }
}
