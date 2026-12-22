//! BP2: surgery numbers, gates, mood and the moved BP2 body tests (the BN1 ones stay in `body_tests.rs`
//! and still reach surgery through `body::surgery`).

use crate::core::bionics::Tier;
use crate::core::body::*;
use crate::core::surgery::{self, Bed, Op, OpBill, OpKind, PartRef, Patient, Refusal, Setting};
use crate::core::thoughts::ThoughtBook;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn at(b: &Body, k: Kind, s: Side) -> usize {
    b.find(k, s).unwrap()
}

fn heart(b: &Body) -> usize {
    at(b, Kind::Heart, Side::Center)
}

/// The worst table: no skill, a bed but no hospital bed, dark, filthy, no medicine.
fn worst() -> Setting {
    Setting { skill: 0, manipulation: 1.0, sight: 1.0, bed: Bed::Bed, cleanliness: Some(-5.0), light: 0.0, medicine: Medicine::None }
}

/// Everything at 1.0 except what a test varies: plain bed, a room whose factor is exactly the sterile
/// 1.018, full light, medicine.
fn plain(skill: u32) -> Setting {
    Setting { skill, manipulation: 1.0, sight: 1.0, bed: Bed::Bed, cleanliness: Some(surgery::STERILE), light: 1.0, medicine: Medicine::Medicine }
}

/// Tries seeds until the operation succeeds; returns the body afterwards and the report.
fn until_success(body: &Body, mut op: impl FnMut(&mut Body, &mut Rng) -> Result<surgery::Report, Refusal>) -> (Body, surgery::Report) {
    for seed in 0..500 {
        let mut b = body.clone();
        let mut rng = Rng::new(seed);
        let r = op(&mut b, &mut rng).expect("not refused");
        if r.success {
            return (b, r);
        }
    }
    panic!("never succeeded");
}

fn until_failure(body: &Body, mut op: impl FnMut(&mut Body, &mut Rng) -> Result<surgery::Report, Refusal>) -> (Body, surgery::Report) {
    for seed in 0..2000 {
        let mut b = body.clone();
        let mut rng = Rng::new(seed);
        let r = op(&mut b, &mut rng).expect("not refused");
        if !r.success {
            return (b, r);
        }
    }
    panic!("never failed");
}

// ------------------------------------------------------------------------------- the numbers

#[test]
fn success_table() {
    // skill_f x 1.0 x 1.0 x bed 1.0 x clean 1.018 x light 1.0 x potency 1.0 x op_f.
    let remove = Op::Remove(Kind::Kidney);
    let install = Op::InstallProsthetic(Tier::Simple);
    let c = |skill: u32, op| surgery::success_chance(&plain(skill), op);
    assert!(near(c(0, remove), 0.10 * 1.018 * 1.2), "{}", c(0, remove));
    assert!(near(c(5, remove), 0.60 * 1.018 * 1.2));
    assert!(near(c(0, install), 0.10 * 1.018));
    assert!(near(c(5, install), 0.60 * 1.018));
    assert!(near(c(10, install), 0.90 * 1.018));
    assert!(near(c(7, install), (0.60 + 0.06 * 2.0) * 1.018));
    // The cap.
    assert!(near(c(10, remove), 0.98));
    assert!(near(surgery::success_chance(&Setting::good(10), install), 0.98));
    // No medicine: x 0.3. Herbal 0.6, advanced medicine 1.6.
    let none = Setting { medicine: Medicine::None, ..plain(5) };
    assert!(near(surgery::success_chance(&none, install), 0.60 * 1.018 * 0.3));
    let herbal = Setting { medicine: Medicine::Herbal, ..plain(5) };
    assert!(near(surgery::success_chance(&herbal, install), 0.60 * 1.018 * 0.6));
    let glitter = Setting { medicine: Medicine::Advanced, ..plain(3) };
    assert!(near(surgery::success_chance(&glitter, install), 0.40 * 1.018 * 1.6));
}

