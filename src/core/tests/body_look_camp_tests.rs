//! BN2: a colonist who lost a leg does not fetch or keep boots and leggings.

use super::*;
use crate::core::body::{Kind, Side, State};

fn lose(camp: &mut Camp, i: usize, kind: Kind, side: Side) {
    let c = &mut camp.colonists[i];
    let at = c.body.find(kind, side).unwrap();
    c.body.parts[at].state = State::Missing;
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
