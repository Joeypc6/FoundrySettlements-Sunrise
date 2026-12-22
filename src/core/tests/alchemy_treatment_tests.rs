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
