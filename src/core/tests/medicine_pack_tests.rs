use super::super::body::{ADVANCED_MEDICINE, Damage, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, Kind, Medicine, Rng, Side, tend_quality};
use super::super::jobs::{Action, Detail, Job};
use super::*;

const AWAY: Pos = [500, 64, 0];

fn wounded(m: &mut Mock) -> (Camp, ColonistId) {
    let mut camp = camp_with(2, m);
    let doctor = camp.colonists[0].id;
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    let torso = camp.colonists[1].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[1].body.hurt(torso, 8.0, Damage::Cut);
    (camp, doctor)
}

fn restock(camp: &Camp, m: &Mock, at: Pos) -> (Counts, u32) {
    let job = Job { key: JobKey::Treat { patient: camp.colonists[1].id.0 }, at, urgent: false, detail: Detail::Treat { medicine: String::new() } };
    let (mut cargo, mut stages, mut reserved) = (Counts::new(), Vec::new(), Vec::new());
    camp.restock_medicine(0, m, &job, &mut cargo, &mut stages, &mut reserved, &[]);
    let taken = stages.iter().map(|s| match &s.action { Action::Take { count, .. } => *count, _ => 0 }).sum();
    (cargo, taken)
}

#[test]
fn one_tend_uses_one_item_from_the_pack() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    add(m.cargo.entry(doctor).or_default(), HERBAL_MEDICINE, 2);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(total(&m, HERBAL_MEDICINE), 1);
}

#[test]
fn a_better_tier_tends_better() {
    let q = |grade: Medicine| tend_quality(&mut Rng::new(1), 6, grade, 1.0, 0.0);
    assert!(q(Medicine::None) < q(Medicine::Herbal));
    assert!(q(Medicine::Herbal) < q(Medicine::Medicine));
    assert!(q(Medicine::Medicine) < q(Medicine::Advanced));
}

#[test]
fn a_doctor_without_medicine_tends_with_bare_hands_at_low_quality() {
    let mut m = Mock::default();
    let (mut camp, _) = wounded(&mut m);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{}", camp.colonists[0].status);
    let torso = camp.colonists[1].body.find(Kind::Torso, Side::Center).unwrap();
    let wounds = &camp.colonists[1].body.parts[torso].injuries;
    assert!(!wounds.is_empty() && wounds.iter().all(|w| w.tended.is_some_and(|q| q <= Medicine::None.max_q())));
    assert_eq!(total(&m, HERBAL_MEDICINE) + total(&m, INDUSTRIAL_MEDICINE) + total(&m, ADVANCED_MEDICINE), 0);
}

#[test]
fn the_pack_goes_before_better_medicine_in_stock() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 1);
    add(m.cargo.entry(doctor).or_default(), HERBAL_MEDICINE, 1);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{}", camp.colonists[0].status);
    assert_eq!((total(&m, HERBAL_MEDICINE), in_stock(&m, INDUSTRIAL_MEDICINE)), (0, 1));
}

#[test]
fn each_medicine_tier_is_used_up_and_tends_better_than_the_one_below() {
    let tend = |item: &str| {
        let mut m = Mock::default();
        let (mut camp, doctor) = wounded(&mut m);
        camp.set_default_medicine_policy("colonist", crate::core::medical_policy::MedicinePolicy::Advanced);
        add(m.cargo.entry(doctor).or_default(), item, 1);
        assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{item}: {}", camp.colonists[0].status);
        assert_eq!(total(&m, item), 0, "{item}");
        let torso = camp.colonists[1].body.find(Kind::Torso, Side::Center).unwrap();
        camp.colonists[1].body.parts[torso].injuries[0].tended.unwrap()
    };
    let [herbal, medicine, advanced] = [HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, ADVANCED_MEDICINE].map(tend);
    assert!(herbal < medicine && medicine < advanced, "{herbal} {medicine} {advanced}");
}

#[test]
fn the_best_medicine_of_a_pack_is_a_foundry_one() {
    let mut pack = Counts::from([("minecraft:golden_apple".to_owned(), 1), (ADVANCED_MEDICINE.to_owned(), 0)]);
    assert_eq!(super::super::medicine_pack::best_pack_medicine(&pack), None);
    pack.insert(HERBAL_MEDICINE.to_owned(), 1);
    pack.insert(INDUSTRIAL_MEDICINE.to_owned(), 1);
    assert_eq!(super::super::medicine_pack::best_pack_medicine(&pack), Some(INDUSTRIAL_MEDICINE));
}

#[test]
fn doctors_and_travellers_restock_from_stock() {
    let mut m = Mock::default();
    let (mut camp, _) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 5);
    stock(&mut m, HERBAL_MEDICINE, 5);
    let (cargo, taken) = restock(&camp, &m, CENTER);
    assert_eq!((taken, cargo[INDUSTRIAL_MEDICINE], cargo[HERBAL_MEDICINE]), (3, 2, 1));
    camp.colonists[0].priorities.set(Work::Doctor, 3);
    assert_eq!(restock(&camp, &m, CENTER).1, 0);
    assert_eq!(restock(&camp, &m, AWAY).1, 1);
}

#[test]
fn the_pack_share_is_not_put_away() {
    let mut m = Mock::default();
    let (mut camp, _) = wounded(&mut m);
    let mut cargo = Counts::from([(HERBAL_MEDICINE.to_owned(), 5)]);
    camp.keep_pack_medicine(0, &mut cargo);
    assert_eq!(cargo[HERBAL_MEDICINE], 2);
    camp.colonists[0].priorities.set(Work::Doctor, 3);
    let mut cargo = Counts::from([(HERBAL_MEDICINE.to_owned(), 5)]);
    camp.keep_pack_medicine(0, &mut cargo);
    assert_eq!(cargo[HERBAL_MEDICINE], 4);
}