#[test]
fn doctor_capacities_and_light_scale_the_chance() {
    let install = Op::InstallProsthetic(Tier::Wooden);
    let base = surgery::success_chance(&plain(5), install);
    assert!(near(surgery::success_chance(&Setting { manipulation: 0.5, ..plain(5) }, install), base * 0.5));
    assert!(near(surgery::success_chance(&Setting { sight: 0.8, ..plain(5) }, install), base * 0.8));
    // A bionic doctor's capacity above 1.0 does not help.
    assert!(near(surgery::success_chance(&Setting { manipulation: 1.5, ..plain(5) }, install), base));
    assert!(near(surgery::success_chance(&Setting { light: 0.0, ..plain(5) }, install), base * 0.75));
    assert!(near(surgery::success_chance(&Setting { light: 0.5, ..plain(5) }, install), base * 0.875));
}

#[test]
fn no_bed_refused() {
    let b = Body::new();
    let k = at(&b, Kind::Kidney, Side::Left);
    let none = Setting { bed: Bed::None, ..Setting::good(10) };
    assert_eq!(surgery::remove(&mut b.clone(), &mut Rng::new(1), k, &none, Patient::Colonist).unwrap_err(), Refusal::NoBed);
    assert_eq!(surgery::remove(&mut b.clone(), &mut Rng::new(1), k, &none, Patient::Prisoner).unwrap_err(), Refusal::NoBed);
    let mut gone = b.clone();
    gone.hurt(at(&gone, Kind::Eye, Side::Left), 100.0, Damage::Cut);
    let eye = at(&b, Kind::Eye, Side::Left);
    let item = PartItem::natural(Kind::Eye, 1.0).unwrap();
    assert_eq!(surgery::install(&mut gone, &mut Rng::new(1), eye, &item, &none).unwrap_err(), Refusal::NoBed);
    // A body needs no bed (a corpse operation always works).
    assert!(surgery::remove(&mut b.clone(), &mut Rng::new(1), k, &none, Patient::Corpse { age_days: 0.5 }).unwrap().success);
}

#[test]
fn hospital_bed_1_15() {
    let install = Op::InstallProsthetic(Tier::Wooden);
    let bed = surgery::success_chance(&plain(2), install);
    let hospital = surgery::success_chance(&Setting { bed: Bed::Hospital, ..plain(2) }, install);
    assert!(near(hospital / bed, 1.15), "{hospital} {bed}");
}

#[test]
fn outdoors_0_51() {
    assert!(near(surgery::clean_factor(None), 0.51));
    let install = Op::InstallProsthetic(Tier::Wooden);
    let outdoors = surgery::success_chance(&Setting { cleanliness: None, ..plain(5) }, install);
    assert!(near(outdoors, 0.60 * 0.51));
    // The room's ends: 0.6 at -5, 1.018 at +0.6, a straight line between, clamped beyond.
    assert!(near(surgery::clean_factor(Some(-5.0)), 0.6));
    assert!(near(surgery::clean_factor(Some(-9.0)), 0.6));
    assert!(near(surgery::clean_factor(Some(0.6)), 1.018));
    assert!(near(surgery::clean_factor(Some(3.0)), 1.018));
    let mid = surgery::clean_factor(Some(-2.2));
    assert!(near(mid, 0.6 + 0.418 * 0.5), "{mid}");
}

#[test]
fn remove_1_2_vs_install_1_0() {
    let s = plain(3);
    let rm = surgery::success_chance(&s, Op::Remove(Kind::Eye));
    for op in [Op::InstallNatural(Condition::Fresh), Op::InstallNatural(Condition::Stale), Op::InstallProsthetic(Tier::Wooden), Op::InstallProsthetic(Tier::Advanced)] {
        assert!(near(rm / surgery::success_chance(&s, op), 1.2), "{op:?}");
    }
    // Every limb and organ is the same: extremities no longer differ from organs.
    assert!(near(surgery::success_chance(&s, Op::Remove(Kind::Heart)), rm));
    assert!(near(surgery::success_chance(&s, Op::InstallNatural(Condition::Rotten)), 0.0));
}

// ----------------------------------------------------------------------------------- the gates

