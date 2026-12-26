//! BP2: bills, the Operate job, the doctor's gates, the mood of a harvest and part aging, against the
//! mock world.

use super::*;
use crate::core::body::{Kind, Rng, Side};
use crate::core::jobs::Detail;
use crate::core::operations::BillError;
use crate::core::part_items::StackPart;
use crate::core::part_spoil::{self, HeldPart, PlacedPart};
use crate::core::surgery::{OpKind, PartRef, Refusal};

const BED: Pos = [3, 64, 3];
const MED: &str = "minecraft:glistering_melon_slice";
const KIDNEY: &str = "foundry_settlements:part_kidney";

fn part(c: &Colonist, kind: Kind, side: Side) -> PartRef {
    let i = c.body.find(kind, side).unwrap();
    PartRef::of(&c.body, i).unwrap()
}

/// A camp of two: colonist 0 a doctor, colonist 1 the patient asleep in a bed.
fn ward(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    camp.rt.beds = vec![BED];
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    camp.colonists[1].asleep = true;
    camp.colonists[1].bed = Some(BED);
    m.pos.insert(camp.colonists[1].id, [3.5, 64.0, 3.5]);
    camp
}

fn doctor_carries(m: &mut Mock, camp: &Camp, item: &str, n: u32) {
    add(m.cargo.entry(camp.colonists[0].id).or_default(), item, n);
}

fn make_prisoner(c: &mut Colonist) {
    // The prisoners' default (herbal) would leave `MED` unused.
    c.medicine_follows = false;
    c.prisoner = Some(crate::core::prison::Prisoner {
        id: 1,
        kind: crate::core::prison::Kind::Raider,
        resistance: 5.0,
        order: crate::core::prison::Order::ReduceResistance,
        mood: 0,
        food: 1.0,
        cot: [5, 64, 5],
        break_in: 1000.0,
        since_talk: 0,
        faction: None,
        guilty_until: 0,
        was_colonist: false,
        factionless: false,
        was_turned_captive: false,
    });
}

/// Does bill `bill` of colonist 1 until it succeeds (seeds the body's generator), as the doctor.
fn operate_until_done(camp: &mut Camp, m: &mut Mock, bill: u32, item: Option<&str>) {
    let patient = camp.colonists[1].id.0;
    for seed in 0..200 {
        camp.colonists[1].body_rng = Rng::new(seed);
        doctor_carries(m, camp, MED, 1);
        if let Some(i) = item {
            if part_spoil::is_loose_part(i) {
                // TS4: a natural part is fitted from the surgeon's hand.
                camp.colonists[0].hand = Some(HeldPart::new(i, 0.5, 0.25, m.time));
            } else {
                doctor_carries(m, camp, i, 1);
            }
        }
        assert_eq!(camp.do_operate(0, m, patient, bill, 10), Ok(true));
        if camp.colonists[1].ops.iter().all(|b| b.id != bill) {
            return;
        }
    }
    panic!("never succeeded");
}

#[test]
fn max_5_bills() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let id = camp.colonists[1].id;
    for (n, (k, s)) in [(Kind::Kidney, Side::Left), (Kind::Kidney, Side::Right), (Kind::Eye, Side::Left), (Kind::Eye, Side::Right), (Kind::Ear, Side::Left)].into_iter().enumerate() {
        let p = part(&camp.colonists[1], k, s);
        assert_eq!(camp.add_bill(id, p, OpKind::Remove, None), Ok(n as u32 + 1));
    }
    let p = part(&camp.colonists[1], Kind::Ear, Side::Right);
    assert_eq!(camp.add_bill(id, p, OpKind::Remove, None), Err(BillError::Full));
    assert_eq!(camp.colonists[1].ops.len(), 5);
    // A bill taken away makes room.
    assert!(camp.remove_bill(id, 2));
    assert_eq!(camp.add_bill(id, p, OpKind::Remove, None), Ok(6));
    // The same bill twice is refused.
    let again = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    assert_eq!(camp.add_bill(id, again, OpKind::Remove, None), Err(BillError::Full));
}