#[test]
fn a_doctor_away_from_home_uses_only_the_pack() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 1);
    let patient = camp.colonists[1].id.0;
    assert_eq!(camp.tending_medicine(0, patient, &m, &Counts::new()), Some(INDUSTRIAL_MEDICINE));
    m.pos.insert(doctor, [AWAY[0] as f64, 64.0, 0.0]);
    assert_eq!(camp.tending_medicine(0, patient, &m, &Counts::new()), None);
    let pack = Counts::from([(HERBAL_MEDICINE.to_owned(), 1)]);
    assert_eq!(camp.tending_medicine(0, patient, &m, &pack), Some(HERBAL_MEDICINE));
}

#[test]
fn a_full_pack_does_not_starve_jobs() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    stock(&mut m, INDUSTRIAL_MEDICINE, 5);
    m.free_slots.insert(doctor, 0);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(in_stock(&m, INDUSTRIAL_MEDICINE), 5);
}

#[test]
fn a_restock_that_cannot_be_taken_is_skipped() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 5);
    let job = Job { key: JobKey::Patrol { post: 0 }, at: CENTER, urgent: false, detail: Detail::Patrol };
    let task = camp.stage_job(0, &job, &m, 0).unwrap();
    assert!(task.stages.len() == 2 && task.stages[0].optional);
    camp.colonists[0].task = Some(task);
    m.free_slots.insert(doctor, 0);
    let skipped = run(&mut camp, &mut m, 500, |c, _| c.colonists[0].task.as_ref().is_some_and(|t| t.stages.front().is_some_and(|s| s.action == Action::Watch)));
    assert!(skipped, "{}", camp.colonists[0].status);
}

#[test]
fn a_drafted_doctor_picks_up_medicine_before_leaving() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 5);
    camp.draft(0, doctor, true, true).unwrap();
    camp.colonists[0].draft_order = Some(crate::core::draft::DraftOrder::Hold(AWAY));
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.cargo.get(&doctor).is_some_and(|c| c.get(INDUSTRIAL_MEDICINE) == Some(&3))), "{}", camp.colonists[0].status);
    assert_eq!(in_stock(&m, INDUSTRIAL_MEDICINE), 2);
    assert!(camp.colonists[0].task.as_ref().is_some_and(|t| t.stages.back().is_some_and(|s| s.at == AWAY && s.action == Action::Hold)));
}

/// A doctor and a hand, both unhurt.
fn healthy_pair(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    camp.colonists[1].priorities.set(Work::Doctor, 0);
    camp.rt.stockpiles = vec![STOCK];
    camp
}

fn packing_party(camp: &mut Camp) -> crate::core::caravan::CaravanId {
    let draft = crate::core::caravan::CaravanDraft {
        destination: [2000, 64, 0],
        members: camp.colonists.iter().map(|c| c.id).collect(),
        ..Default::default()
    };
    camp.form_caravan(None, draft, 0).unwrap()
}

#[test]
fn a_caravan_packs_its_members_medicine() {
    let mut m = Mock::default();
    let mut camp = healthy_pair(&mut m);
    // Exactly what the party needs: a packer's reservation must not count as stock that ran out.
    stock(&mut m, INDUSTRIAL_MEDICINE, 4);
    let id = packing_party(&mut camp);
    assert!(run(&mut camp, &mut m, 4000, |c, _| c.caravan(id).is_some_and(|c| c.state.is_away())), "{}", camp.colonists[0].status);
    assert_eq!(camp.caravan(id).unwrap().cargo.get(INDUSTRIAL_MEDICINE), Some(&4));
}

#[test]
fn a_caravan_does_not_wait_for_medicine_that_ran_out() {
    let mut m = Mock::default();
    let mut camp = healthy_pair(&mut m);
    stock(&mut m, HERBAL_MEDICINE, 2);
    let id = packing_party(&mut camp);
    camp.pack_caravan_medicine(0, &m);
    assert_eq!(camp.caravan(id).unwrap().manifest.get(HERBAL_MEDICINE), Some(&2));
    m.containers.get_mut(&STOCK).unwrap().clear();
    camp.pack_caravan_medicine(0, &m);
    assert!(camp.caravan(id).unwrap().is_packed());
}

#[test]
fn a_caravan_saved_before_medicine_packing_loads() {
    let mut old = serde_json::to_value(crate::core::caravan::Caravan::default()).unwrap();
    let fields = old.as_object_mut().unwrap();
    fields.remove("auto_medicine");
    fields.remove("medicine_planned");
    let loaded: crate::core::caravan::Caravan = serde_json::from_value(old).unwrap();
    assert!(loaded.auto_medicine.is_empty() && !loaded.medicine_planned);
}

#[test]
fn a_drafted_doctor_keeps_its_order_when_the_medicine_is_out_of_reach() {
    let mut m = Mock::default();
    let (mut camp, doctor) = wounded(&mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, INDUSTRIAL_MEDICINE, 5);
    camp.draft(0, doctor, true, true).unwrap();
    let order = Some(crate::core::draft::DraftOrder::Hold(AWAY));
    camp.colonists[0].draft_order = order.clone();
    assert!(run(&mut camp, &mut m, 200, |c, _| c.colonists[0].task.as_ref().is_some_and(|t| t.stages.front().is_some_and(|s| s.optional))));
    assert!(camp.skip_draft_medicine(0, 200));
    assert_eq!(camp.colonists[0].draft_order, order);
    assert!(camp.rt.reserved.values().all(|&n| n == 0));
    let task = camp.colonists[0].task.as_ref().unwrap();
    assert!(task.stages.len() == 1 && task.stages[0].action == Action::Hold);
    assert!(!camp.skip_draft_medicine(0, 200), "a post out of reach still drops the order");
}
