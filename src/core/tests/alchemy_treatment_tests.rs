//! #756: doctors treat an infection with the alchemical (industrial) medicine.

use super::*;
use crate::core::body::{Damage, INDUSTRIAL_MEDICINE, Infection, Kind, Rng, Side, TendCtx};
use crate::core::jobs::JobKey;
use crate::core::medical_policy::MedicinePolicy;

/// A doctor and a patient whose only complaint is a healed-over, infected cut.
fn ward(m: &mut Mock) -> (Camp, ColonistId) {
    let mut camp = camp_with(2, m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    m.health.insert(camp.colonists[0].id, (20.0, 20.0));
    m.health.insert(patient, (19.0, 20.0));
    let body = &mut camp.colonists[1].body;
    let arm = body.find(Kind::Arm, Side::Left).unwrap();
    body.hurt(arm, 1.0, Damage::Cut);
    body.tend_all(
        &mut Rng::new(1),
        5,
        crate::core::body::Medicine::None,
        TendCtx::default(),
    );
    body.parts[arm].injuries[0].infection = Some(Infection {
        severity: 0.2,
        immunity: 0.0,
        tended_q: None,
        tended_left: 0.0,
    });
    stock(m, INDUSTRIAL_MEDICINE, 2);
    (camp, patient)
}

fn tended_quality(camp: &Camp) -> Option<f32> {
    camp.colonists[1]
        .body
        .parts
        .iter()
        .flat_map(|p| p.injuries.iter())
        .find_map(|i| i.infection.and_then(|f| f.tended_q))
}

#[test]
fn an_infected_patient_gets_one_dose_and_recovers_faster() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    assert!(
        run(&mut camp, &mut m, 3000, |c, _| tended_quality(c).is_some()),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(total(&m, INDUSTRIAL_MEDICINE), 1);
    let severity_after_a_day = |body: &crate::core::body::Body| {
        let mut body = body.clone();
        body.tick(&mut Rng::new(2), 6.0, crate::core::body::Rest::Bed);
        body.infection_load()
    };
    let treated = camp.colonists[1].body.clone();
    let mut untreated = treated.clone();
    for i in untreated
        .parts
        .iter_mut()
        .flat_map(|p| p.injuries.iter_mut())
    {
        if let Some(f) = i.infection.as_mut() {
            f.tended_q = None;
            f.tended_left = 0.0;
        }
    }
    assert!(severity_after_a_day(&treated) < severity_after_a_day(&untreated));
}

#[test]
fn healthy_patients_and_no_care_consume_nothing() {
    let mut m = Mock::default();
    let (mut camp, patient) = ward(&mut m);
    assert!(camp.set_medicine_policy(patient, MedicinePolicy::NoCare));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(
        (total(&m, INDUSTRIAL_MEDICINE), tended_quality(&camp)),
        (2, None)
    );

    camp.colonists[1].body = crate::core::body::Body::new();
    assert!(camp.follow_medicine_default(patient));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(total(&m, INDUSTRIAL_MEDICINE), 2);
}

/// Runs until the doctor has a treatment staged, then lets `interrupt` change the case.
fn interrupted(interrupt: impl Fn(&mut Camp, ColonistId)) -> u32 {
    let mut m = Mock::default();
    let (mut camp, patient) = ward(&mut m);
    let staged = |c: &Camp| {
        c.colonists[0]
            .task
            .as_ref()
            .is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Treat { .. })))
    };
    assert!(run(&mut camp, &mut m, 600, |c, _| staged(c)));
    interrupt(&mut camp, patient);
    run(&mut camp, &mut m, 600, |_, _| false);
    total(&m, INDUSTRIAL_MEDICINE)
}

#[test]
fn a_refusal_or_recovery_before_the_dose_keeps_it_in_stock() {
    let refused = interrupted(|camp, patient| {
        assert!(camp.set_medicine_policy(patient, MedicinePolicy::Herbal))
    });
    assert_eq!(refused, 2);
    let recovered = interrupted(|camp, _| camp.colonists[1].body = crate::core::body::Body::new());
    assert_eq!(recovered, 2);
}

#[test]
fn missing_medicine_is_bare_handed_care() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    m.containers.values_mut().for_each(|c| c.clear());
    assert!(
        run(&mut camp, &mut m, 3000, |c, _| tended_quality(c).is_some()),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(total(&m, INDUSTRIAL_MEDICINE), 0);
}