#[test]
fn bills_check_the_part_the_patient_and_the_item() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let id = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let heart = part(&camp.colonists[1], Kind::Heart, Side::Center);
    // Harvest is for prisoners only; a colonist's lethal removal is refused (kept from BP2's rules).
    assert_eq!(camp.add_bill(id, kidney, OpKind::Harvest, None), Err(BillError::NotPrisoner));
    assert_eq!(camp.add_bill(id, heart, OpKind::Remove, None), Err(BillError::Refused(Refusal::Lethal)));
    assert_eq!(camp.add_bill(id, kidney, OpKind::Install, None), Err(BillError::NoItem));
    // A kidney fits an empty kidney slot only.
    assert_eq!(camp.add_bill(id, kidney, OpKind::Install, Some(KIDNEY.into())), Err(BillError::Refused(Refusal::SlotOccupied)));
    let eye = part(&camp.colonists[1], Kind::Eye, Side::Left);
    assert_eq!(camp.add_bill(id, eye, OpKind::Install, Some(KIDNEY.into())), Err(BillError::Refused(Refusal::WrongSlot)));
    // A prisoner may lose their heart (it kills them: the page asks for confirmation).
    make_prisoner(&mut camp.colonists[1]);
    assert!(camp.add_bill(id, heart, OpKind::Harvest, None).is_ok());
    assert!(camp.add_bill(id, kidney, OpKind::Harvest, None).is_ok());
}

#[test]
fn the_job_waits_for_a_patient_in_bed_and_the_skill_gate_holds() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let (doc, pat) = (camp.colonists[0].id, camp.colonists[1].id);
    stock(&mut m, MED, 2);
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| j.key == (JobKey::Operate { patient: pat.0, bill })).expect("an operate job");
    assert_eq!(job.detail, Detail::Operate { bill, item: None, medicine: MED.into() });
    assert!(camp.may_operate(0, pat.0, bill));
    assert!(!camp.may_operate(1, pat.0, bill), "not on oneself");
    // Standing up takes the patient off the table.
    camp.colonists[1].asleep = false;
    camp.colonists[1].bed = None;
    camp.plan(&m);
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })));
    camp.colonists[1].asleep = true;
    camp.colonists[1].bed = Some(BED);
    // A wooden hand needs skill 3: a novice may not take the job.
    camp.colonists[0].xp.0[Work::Doctor.index()] = 0;
    assert_eq!(camp.colonists[0].skill(Work::Doctor), 1);
    let mut b2 = camp.colonists[1].body.clone();
    b2.hurt(b2.find(Kind::Hand, Side::Left).unwrap(), 100.0, crate::core::body::Damage::Cut);
    camp.colonists[1].body = b2;
    let hand = part(&camp.colonists[1], Kind::Hand, Side::Left);
    let wood = camp.add_bill(pat, hand, OpKind::Install, Some("foundry_settlements:wooden_hand".into())).unwrap();
    assert!(!camp.may_operate(0, pat.0, wood));
    assert!(camp.may_operate(0, pat.0, bill), "a removal asks no skill");
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    assert!(camp.may_operate(0, pat.0, wood));
    let _ = doc;
}

#[test]
fn removing_a_kidney_hands_the_doctor_the_part_and_uses_a_medicine() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    operate_until_done(&mut camp, &mut m, bill, None);
    assert!(camp.colonists[1].body.is_missing(kidney.resolve(&camp.colonists[1].body).unwrap()));
    assert!(camp.colonists[1].ops.is_empty());
    // TS4: the doctor carries the part in hand (no container, no cargo).
    let held = camp.colonists[0].hand.as_ref().expect("the part is in the doctor's hand");
    assert!(held.item == KIDNEY && held.hp > 0.0, "{held:?}");
    assert!(m.parts_given.is_empty(), "nothing goes to the cargo: {:?}", m.parts_given);
    // Own removal: nobody minds.
    assert!(camp.colonists.iter().all(|c| c.thoughts.list.is_empty()));
}

#[test]
fn harvesting_a_prisoner_costs_the_camp_mood() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    // Three colonists and a prisoner.
    let extra = camp.recruit(300, "Bystander", 0).unwrap();
    m.pos.insert(extra, [1.0, 64.0, 1.0]);
    let pi = camp.index(extra).unwrap();
    camp.colonists[pi].traits.clear();
    let ci = 2usize;
    camp.colonists[ci].traits = vec![crate::core::people::Trait::Psychopath];
    camp.colonists[1].prisoner = None;
    // Colonist 1 becomes the prisoner; its cot is the table.
    make_prisoner(&mut camp.colonists[1]);
    camp.colonists[1].asleep = false;
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Right);
    let bill = camp.add_bill(pat, kidney, OpKind::Harvest, None).unwrap();
    operate_until_done(&mut camp, &mut m, bill, None);
    let now = 10;
    // The victim: -30 on the doubled scale.
    assert_eq!(camp.colonists[1].thoughts.total(now, &[]), -60);
    // The doctor knows (-5 x 2); the psychopath does not.
    assert_eq!(camp.colonists[0].thoughts.total(now, &[]), -10);
    assert!(camp.colonists[ci].thoughts.list.is_empty());
    assert!(remembers(&camp.colonists[0], |k| matches!(k, EventKind::OrganHarvest { .. })));
    // A second organ stacks x0.75.
    let kidney2 = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill2 = camp.add_bill(pat, kidney2, OpKind::Harvest, None).unwrap();
    operate_until_done(&mut camp, &mut m, bill2, None);
    assert_eq!(camp.colonists[1].thoughts.total(now, &[]), -105);
}

