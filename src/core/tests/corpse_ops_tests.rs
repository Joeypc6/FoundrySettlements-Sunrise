//! #329: operations on a corpse: bills, the job, the doctor's gates, the cut and what it leaves.

use super::*;
use crate::core::body::{Body, Kind, Side};
use crate::core::corpses::Origin;
use crate::core::jobs::JobKey;
use crate::core::operations::BillError;
use crate::core::surgery::{PartRef, Refusal};

const DAY: u64 = 24_000;
const AT: Pos = [5, 64, 5];

fn part_of(kind: Kind, side: Side) -> PartRef {
    let body = Body::new();
    PartRef::of(&body, body.find(kind, side).unwrap()).unwrap()
}

/// A camp of one doctor and a laid body (a stranger's, from an old body item).
fn morgue(colonist_body: bool) -> (Mock, Camp, u32) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    let data = crate::core::part_items::body_data(&Body::new(), "Ada", (m.time / DAY) as f32);
    crate::core::legacy_bodies::create(&mut camp, "t".into(), data, AT, m.time, colonist_body);
    let id = camp.corpses.last().unwrap().id;
    camp.corpse_pass(&mut m);
    (m, camp, id)
}

#[test]
fn bills_are_checked_capped_and_not_repeated() {
    let (m, mut camp, id) = morgue(true);
    let kidney = part_of(Kind::Kidney, Side::Left);
    assert_eq!(camp.add_corpse_bill(99, kidney, m.time), Err(BillError::NoPatient));
    assert_eq!(camp.add_corpse_bill(id, kidney, m.time), Ok(1));
    assert_eq!(camp.add_corpse_bill(id, kidney, m.time), Err(BillError::Duplicate));
    for (n, (k, s)) in [(Kind::Kidney, Side::Right), (Kind::Eye, Side::Left), (Kind::Eye, Side::Right), (Kind::Ear, Side::Left)].into_iter().enumerate() {
        assert_eq!(camp.add_corpse_bill(id, part_of(k, s), m.time), Ok(n as u32 + 2));
    }
    assert_eq!(camp.add_corpse_bill(id, part_of(Kind::Ear, Side::Right), m.time), Err(BillError::Full));
    assert!(camp.remove_corpse_bill(id, 1));
    assert!(!camp.remove_corpse_bill(id, 1));
    assert_eq!(camp.add_corpse_bill(id, part_of(Kind::Ear, Side::Right), m.time), Ok(6));
}

#[test]
fn a_rotten_body_gives_no_bill() {
    let (m, mut camp, id) = morgue(false);
    let later = m.time + 5 * DAY;
    assert_eq!(camp.add_corpse_bill(id, part_of(Kind::Kidney, Side::Left), later), Err(BillError::Refused(Refusal::Rotten)));
}

#[test]
fn the_job_waits_for_a_doctor_and_burial_waits_for_the_bills() {
    let (mut m, mut camp, id) = morgue(true);
    camp.add_corpse_bill(id, part_of(Kind::Kidney, Side::Left), m.time).unwrap();
    let mut board = Vec::new();
    camp.plan_corpse_operations(&mut board);
    assert!(matches!(board.as_slice(), [j] if j.key == JobKey::OperateCorpse { corpse: id, bill: 1 } && j.at == AT));
    assert!(camp.may_operate_corpse(0, id, 1));
    assert!(!camp.may_operate_corpse(0, id, 2));
    let mut buries = Vec::new();
    camp.plan_burials(&m, &mut buries);
    assert!(buries.iter().all(|j| !matches!(j.key, JobKey::Undertake { corpse, .. } | JobKey::Bury { corpse, .. } if corpse == id)), "no burial while a bill is open");
    camp.rt.carried_corpse.insert(id, camp.colonists[0].id);
    let mut carried = Vec::new();
    camp.plan_corpse_operations(&mut carried);
    assert!(carried.is_empty(), "a body in someone's arms is not cut");
    assert!(matches!({ let now = m.time; camp.do_operate_corpse(0, &mut m, id, 1, now) }, Err(Reason::Refused(_))));
}