#[test]
fn doctor_skill_gates() {
    // Remove 0; wooden 3, simple 4, bionic and advanced 5; a natural part 5.
    assert_eq!(surgery::required_skill(OpKind::Remove, None), 0);
    assert_eq!(surgery::required_skill(OpKind::Harvest, None), 0);
    assert_eq!(surgery::required_skill(OpKind::Install, Some("foundry_settlements:peg_leg")), 3);
    assert_eq!(surgery::required_skill(OpKind::Install, Some("foundry_settlements:simple_prosthetic_arm")), 4);
    assert_eq!(surgery::required_skill(OpKind::Install, Some("foundry_settlements:bionic_arm")), 5);
    assert_eq!(surgery::required_skill(OpKind::Install, Some("foundry_settlements:advanced_bionic_eye")), 5);
    assert_eq!(surgery::required_skill(OpKind::Install, Some("foundry_settlements:part_kidney")), 5);
}

#[test]
fn work_time_and_medicine_per_operation() {
    assert_eq!(surgery::work_secs(OpKind::Remove, None), 30);
    assert_eq!(surgery::work_secs(OpKind::Harvest, None), 30);
    assert_eq!(surgery::work_secs(OpKind::Install, Some("foundry_settlements:part_kidney")), 45);
    // A peg leg (40 s at the bench) is clamped up to 30; an advanced arm (480 s) down to 80.
    assert_eq!(surgery::work_secs(OpKind::Install, Some("foundry_settlements:peg_leg")), 30);
    assert_eq!(surgery::work_secs(OpKind::Install, Some("foundry_settlements:bionic_arm")), 40);
    assert_eq!(surgery::work_secs(OpKind::Install, Some("foundry_settlements:advanced_bionic_arm")), 80);
    assert_eq!(surgery::medicine_needed(OpKind::Remove, None), 1);
    assert_eq!(surgery::medicine_needed(OpKind::Install, Some("foundry_settlements:bionic_arm")), 1);
}

#[test]
fn lethal_removal_refused_for_colonist_allowed_for_prisoner() {
    let b = Body::new();
    let h = heart(&b);
    assert!(surgery::would_kill(&b, h));
    assert_eq!(surgery::remove(&mut b.clone(), &mut Rng::new(1), h, &Setting::good(10), Patient::Colonist).unwrap_err(), Refusal::Lethal);
    let (b2, r) = until_success(&b, |b, rng| surgery::remove(b, rng, h, &Setting::good(10), Patient::Prisoner));
    assert!(b2.is_dead());
    assert!(r.died.is_some());
    assert!(!surgery::would_kill(&b, at(&b, Kind::Kidney, Side::Left)));
}

// -------------------------------------------------------------------------------------- mood

#[test]
fn mood_prisoner_minus30_colonists_minus5_7_5_days() {
    let m = surgery::mood_cost(Patient::Prisoner);
    assert_eq!((m.patient, m.colonists, m.days), (-30.0, -5.0, 7.5));
    let dead = surgery::mood_cost(Patient::DeadColonist { age_days: 0.5 });
    assert_eq!((dead.patient, dead.colonists, dead.days), (0.0, -5.0, 7.5));
    assert_eq!(surgery::mood_cost(Patient::Corpse { age_days: 0.5 }), surgery::MoodHit::default());
    // The report carries it on a success, nothing on a failure.
    let b = Body::new();
    let k = at(&b, Kind::Kidney, Side::Right);
    let (_, r) = until_success(&b, |b, rng| surgery::remove(b, rng, k, &Setting::good(10), Patient::Prisoner));
    assert_eq!(r.mood, m);
    let (_, f) = until_failure(&b, |b, rng| surgery::remove(b, rng, k, &worst(), Patient::Prisoner));
    assert_eq!(f.mood, surgery::MoodHit::default());
    // 7.5 days in ticks.
    assert_eq!(crate::core::death_thoughts::ORGAN_HARVESTED_COLONY.span, 180_000);
}

#[test]
fn psychopath_and_bloodlust_ignore() {
    use crate::core::people::Trait;
    let mut book = ThoughtBook::default();
    assert!(!book.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_COLONY, -5, 0, &[Trait::Psychopath], None));
    assert!(!book.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_COLONY, -5, 0, &[Trait::Bloodlust], None));
    assert!(book.list.is_empty());
    assert!(book.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_COLONY, -5, 0, &[], None));
    // The victim's own thought is nobody's to ignore.
    assert!(book.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_MINE, -30, 0, &[Trait::Psychopath], None));
}