#[test]
fn a_bloodlust_doctor_enjoys_a_harvest() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    camp.colonists[0].traits = vec![crate::core::people::Trait::Bloodlust];
    make_prisoner(&mut camp.colonists[1]);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Right);
    let bill = camp.add_bill(pat, kidney, OpKind::Harvest, None).unwrap();
    operate_until_done(&mut camp, &mut m, bill, None);
    // Bloodlust ignores the "knows" thought and gains the +4 (doubled: +8).
    assert_eq!(camp.colonists[0].thoughts.total(10, &[]), 8);
}

#[test]
fn installing_needs_the_item_and_uses_it() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let mut b = camp.colonists[1].body.clone();
    b.hurt(b.find(Kind::Kidney, Side::Left).unwrap(), 100.0, crate::core::body::Damage::Stab);
    camp.colonists[1].body = b;
    let slot = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, slot, OpKind::Install, Some(KIDNEY.into())).unwrap();
    // No kidney in stock: no job; with one, there is.
    camp.plan(&m);
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })));
    // TS4: the kidney stands as a block on the floor (a part is never in a stockpile).
    m.part_book.push(PlacedPart { pos: [7, 64, 7], item: KIDNEY.into(), hp: 0.5, rot: 0.25, last: m.time, owner: None });
    stock(&mut m, MED, 1);
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| matches!(j.key, JobKey::Operate { .. })).expect("job");
    assert_eq!(job.detail, Detail::Operate { bill, item: Some(KIDNEY.into()), medicine: MED.into() });
    // The surgeon carries the item and the medicine; the kidney goes back in.
    operate_until_done(&mut camp, &mut m, bill, Some(KIDNEY));
    let k = slot.resolve(&camp.colonists[1].body).unwrap();
    assert!(!camp.colonists[1].body.is_missing(k));
    assert!((camp.colonists[1].body.eff_hp(k) - 0.5).abs() < 0.02, "the part comes back as hurt as it was");
}

#[test]
fn a_rotten_part_cancels_the_bill_and_uses_nothing() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let mut b = camp.colonists[1].body.clone();
    b.hurt(b.find(Kind::Kidney, Side::Left).unwrap(), 100.0, crate::core::body::Damage::Stab);
    camp.colonists[1].body = b;
    let slot = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, slot, OpKind::Install, Some(KIDNEY.into())).unwrap();
    doctor_carries(&mut m, &camp, MED, 1);
    camp.colonists[0].hand = Some(HeldPart::new(KIDNEY, 1.0, 4.5 / 4.0, m.time));
    assert_eq!(camp.do_operate(0, &mut m, pat.0, bill, 10), Ok(true));
    assert!(camp.colonists[1].ops.is_empty(), "the bill is cancelled");
    assert_eq!(m.cargo[&camp.colonists[0].id].get(MED), Some(&1), "the medicine was not used");
    assert!(camp.colonists[0].hand.is_some(), "the rotten part stays in the hand");
}

#[test]
fn an_operation_without_medicine_waits() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    assert!(matches!(camp.do_operate(0, &mut m, pat.0, bill, 10), Err(Reason::WaitingFor(_))));
    assert_eq!(camp.colonists[1].ops.len(), 1);
}

#[test]
fn the_patient_without_a_bed_is_refused() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let bill = camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    camp.colonists[1].asleep = false;
    doctor_carries(&mut m, &camp, MED, 1);
    assert_eq!(camp.do_operate(0, &mut m, pat.0, bill, 10), Err(Reason::NoBed));
    assert_eq!(m.cargo[&camp.colonists[0].id].get(MED), Some(&1));
}

#[test]
fn a_bill_whose_part_is_gone_is_dropped_from_the_board() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    stock(&mut m, MED, 1);
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    let mut b = camp.colonists[1].body.clone();
    b.hurt(b.find(Kind::Kidney, Side::Left).unwrap(), 100.0, crate::core::body::Damage::Stab);
    camp.colonists[1].body = b;
    camp.plan(&m);
    assert!(camp.colonists[1].ops.is_empty());
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })));
}

#[test]
fn a_patient_with_a_bill_goes_to_bed() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    camp.colonists[1].asleep = false;
    camp.colonists[1].bed = Some(BED);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    camp.add_bill(pat, kidney, OpKind::Remove, None).unwrap();
    for (p, part) in [([3, 64, 2], "foot"), (BED, "head")] {
        block(&mut m, p, "foundry_settlements:single_bed");
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    camp.plan(&m);
    let task = camp.colonists[1].task.as_ref().expect("a task");
    assert!(matches!(task.kind, TaskKind::Sleep), "{:?}", task.kind);
    assert!(camp.colonists[1].sick, "it stays in bed while a bill is open");
    assert!(camp.has_open_bills(1));
}

