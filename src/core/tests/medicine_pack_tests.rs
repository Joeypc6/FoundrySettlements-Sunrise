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
fn without_medicine_the_wound_is_only_bandaged() {
    let mut m = Mock::default();
    let (mut camp, _) = wounded(&mut m);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(total(&m, HERBAL_MEDICINE) + total(&m, INDUSTRIAL_MEDICINE) + total(&m, ADVANCED_MEDICINE), 0);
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