/// The stock of medicine the camp's tasks hold reserved.
fn reserved_doses(camp: &Camp) -> u32 {
    camp.rt.reserved.iter().filter(|((_, item), _)| item == INDUSTRIAL_MEDICINE).map(|(_, n)| n).sum()
}

#[test]
fn a_doctor_stopped_before_the_dose_uses_that_same_dose_later() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    let doctor = camp.colonists[0].id;
    let carries = |m: &Mock| m.cargo.get(&doctor).is_some_and(|c| c.contains_key(INDUSTRIAL_MEDICINE));
    assert!(run(&mut camp, &mut m, 600, |_, m| carries(m)));
    camp.abort(0);
    assert_eq!((total(&m, INDUSTRIAL_MEDICINE), reserved_doses(&camp), tended_quality(&camp)), (2, 0, None));
    assert!(run(&mut camp, &mut m, 3000, |c, _| tended_quality(c).is_some()), "{}", camp.colonists[0].status);
    assert_eq!((total(&m, INDUSTRIAL_MEDICINE), reserved_doses(&camp)), (1, 0));
}

#[test]
fn a_visit_stopped_after_the_dose_keeps_the_treated_wound_and_spends_no_more() {
    let mut m = Mock::default();
    let (mut camp, patient) = ward(&mut m);
    let body = &mut camp.colonists[1].body;
    let leg = body.find(Kind::Leg, Side::Left).unwrap();
    body.hurt(leg, 1.0, Damage::Cut);
    assert_eq!(camp.colonists[1].body.needing_tend().len(), 2);
    assert!(run(&mut camp, &mut m, 3000, |_, m| total(m, INDUSTRIAL_MEDICINE) == 1), "{}", camp.colonists[0].status);
    camp.abort(0);
    assert!(camp.set_medicine_policy(patient, MedicinePolicy::NoCare));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(camp.colonists[1].body.needing_tend().len(), 1);
    assert_eq!((total(&m, INDUSTRIAL_MEDICINE), reserved_doses(&camp)), (1, 0));
}

#[test]
fn two_doctors_and_one_dose_treat_two_patients_with_one_dose_between_them() {
    // Priority 1 doctors pack medicine ahead of the visit; priority 3 ones fetch it for the visit.
    for priority in [1, 3] {
        let mut m = Mock::default();
        let mut camp = camp_with(4, &mut m);
        for i in 0..2 {
            camp.colonists[i].priorities = Priorities([0; WORKS]);
            camp.colonists[i].priorities.set(Work::Doctor, priority);
        }
        for i in 2..4 {
            camp.colonists[i].priorities = Priorities([0; WORKS]);
            m.health.insert(camp.colonists[i].id, (19.0, 20.0));
            let body = &mut camp.colonists[i].body;
            let arm = body.find(Kind::Arm, Side::Left).unwrap();
            body.hurt(arm, 1.0, Damage::Cut);
        }
        stock(&mut m, INDUSTRIAL_MEDICINE, 1);
        let treated = |c: &Camp| (2..4).all(|i| c.colonists[i].body.needing_tend().is_empty());
        let most_reserved = std::cell::Cell::new(0);
        assert!(
            run(&mut camp, &mut m, 4000, |c, _| {
                most_reserved.set(most_reserved.get().max(reserved_doses(c)));
                treated(c)
            }),
            "priority {priority}: {} / {}",
            camp.colonists[0].status,
            camp.colonists[1].status
        );
        assert_eq!(most_reserved.get(), 1, "priority {priority}");
        assert_eq!((total(&m, INDUSTRIAL_MEDICINE), reserved_doses(&camp)), (0, 0), "priority {priority}");
    }
}

#[test]
fn two_doctors_do_not_both_dose_one_patient() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    let second = camp.recruit(200, "Second", 0).unwrap();
    m.pos.insert(second, [3.0, 64.0, 0.0]);
    m.health.insert(second, (20.0, 20.0));
    camp.colonists[2].traits.clear();
    camp.colonists[2].passions = crate::core::passions::Passions::interested_all();
    let visits = |c: &Camp| c.colonists.iter().filter(|x| x.task.as_ref().is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Treat { .. })))).count();
    let most = std::cell::Cell::new(0);
    run(&mut camp, &mut m, 1500, |c, _| {
        most.set(most.get().max(visits(c)));
        false
    });
    assert_eq!(most.get(), 1);
    assert_eq!((total(&m, INDUSTRIAL_MEDICINE), reserved_doses(&camp)), (1, 0));
}