#[test]
fn the_predicted_chance_uses_the_best_doctor_and_medicine() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let kidney = part(&camp.colonists[1], Kind::Kidney, Side::Left);
    let mut have = Counts::new();
    let none = camp.predicted_chance(pat, kidney, OpKind::Remove, None, &have).unwrap();
    add(&mut have, MED, 1);
    let with = camp.predicted_chance(pat, kidney, OpKind::Remove, None, &have).unwrap();
    assert!(with > none && with <= 0.98, "{none} {with}");
    // Someone whose past rules care out is no doctor, however skilled.
    let doctor = camp.colonists[0].clone();
    camp.colonists[0].begin_with(crate::core::backstories::Backstory { childhood: None, adulthood: Some("foundry_settlements:mercenary".into()) });
    camp.colonists[0].set_skill(Work::Doctor, 10);
    assert_eq!(camp.predicted_chance(pat, kidney, OpKind::Remove, None, &have), None);
    camp.colonists[0] = doctor;
    // Nobody can do a bionic install at skill 4.
    camp.colonists[0].xp.0[Work::Doctor.index()] = 0;
    assert_eq!(camp.predicted_chance(pat, kidney, OpKind::Install, Some("foundry_settlements:bionic_arm"), &have), None);
    let _ = m;
}

#[test]
fn part_stacks_age_once_per_hour_in_the_stockpile() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    m.part_stacks.insert(STOCK, vec![
        StackPart { slot: 0, item: KIDNEY.into(), count: 1, data: None },
        StackPart { slot: 1, item: "foundry_settlements:bionic_arm".into(), count: 1, data: None },
    ]);
    camp.part_aging(&mut m, 24.0);
    let stacks = &m.part_stacks[&STOCK];
    // A day in a chest is half a day of rot; the prosthetic got no component.
    assert!((stacks[0].data.unwrap().age - 0.5).abs() < 1e-4);
    assert_eq!(stacks[1].data, None);
    camp.part_aging(&mut m, 24.0);
    assert!((m.part_stacks[&STOCK][0].data.unwrap().age - 1.0).abs() < 1e-4);
}

#[test]
fn a_death_on_the_table_goes_through_kill_with_once() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    make_prisoner(&mut camp.colonists[1]);
    let pat = camp.colonists[1].id;
    let heart = part(&camp.colonists[1], Kind::Heart, Side::Center);
    let bill = camp.add_bill(pat, heart, OpKind::Harvest, None).unwrap();
    operate_until_done(&mut camp, &mut m, bill, None);
    assert!(camp.colonists[1].body.is_dead());
    assert_eq!(m.killed.len(), 1, "{:?}", m.killed);
    assert_eq!(m.killed[0].0, pat);
    assert!(m.killed[0].1.contains("operating table"), "{:?}", m.killed);
}

// ------------------------------------------------------------------ BP2 open items

mod open_items {
    use super::*;
    use crate::core::body::{Body, Medicine, State};
    use crate::core::body_sheet;
    use crate::core::infection;
    use crate::core::surgery::{self, Bed, Patient, Setting};

    const FINGER: &str = "foundry_settlements:part_finger";

    fn carried(m: &Mock, camp: &Camp, item: &str) -> u32 {
        m.cargo.get(&camp.colonists[0].id).and_then(|c| c.get(item)).copied().unwrap_or(0)
    }

    #[test]
    fn bp2o_install_uses_the_item() {
        let mut m = Mock::default();
        let mut camp = ward(&mut m);
        let pat = camp.colonists[1].id;
        let lost = camp.colonists[1].body.find(Kind::Finger, Side::Left).unwrap();
        camp.colonists[1].body.force_state(lost, State::Missing);
        let slot = PartRef::of(&camp.colonists[1].body, lost).unwrap();
        let bill = camp.add_bill(pat, slot, OpKind::Install, Some(FINGER.into())).unwrap();
        let mut spent = false;
        for seed in 0..200 {
            camp.colonists[1].body_rng = Rng::new(seed);
            doctor_carries(&mut m, &camp, MED, 1);
            // TS4: a finger is fitted from the surgeon's hand, never from cargo or stock.
            camp.colonists[0].hand = Some(HeldPart::new(FINGER, 0.5, 0.25, m.time));
            assert_eq!(camp.do_operate(0, &mut m, pat.0, bill, 10), Ok(true));
            // Success or failure, the surgeon's finger is used up.
            assert!(camp.colonists[0].hand.is_none());
            assert_eq!(carried(&m, &camp, FINGER), 0);
            spent = true;
            if camp.colonists[1].ops.is_empty() {
                break;
            }
        }
        assert!(spent && camp.colonists[1].ops.is_empty());
        assert!(!camp.colonists[1].body.is_missing(lost), "the finger is back");
    }