#[test]
fn colonist_own_removal_no_mood() {
    let b = Body::new();
    let k = at(&b, Kind::Kidney, Side::Left);
    let (_, r) = until_success(&b, |b, rng| surgery::remove(b, rng, k, &Setting::good(8), Patient::Colonist));
    assert_eq!(r.mood, surgery::MoodHit::default());
    // A stranger's body: nothing either.
    let (_, r) = until_success(&b, |b, rng| surgery::remove(b, rng, k, &Setting::good(8), Patient::Corpse { age_days: 1.0 }));
    assert_eq!(r.mood, surgery::MoodHit::default());
}

#[test]
fn stack_x0_75_max5() {
    let mut book = ThoughtBook::default();
    for _ in 0..7 {
        book.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_COLONY, -5, 0, &[], None);
    }
    assert_eq!(book.list.len(), 5, "at most five stacks");
    // -5 x (1 + 0.75 + 0.5625 + 0.421875 + 0.31640625) = -15.2539, on the doubled mood scale -30.5 -> -31.
    assert_eq!(book.total(1, &[]), -31);
    let mut mine = ThoughtBook::default();
    mine.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_MINE, -30, 0, &[], None);
    mine.add_def(&crate::core::death_thoughts::ORGAN_HARVESTED_MINE, -30, 0, &[], None);
    // -30 - 22.5 = -52.5, doubled -105.
    assert_eq!(mine.total(1, &[]), -105);
    // Gone after 7.5 days.
    assert_eq!(book.total(crate::core::death_thoughts::ORGAN_HARVESTED_COLONY.span, &[]), 0);
}

// ------------------------------------------------------------------------------------- bills