#[test]
fn the_cut_takes_the_part_into_the_doctors_hand_and_changes_the_body() {
    let (mut m, mut camp, id) = morgue(true);
    let kidney = part_of(Kind::Kidney, Side::Left);
    camp.add_corpse_bill(id, kidney, m.time).unwrap();
    assert_eq!(camp.do_operate_corpse(0, &mut m, id, 1, 1_000_000), Ok(true));
    let c = camp.corpses.iter().find(|c| c.id == id).unwrap();
    assert!(c.ops.is_empty());
    let cut = c.cut.as_ref().expect("the cut body is kept");
    assert!(matches!(cut.parts[kidney.resolve(cut).unwrap()].state, crate::core::body::State::Missing));
    assert_eq!(camp.colonists[0].hand.as_ref().map(|h| h.item.as_str()), Some("foundry_settlements:part_kidney"));
    assert_eq!(camp.add_corpse_bill(id, kidney, m.time), Err(BillError::Refused(Refusal::AlreadyMissing)));
    let saved = crate::core::camp::encode_all(&[camp]);
    let loaded = crate::core::camp::decode_all(&saved).unwrap();
    let back = loaded[0].corpses.iter().find(|c| c.id == id).unwrap();
    assert!(back.cut.is_some(), "the cut survives a save");
}

#[test]
fn a_colonist_who_died_is_cut_through_the_revival_snapshot() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    let victim = camp.colonists[1].id;
    camp.died(victim, "minecraft:zombie", AT, m.time);
    let corpse = camp.corpses.iter().find(|c| c.origin == Origin::Colonist).unwrap().id;
    camp.corpse_pass(&mut m);
    let eye = part_of(Kind::Eye, Side::Left);
    let bill = camp.add_corpse_bill(corpse, eye, m.time).unwrap();
    assert_eq!(camp.do_operate_corpse(0, &mut m, corpse, bill, 1_000_000), Ok(true));
    let c = camp.corpses.iter().find(|c| c.id == corpse).unwrap();
    let body = &c.snapshot.as_ref().unwrap().colonist.body;
    assert!(matches!(body.parts[eye.resolve(body).unwrap()].state, crate::core::body::State::Missing));
    assert!(c.cut.is_none());
}

#[test]
fn corpse_surgery_preflight_refuses_when_output_cannot_be_stored() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    let hand_idx = camp.colonists[1].body.find(Kind::Hand, Side::Left).unwrap();
    camp.colonists[1].body.force_state(hand_idx, crate::core::body::State::Fitted { item: "foundry_settlements:wooden_hand".into(), efficiency: 0.5 });
    let victim = camp.colonists[1].id;
    camp.died(victim, "minecraft:zombie", AT, m.time);
    let corpse = camp.corpses.iter().find(|c| c.origin == Origin::Colonist).unwrap().id;
    camp.corpse_pass(&mut m);
    let hand = part_of(Kind::Hand, Side::Left);
    let bill = camp.add_corpse_bill(corpse, hand, m.time).unwrap();
    m.refuse_surgery_part = true;
    assert_eq!(camp.do_operate_corpse(0, &mut m, corpse, bill, 1_000_000), Err(Reason::NoStorageSpace));
    let c = camp.corpses.iter().find(|c| c.id == corpse).unwrap();
    assert_eq!(c.ops.len(), 1);
    let body = &c.snapshot.as_ref().unwrap().colonist.body;
    assert!(matches!(body.parts[hand.resolve(body).unwrap()].state, crate::core::body::State::Fitted { .. }));

    let (mut m2, mut camp2, id) = morgue(true);
    let kidney = part_of(Kind::Kidney, Side::Left);
    camp2.add_corpse_bill(id, kidney, m2.time).unwrap();
    m2.pos.insert(camp2.colonists[0].id, [5.5, 70.0, 5.5]);
    camp2.colonists[0].hand = Some(crate::core::part_spoil::HeldPart::new("foundry_settlements:part_kidney", 1.0, 0.0, m2.time));
    assert_eq!(camp2.do_operate_corpse(0, &mut m2, id, 1, 1_000_000), Err(Reason::NoStorageSpace));
    let c2 = camp2.corpses.iter().find(|c| c.id == id).unwrap();
    assert_eq!(c2.ops.len(), 1);
    assert!(c2.cut.is_none());
}