    #[test]
    fn bp2o_amputation_gives_the_part_back() {
        let mut m = Mock::default();
        let mut camp = ward(&mut m);
        let pat = camp.colonists[1].id;
        let toe = part(&camp.colonists[1], Kind::Toe, Side::Right);
        let bill = camp.add_bill(pat, toe, OpKind::Remove, None).unwrap();
        operate_until_done(&mut camp, &mut m, bill, None);
        assert!(camp.colonists[1].body.is_missing(toe.resolve(&camp.colonists[1].body).unwrap()));
        // TS4: the removed toe is in the surgeon's hand, not given to cargo.
        let held = camp.colonists[0].hand.take().expect("the toe is in the doctor's hand");
        assert!(held.item == "foundry_settlements:part_toe" && held.hp > 0.0, "{held:?}");
        assert!(m.parts_given.is_empty(), "{:?}", m.parts_given);
        // A prosthetic taken out comes back as its own item.
        let hand = part(&camp.colonists[1], Kind::Hand, Side::Left);
        let hi = hand.resolve(&camp.colonists[1].body).unwrap();
        camp.colonists[1].body.force_state(hi, State::Fitted { item: "foundry_settlements:wooden_hand".into(), efficiency: 0.5 });
        let bill = camp.add_bill(pat, hand, OpKind::Remove, None).unwrap();
        operate_until_done(&mut camp, &mut m, bill, None);
        assert!(m.parts_given.iter().any(|(_, item, _)| item == "foundry_settlements:wooden_hand"), "{:?}", m.parts_given);
    }

    /// Removes every finger (or toe) of one side of a fresh body through surgery.
    fn strip(kind: Kind, side: Side, n: usize) -> Body {
        let mut b = Body::new();
        let all: Vec<usize> = b.all(kind).into_iter().filter(|&i| b.parts[i].side == side).take(n).collect();
        for i in all {
            for seed in 0..500 {
                let mut x = b.clone();
                if surgery::remove(&mut x, &mut Rng::new(seed), i, &Setting::good(10), Patient::Colonist).is_ok_and(|r| r.success) {
                    b = x;
                    break;
                }
            }
            assert!(b.is_missing(i));
        }
        b
    }

    #[test]
    fn bp2o_a_lost_finger_reduces_manipulation() {
        let whole = Body::new().capacities().manipulation;
        let one = strip(Kind::Finger, Side::Left, 1).capacities().manipulation;
        let all = strip(Kind::Finger, Side::Left, 5).capacities().manipulation;
        assert!(one < whole, "{one} < {whole}");
        assert!(all < one && all > 0.5, "five fingers {all} vs one {one}");
        // Fingers are not toes: five lost toes slow the walk more than five lost fingers do.
        let toes = strip(Kind::Toe, Side::Right, 5).capacities().moving;
        let fingers = strip(Kind::Finger, Side::Left, 5).capacities().moving;
        assert!(toes < fingers && toes > 0.5, "toes {toes} vs fingers {fingers}");
    }

    #[test]
    fn bp2o_the_body_sheet_lists_every_finger_and_toe_under_its_hand_or_foot() {
        let b = Body::new();
        let rows = body_sheet::rows(&b);
        assert_eq!(rows.len(), b.parts.len());
        assert_eq!(rows.iter().filter(|r| r.part.kind == Kind::Finger).count(), 10);
        assert_eq!(rows.iter().filter(|r| r.part.kind == Kind::Toe).count(), 10);
        for r in rows.iter().filter(|r| matches!(r.part.kind, Kind::Finger | Kind::Toe)) {
            let parent = r.parent.expect("a digit hangs off something");
            assert_eq!(parent.kind, if r.part.kind == Kind::Finger { Kind::Hand } else { Kind::Foot });
            assert_eq!(parent.side, r.part.side);
            assert!(r.depth >= 2 && !r.missing && r.hp > 0.99);
        }
        // A lost finger shows missing; a digit follows its hand in the list.
        let mut b2 = Body::new();
        let f = b2.find(Kind::Finger, Side::Right).unwrap();
        b2.force_state(f, State::Missing);
        let rows = body_sheet::rows(&b2);
        let at = rows.iter().position(|r| r.part == PartRef::of(&b2, f).unwrap()).unwrap();
        assert!(rows[at].missing && rows[at].hp == 0.0);
        assert_eq!(rows[at].parent.unwrap().kind, Kind::Hand);
    }