#[test]
fn bill_resolves_part_after_save_load() {
    let mut b = Body::new();
    // Lose the left kidney and a finger so indexes would shift if they were stored.
    b.hurt(at(&b, Kind::Kidney, Side::Left), 100.0, Damage::Stab);
    let finger = b.all(Kind::Finger)[3];
    let want = PartRef::of(&b, finger).unwrap();
    assert_eq!(want.index, 3);
    let bill = OpBill { id: 7, part: want, op: OpKind::Remove, item: Some("x".into()) };
    let json = serde_json::to_string(&(&b, &bill)).unwrap();
    let (b2, bill2): (Body, OpBill) = serde_json::from_str(&json).unwrap();
    assert_eq!(bill2, bill);
    assert_eq!(bill2.part.resolve(&b2), Some(finger));
    assert_eq!(PartRef { kind: Kind::Heart, side: Side::Left, index: 0 }.resolve(&b2), None);
    // A bill from before the item field existed loads with none.
    let old: OpBill = serde_json::from_str(r#"{"id":1,"part":{"kind":"Eye","side":"Left","index":0},"op":"Remove"}"#).unwrap();
    assert_eq!(old.item, None);
}

// ------------------------------------------------------------- the moved BP2 body tests

#[test]
fn removing_a_kidney_gives_an_item_and_leaves_one() {
    let b = Body::new();
    let k = at(&b, Kind::Kidney, Side::Left);
    let (b2, r) = until_success(&b, |b, rng| surgery::remove(b, rng, k, &Setting::good(8), Patient::Colonist));
    let item = r.item.unwrap();
    assert_eq!(item.item, "foundry_settlements:part_kidney");
    assert!(near(item.hp, 1.0));
    assert!(b2.is_missing(k));
    assert!(!b2.is_dead());
    assert_eq!(r.mood, surgery::MoodHit::default());
}

#[test]
fn a_colonist_cannot_give_what_would_kill_them() {
    let b = Body::new();
    let mut rng = Rng::new(1);
    let mut x = b.clone();
    assert_eq!(surgery::remove(&mut x, &mut rng, heart(&b), &Setting::good(10), Patient::Colonist).unwrap_err(), Refusal::Lethal);
    let liver = at(&b, Kind::Liver, Side::Center);
    assert_eq!(surgery::remove(&mut x, &mut rng, liver, &Setting::good(10), Patient::Colonist).unwrap_err(), Refusal::Lethal);
    assert_eq!(x, b, "refusal changes nothing");
    // One kidney, one lung are fine.
    let lung = at(&b, Kind::Lung, Side::Left);
    assert!(surgery::remove(&mut x, &mut rng, lung, &Setting::good(10), Patient::Colonist).is_ok());
}

#[test]
fn head_brain_torso_and_spine_cannot_be_taken_out() {
    let b = Body::new();
    for k in [Kind::Head, Kind::Brain, Kind::Torso, Kind::Spine, Kind::Neck] {
        let mut x = b.clone();
        let i = at(&b, k, Side::Center);
        assert_eq!(surgery::remove(&mut x, &mut Rng::new(1), i, &Setting::good(10), Patient::Prisoner).unwrap_err(), Refusal::NotRemovable, "{k:?}");
    }
}

#[test]
fn harvesting_a_prisoner_can_kill_and_costs_mood() {
    let b = Body::new();
    let h = heart(&b);
    let (b2, r) = until_success(&b, |b, rng| surgery::remove(b, rng, h, &Setting::good(10), Patient::Prisoner));
    assert_eq!(r.item.as_ref().unwrap().item, "foundry_settlements:part_heart");
    assert_eq!(r.died, Some(Death::Heart));
    assert!(b2.is_dead());
    assert!(r.mood.colonists < 0.0 && r.mood.patient < 0.0 && r.mood.days > 0.0);
}

#[test]
fn the_recently_dead_give_parts_without_failure() {
    let b = Body::new();
    let eye = at(&b, Kind::Eye, Side::Right);
    let worst = worst();
    for seed in 0..30 {
        let mut x = b.clone();
        let r = surgery::remove(&mut x, &mut Rng::new(seed), eye, &worst, Patient::Corpse { age_days: 1.5 }).unwrap();
        assert!(r.success);
        assert!(near(r.item.as_ref().unwrap().age_days, 1.5), "the part is as old as the body");
        assert_eq!(r.mood, surgery::MoodHit::default());
    }
    let mut x = b.clone();
    assert_eq!(surgery::remove(&mut x, &mut Rng::new(1), eye, &worst, Patient::Corpse { age_days: 4.5 }).unwrap_err(), Refusal::Rotten);
    let r = surgery::remove(&mut x, &mut Rng::new(1), eye, &worst, Patient::DeadColonist { age_days: 0.5 }).unwrap();
    assert!(r.mood.colonists < 0.0, "colonists mind a dead friend being cut up");
}

#[test]
fn a_part_comes_out_with_the_health_it_had() {
    let mut b = Body::new();
    let lung = at(&b, Kind::Lung, Side::Left);
    b.hurt(lung, 6.0, Damage::Stab);
    let r = surgery::remove(&mut b, &mut Rng::new(1), lung, &Setting::good(10), Patient::Corpse { age_days: 0.0 }).unwrap();
    assert!(near(r.item.unwrap().hp, 0.6));
}

#[test]
fn a_failed_removal_hurts_the_patient_and_keeps_the_part() {
    let b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    let poor = worst();
    let (b2, r) = until_failure(&b, |b, rng| surgery::remove(b, rng, arm, &poor, Patient::Colonist));
    assert!(r.item.is_none());
    assert!(!r.hits.is_empty());
    assert!(!b2.is_missing(arm) || b2.parts[arm].injuries.is_empty());
    assert!(b2.parts.iter().any(|p| !p.injuries.is_empty()));
}

#[test]
fn transplants_install_a_natural_part_and_save_a_life() {
    // A heart from a body, into a patient whose heart was destroyed (kept alive for the test).
    let donor = Body::new();
    let item = surgery::remove(&mut donor.clone(), &mut Rng::new(1), heart(&donor), &Setting::good(10), Patient::Corpse { age_days: 0.2 }).unwrap().item.unwrap();
    let mut patient = Body::new();
    patient.hurt(heart(&patient), 100.0, Damage::Stab);
    assert!(patient.is_dead());
    let h = heart(&patient);
    let (b2, r) = until_success(&patient, |b, rng| surgery::install(b, rng, h, &item, &Setting::good(10)));
    assert!(r.success);
    assert!(!b2.is_dead(), "{:?}", b2.death());
    assert!(near(b2.capacities().blood_pumping, 1.0));
}

#[test]
fn installing_a_limb_brings_back_hand_and_fingers() {
    let mut b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    b.hurt(arm, 100.0, Damage::Cut);
    let item = PartItem::natural(Kind::Arm, 1.0).unwrap();
    let (b2, _) = until_success(&b, |b, rng| surgery::install(b, rng, arm, &item, &Setting::good(10)));
    assert!(near(b2.capacities().manipulation, 1.0));
    assert!(!b2.is_missing(b2.find(Kind::Hand, Side::Left).unwrap()));
}

#[test]
fn a_hurt_part_comes_back_hurt() {
    let mut b = Body::new();
    let eye = at(&b, Kind::Eye, Side::Left);
    b.hurt(eye, 50.0, Damage::Cut);
    let item = PartItem::natural(Kind::Eye, 0.4).unwrap();
    let (b2, _) = until_success(&b, |b, rng| surgery::install(b, rng, eye, &item, &Setting::good(10)));
    assert!(near(b2.eff(eye), 0.4));
}

#[test]
fn install_refuses_the_wrong_slot_occupied_slot_and_rotten_part() {
    let b = Body::new();
    let mut x = b.clone();
    let mut rng = Rng::new(1);
    let heart_item = PartItem::natural(Kind::Heart, 1.0).unwrap();
    let eye = at(&b, Kind::Eye, Side::Left);
    assert_eq!(surgery::install(&mut x, &mut rng, eye, &heart_item, &Setting::good(10)).unwrap_err(), Refusal::WrongSlot);
    assert_eq!(surgery::install(&mut x, &mut rng, heart(&b), &heart_item, &Setting::good(10)).unwrap_err(), Refusal::SlotOccupied);
    let mut gone = b.clone();
    gone.hurt(heart(&b), 100.0, Damage::Stab);
    let mut rotten = heart_item.clone();
    rotten.tick_days(5.0, Storage::Open);
    assert_eq!(surgery::install(&mut gone, &mut rng, heart(&b), &rotten, &Setting::good(10)).unwrap_err(), Refusal::Rotten);
    let junk = PartItem { item: "foundry_settlements:nothing".into(), hp: 1.0, age_days: 0.0 };
    assert_eq!(surgery::install(&mut x, &mut rng, eye, &junk, &Setting::good(10)).unwrap_err(), Refusal::UnknownItem);
    assert_eq!(surgery::install(&mut x, &mut rng, 999, &heart_item, &Setting::good(10)).unwrap_err(), Refusal::NoSuchPart);
}

#[test]
fn a_failed_install_uses_the_part_up_and_wounds_the_patient() {
    let mut b = Body::new();
    let eye = at(&b, Kind::Eye, Side::Left);
    b.hurt(eye, 50.0, Damage::Cut);
    let item = PartItem::natural(Kind::Eye, 1.0).unwrap();
    let poor = worst();
    let (b2, r) = until_failure(&b, |b, rng| surgery::install(b, rng, eye, &item, &poor));
    assert!(r.consumed);
    assert!(!r.hits.is_empty());
    assert!(b2.is_missing(eye) || !b2.parts[b2.parts[eye].parent.unwrap()].injuries.is_empty());
}

#[test]
fn removed_parts_rot_unless_kept_cold() {
    let mut open = PartItem::natural(Kind::Kidney, 1.0).unwrap();
    open.tick_days(1.0, Storage::Open);
    assert_eq!(open.condition(), Condition::Fresh);
    open.tick_days(1.5, Storage::Open);
    assert_eq!(open.condition(), Condition::Stale);
    open.tick_days(2.0, Storage::Open);
    assert_eq!(open.condition(), Condition::Rotten);

    let mut chest = PartItem::natural(Kind::Kidney, 1.0).unwrap();
    chest.tick_days(6.0, Storage::Container);
    assert_eq!(chest.condition(), Condition::Stale);
    chest.tick_days(4.0, Storage::Container);
    assert_eq!(chest.condition(), Condition::Rotten);

    let mut cold = PartItem::natural(Kind::Kidney, 1.0).unwrap();
    cold.tick_days(400.0, Storage::Cold);
    assert_eq!(cold.condition(), Condition::Fresh);

    let mut steel = PartItem::artificial("foundry_settlements:bionic_arm", 1.0);
    steel.tick_days(400.0, Storage::Open);
    assert_eq!(steel.condition(), Condition::Fresh);
}


// ------------------------------------------------------------------------------ BP1 infection seam

fn stump_wound(b: &Body, hand: usize) -> Injury {
    let parent = b.parts[hand].parent.unwrap();
    b.parts[parent].injuries.last().cloned().expect("a stump wound")
}

#[test]
fn a_removal_cut_may_infect_by_the_rooms_cleanliness() {
    let b = Body::new();
    let hand = b.find(Kind::Hand, Side::Left).unwrap();
    let chances = |set: Setting| {
        let (b2, _) = until_success(&b, |b, rng| surgery::remove(b, rng, hand, &set, Patient::Colonist));
        let w = stump_wound(&b2, hand);
        assert!(w.infect_in.is_some_and(|h| (6.0..=18.0).contains(&h)), "the timer is 6 to 18 hours");
        w.infect_p
    };
    let sterile = chances(Setting::good(10));
    let indoors = chances(Setting { cleanliness: Some(0.0), ..Setting::good(10) });
    let outdoors = chances(Setting { cleanliness: None, ..Setting::good(10) });
    // Skill 10 and a medicine: the doctor's share is 0.5 x 0.7 on top of the room's.
    let doc = surgery::infect_skill_factor(10) * surgery::infect_medicine_factor(Medicine::Medicine);
    assert!((sterile - 0.15 * 0.32 * doc).abs() < 1e-5, "{sterile}");
    assert!((indoors - 0.15 * 0.5 * doc).abs() < 1e-5, "{indoors}");
    assert!((outdoors - 0.15 * doc).abs() < 1e-5, "{outdoors}");
}

#[test]
fn a_prosthetic_removal_cannot_infect() {
    let mut b = Body::new();
    let hand = b.find(Kind::Hand, Side::Left).unwrap();
    let (b2, _) = until_success(&b, |b, rng| surgery::install(b, rng, hand, &PartItem::artificial("foundry_settlements:wooden_hand", 1.0), &Setting::good(10)));
    b = b2;
    let (b3, r) = until_success(&b, |b, rng| surgery::remove(b, rng, hand, &Setting { cleanliness: None, ..Setting::good(10) }, Patient::Colonist));
    assert!(r.success);
    // The stump is the newest wound on the arm (the install's hairline cut came before it): the removed
    // part was a prosthetic, so the stump cannot fester.
    let parent = b3.parts[hand].parent.unwrap();
    assert!(b3.parts[parent].injuries.last().is_some_and(|i| i.infect_p == 0.0));
}

#[test]
fn removing_a_part_takes_its_infection_with_it() {
    let mut b = Body::new();
    let hand = b.find(Kind::Hand, Side::Left).unwrap();
    b.hurt(hand, 5.0, Damage::Cut);
    b.parts[hand].injuries[0].infection = Some(Infection { severity: 0.4, immunity: 0.1, tended_q: None, tended_left: 0.0 });
    assert!(b.needs_bed());
    let (b2, r) = until_success(&b, |b, rng| surgery::remove(b, rng, hand, &Setting::good(10), Patient::Colonist));
    assert!(r.cured_infection);
    assert!(!b2.needs_bed(), "the infection left with the hand");
    // Nothing infected, nothing cured.
    let (_, r) = until_success(&Body::new(), |b, rng| surgery::remove(b, rng, hand, &Setting::good(10), Patient::Colonist));
    assert!(!r.cured_infection);
}

#[test]
fn a_botched_cut_may_infect_too() {
    let b = Body::new();
    let kidney = b.find(Kind::Kidney, Side::Left).unwrap();
    let set = Setting { cleanliness: None, ..Setting::good(0) };
    let (b2, r) = until_failure(&b, |b, rng| surgery::remove(b, rng, kidney, &set, Patient::Colonist));
    assert!(!r.success);
    let wound = b2.parts[kidney].injuries.iter().find(|i| i.kind == Damage::Cut).expect("the botch's cut");
    let doc = surgery::infect_skill_factor(0) * surgery::infect_medicine_factor(Medicine::Medicine);
    assert!((wound.infect_p - 0.15 * doc).abs() < 1e-5, "{}", wound.infect_p);
}