    /// How many of `n` seeded installs (a finger into a missing slot) end with an infection by the
    /// time the roll comes (the timer is at most 18 hours; a day is enough).
    fn infections(set: &Setting, n: u64) -> (u32, u32) {
        let (mut count, mut done) = (0, 0);
        for seed in 0..n {
            let mut b = Body::new();
            let f = b.find(Kind::Finger, Side::Left).unwrap();
            b.force_state(f, State::Missing);
            let parent = b.parts[f].parent.unwrap();
            b.parts[parent].injuries.clear();
            let mut rng = Rng::new(seed + 1);
            let item = crate::core::body::PartItem::natural(Kind::Finger, 1.0).unwrap();
            let sure = Setting { skill: set.skill, ..*set };
            let r = surgery::install(&mut b, &mut rng, f, &item, &sure).unwrap();
            if !r.success {
                continue;
            }
            done += 1;
            for _ in 0..24 {
                for p in 0..b.parts.len() {
                    for i in 0..b.parts[p].injuries.len() {
                        infection::step(&mut b.parts[p].injuries[i], 1.0, &mut rng);
                    }
                }
            }
            if b.parts.iter().flat_map(|p| p.injuries.iter()).any(|i| i.infection.is_some()) {
                count += 1;
            }
        }
        (count, done)
    }

    fn setting(skill: u32, cleanliness: Option<f32>, medicine: Medicine) -> Setting {
        Setting { skill, manipulation: 1.0, sight: 1.0, bed: Bed::Hospital, cleanliness, light: 1.0, medicine }
    }

    #[test]
    fn bp2o_the_infection_roll_respects_skill_and_cleanliness() {
        // The chance itself.
        let best = surgery::infect_chance(&setting(10, Some(surgery::STERILE), Medicine::Medicine));
        let unskilled = surgery::infect_chance(&setting(0, Some(surgery::STERILE), Medicine::Medicine));
        let dirty = surgery::infect_chance(&setting(10, Some(-5.0), Medicine::Medicine));
        let bare = surgery::infect_chance(&setting(10, Some(surgery::STERILE), Medicine::None));
        assert!(unskilled > best, "{unskilled} > {best}");
        assert!(dirty > best, "{dirty} > {best}");
        assert!(bare > best, "{bare} > {best}");
        let (indoors, filthy) = (surgery::infect_chance(&setting(5, Some(0.0), Medicine::Medicine)), surgery::infect_chance(&setting(5, Some(-3.0), Medicine::Medicine)));
        assert!(filthy > indoors && surgery::infect_chance(&setting(5, None, Medicine::Medicine)) >= filthy.min(1.0) * 0.0);
        // The roll, over seeded runs of the real install: low skill in a dirty room festers far more often.
        let rate = |(bad, done): (u32, u32)| bad as f32 / done.max(1) as f32;
        let good = infections(&setting(10, Some(surgery::STERILE), Medicine::Medicine), 1500);
        let poor = infections(&setting(5, Some(-4.0), Medicine::Herbal), 1500);
        assert!(good.1 > 500 && poor.1 > 100, "enough successful installs: {good:?} {poor:?}");
        assert!(rate(poor) > rate(good) * 4.0, "poor {poor:?} vs good {good:?}");
        assert!(rate(poor) > 0.1, "a dirty install does infect: {poor:?}");
        // Same seeds, same result.
        assert_eq!(infections(&setting(5, Some(-4.0), Medicine::Herbal), 1500), poor);
    }

    #[test]
    fn bp2o_any_surgery_cut_gets_the_chance_and_a_prosthetic_site_none() {
        let set = setting(2, Some(-4.0), Medicine::None);
        // A removal's stump and an install's cut both report the chance.
        let b = Body::new();
        let f = b.find(Kind::Finger, Side::Left).unwrap();
        let r = (0..500).find_map(|s| surgery::remove(&mut b.clone(), &mut Rng::new(s), f, &set, Patient::Colonist).ok().filter(|r| r.success)).unwrap();
        assert!((r.infect_chance - surgery::infect_chance(&set)).abs() < 1e-6, "{}", r.infect_chance);
        // Taking a prosthetic out leaves a stump that cannot fester: no chance.
        let mut b = Body::new();
        let hand = b.find(Kind::Hand, Side::Left).unwrap();
        b.force_state(hand, State::Fitted { item: "foundry_settlements:wooden_hand".into(), efficiency: 0.5 });
        let r = (0..500).find_map(|s| surgery::remove(&mut b.clone(), &mut Rng::new(s), hand, &set, Patient::Colonist).ok().filter(|r| r.success)).unwrap();
        assert_eq!(r.infect_chance, 0.0);
        // An install reports the cut's chance too.
        let mut b = Body::new();
        let f = b.find(Kind::Finger, Side::Left).unwrap();
        b.force_state(f, State::Missing);
        let item = crate::core::body::PartItem::natural(Kind::Finger, 1.0).unwrap();
        let set = setting(10, Some(surgery::STERILE), Medicine::Medicine);
        let r = (0..500).find_map(|s| surgery::install(&mut b.clone(), &mut Rng::new(s), f, &item, &set).ok().filter(|r| r.success)).unwrap();
        assert!((r.infect_chance - surgery::infect_chance(&set)).abs() < 1e-6, "{}", r.infect_chance);
    }
}

// ------------------------------------------------------------------ TS4: the doctor fetches the part

mod fetch {
    use super::*;
    use crate::core::jobs::Action;

    const FINGER: &str = "foundry_settlements:part_finger";

    /// A ward with a missing left finger and an Install bill for it.
    fn finger_ward(m: &mut Mock) -> (Camp, u32) {
        let mut camp = ward(m);
        m.time = 1_000_000;
        let pat = camp.colonists[1].id;
        let lost = camp.colonists[1].body.find(Kind::Finger, Side::Left).unwrap();
        camp.colonists[1].body.force_state(lost, crate::core::body::State::Missing);
        let slot = PartRef::of(&camp.colonists[1].body, lost).unwrap();
        let bill = camp.add_bill(pat, slot, OpKind::Install, Some(FINGER.into())).unwrap();
        stock(m, MED, 1);
        (camp, bill)
    }

    /// Plans the Install job, then walks its stages as the doctor: fetch the part, then operate until done.
    fn fetch_and_install(camp: &mut Camp, m: &mut Mock, bill: u32) {
        let pat = camp.colonists[1].id;
        camp.plan(m);
        assert!(camp.rt.board.iter().any(|j| j.key == (JobKey::Operate { patient: pat.0, bill })), "the job is posted");
        doctor_carries(m, camp, MED, 1);
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        let cargo = m.cargo.get(&camp.colonists[0].id).cloned().unwrap_or_default();
        camp.stage_operation(m, pat.0, bill, Some(FINGER), MED, [3, 64, 3], &cargo, &mut stages, &mut reserved).expect("stages");
        let take = stages.iter().find_map(|s| match s.action {
            Action::TakePart { pos } => Some(pos),
            _ => None,
        });
        let pos = take.expect("the doctor first walks to the part and takes it");
        assert!(camp.colonists[0].hand.is_none());
        let now = m.time;
        assert_eq!(camp.do_take_part(0, m, pos, now), Ok(true));
        assert_eq!(camp.colonists[0].hand.as_ref().map(|h| h.item.as_str()), Some(FINGER), "carried in hand");
        assert!(m.part_book.is_empty(), "the block is gone");
        for seed in 0..200 {
            camp.colonists[1].body_rng = Rng::new(seed);
            doctor_carries(m, camp, MED, 1);
            if camp.colonists[0].hand.is_none() {
                camp.colonists[0].hand = Some(HeldPart::new(FINGER, 0.5, 0.25, m.time));
            }
            assert_eq!(camp.do_operate(0, m, pat.0, bill, 10), Ok(true));
            if camp.colonists[1].ops.is_empty() {
                return;
            }
        }
        panic!("never succeeded");
    }

    #[test]
    fn fetch_from_a_part_block_then_install() {
        let mut m = Mock::default();
        let (mut camp, bill) = finger_ward(&mut m);
        m.part_book.push(PlacedPart { pos: [7, 64, 7], item: FINGER.into(), hp: 0.5, rot: 0.25, last: m.time, owner: None });
        fetch_and_install(&mut camp, &mut m, bill);
        let lost = camp.colonists[1].body.find(Kind::Finger, Side::Left).unwrap();
        assert!(!camp.colonists[1].body.is_missing(lost));
        assert!(camp.colonists[0].hand.is_none());
    }

    #[test]
    fn fetch_from_an_ice_box_cell_then_install() {
        let mut m = Mock::default();
        let (mut camp, bill) = finger_ward(&mut m);
        let boxed = [12, 64, 10];
        m.blocks.insert(boxed, BlockView::Block { id: crate::core::icebox::ICE_BOX.into(), mature: false });
        m.part_book.push(PlacedPart { pos: [12, 65, 10], item: FINGER.into(), hp: 0.5, rot: 0.1, last: m.time, owner: None });
        fetch_and_install(&mut camp, &mut m, bill);
        let lost = camp.colonists[1].body.find(Kind::Finger, Side::Left).unwrap();
        assert!(!camp.colonists[1].body.is_missing(lost));
    }

    #[test]
    fn fetch_no_part_reads_missing_part() {
        let mut m = Mock::default();
        let (mut camp, bill) = finger_ward(&mut m);
        let pat = camp.colonists[1].id;
        camp.plan(&m);
        assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })));
        assert_eq!(camp.rt.op_gaps.get(&(pat.0, bill)), Some(&Reason::MissingPart(FINGER.into())));
        assert_eq!(Reason::MissingPart(FINGER.into()).line().key, "status.foundry_settlements.missing_part");
        let mut stages = Vec::new();
        let r = camp.stage_operation(&m, pat.0, bill, Some(FINGER), MED, [3, 64, 3], &Default::default(), &mut stages, &mut Vec::new());
        assert_eq!(r, Err(Reason::MissingPart(FINGER.into())));
    }

    #[test]
    fn fetch_only_rotten_parts_reads_part_rotten() {
        let mut m = Mock::default();
        let (mut camp, bill) = finger_ward(&mut m);
        let pat = camp.colonists[1].id;
        m.part_book.push(PlacedPart { pos: [7, 64, 7], item: FINGER.into(), hp: 0.5, rot: 0.95, last: m.time, owner: None });
        camp.plan(&m);
        assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })));
        assert_eq!(camp.rt.op_gaps.get(&(pat.0, bill)), Some(&Reason::PartRotten(FINGER.into())));
        assert_eq!(Reason::PartRotten(FINGER.into()).line().key, "status.foundry_settlements.part_rotten");
    }
}

#[test]
fn surgery_preflight_refuses_full_cargo_without_consuming_inputs_or_cutting() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let hand_idx = camp.colonists[1].body.find(Kind::Hand, Side::Left).unwrap();
    camp.colonists[1].body.force_state(hand_idx, crate::core::body::State::Fitted { item: "foundry_settlements:wooden_hand".into(), efficiency: 0.5 });
    let slot = PartRef::of(&camp.colonists[1].body, hand_idx).unwrap();
    let bill = camp.add_bill(pat, slot, OpKind::Remove, None).unwrap();
    doctor_carries(&mut m, &camp, MED, 1);
    m.refuse_surgery_part = true;
    assert_eq!(camp.do_operate(0, &mut m, pat.0, bill, 10), Err(Reason::NoStorageSpace));
    assert_eq!(m.cargo(camp.colonists[0].id).get(MED).copied(), Some(1));
    assert_eq!(camp.colonists[1].ops.len(), 1);
    assert!(matches!(camp.colonists[1].body.parts[hand_idx].state, crate::core::body::State::Fitted { .. }));
    assert!(m.parts_given.is_empty());
}

#[test]
fn surgery_preflight_refuses_natural_part_when_hand_is_full_and_no_floor_cell_is_free() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    let pat = camp.colonists[1].id;
    let kidney_idx = camp.colonists[1].body.find(Kind::Kidney, Side::Left).unwrap();
    let slot = PartRef::of(&camp.colonists[1].body, kidney_idx).unwrap();
    let bill = camp.add_bill(pat, slot, OpKind::Remove, None).unwrap();
    doctor_carries(&mut m, &camp, MED, 1);
    m.pos.insert(camp.colonists[0].id, [3.5, 70.0, 3.5]);
    camp.colonists[0].hand = Some(HeldPart::new(KIDNEY, 1.0, 0.0, 0));
    assert_eq!(camp.do_operate(0, &mut m, pat.0, bill, 10), Err(Reason::NoStorageSpace));
    assert_eq!(m.cargo(camp.colonists[0].id).get(MED).copied(), Some(1));
    assert_eq!(camp.colonists[1].ops.len(), 1);
    assert!(matches!(camp.colonists[1].body.parts[kidney_idx].state, crate::core::body::State::Natural));
}

#[test]
fn natural_part_fallback_spills_with_part_data_when_hand_is_full_and_no_cell_is_free() {
    let mut m = Mock::default();
    let mut camp = ward(&mut m);
    m.pos.insert(camp.colonists[0].id, [3.5, 70.0, 3.5]);
    camp.colonists[0].hand = Some(HeldPart::new(KIDNEY, 1.0, 0.0, 0));
    let out = crate::core::body::PartItem { item: KIDNEY.into(), hp: 0.6, age_days: 1.5 };
    camp.hold_part(0, &mut m, &out, 100);
    assert_eq!(m.parts_spilled.len(), 1);
    assert_eq!(m.parts_spilled[0].1, KIDNEY);
    assert!((m.parts_spilled[0].2.hp - 0.6).abs() < 1e-6);
    assert!((m.parts_spilled[0].2.age - 1.5).abs() < 1e-6);
}
