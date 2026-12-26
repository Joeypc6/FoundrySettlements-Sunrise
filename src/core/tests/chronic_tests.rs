use super::{CHRONIC_TEND_HOURS, ConditionKind, condition_of};
use crate::core::body::{Body, Damage, Kind, Medicine, PartItem, Rest, Rng, Side, State, TendCtx};
use crate::core::surgery::{self, PartRef, Setting};

fn with(kind: ConditionKind) -> Body {
    let mut body = Body::new();
    assert!(body.catch(kind, 1.0, 0));
    body
}

#[test]
fn each_condition_lowers_its_own_capacities_and_never_consciousness_or_life() {
    let whole = Body::new().capacities();
    for kind in ConditionKind::ALL.into_iter().filter(|k| !k.passes()) {
        let body = with(kind);
        let caps = body.capacities();
        assert_eq!(caps.consciousness, whole.consciousness, "{kind:?}");
        let lost = [
            whole.moving - caps.moving,
            whole.manipulation - caps.manipulation,
            whole.sight - caps.sight,
            whole.hearing - caps.hearing,
            whole.breathing - caps.breathing,
            whole.blood_pumping - caps.blood_pumping,
            whole.consciousness - body.learning_mult(),
        ];
        assert!(lost.iter().all(|l| *l >= 0.0) && lost.iter().any(|l| *l > 0.1), "{kind:?}: {lost:?}");
        assert!(body.is_unhurt() && !body.needs_bed() && body.health_fraction() == 1.0, "{kind:?}");
    }
    let mut all = Body::new();
    for (n, kind) in ConditionKind::ALL.into_iter().filter(|k| !k.passes()).enumerate() {
        while all.catch(kind, 1.0, n as u64) {}
    }
    let caps = all.capacities();
    assert!(!all.is_dead() && !caps.is_downed());
    assert!(caps.moving >= 0.5 && caps.blood_pumping >= 0.5, "{caps:?}");
}

#[test]
fn a_part_has_a_condition_once_and_a_scarred_one_first() {
    let mut body = Body::new();
    let right = body.find(Kind::Eye, Side::Right).unwrap();
    body.parts[right].scar = 0.1;
    assert!(body.catch(ConditionKind::Cataracts, 0.2, 0));
    assert_eq!(body.conditions[0].part, PartRef::of(&body, right));
    body.parts[right].scar = 0.0;
    assert!(body.catch(ConditionKind::Cataracts, 0.2, 0));
    assert!(!body.catch(ConditionKind::Cataracts, 0.2, 0), "both eyes have it");
    assert!(body.catch(ConditionKind::Frail, 0.2, 0) && !body.catch(ConditionKind::Frail, 0.2, 0));
}

#[test]
fn passing_conditions_clear_in_two_to_four_days() {
    for kind in ConditionKind::ALL.into_iter().filter(|k| k.passes()) {
        for (quality, days) in [(None, 4.0), (Some(1.0), 2.0)] {
            let mut body = with(kind);
            let mut hours = 0;
            while !body.conditions.is_empty() {
                if let Some(q) = quality {
                    let c = &mut body.conditions[0];
                    if c.needs_tend() {
                        c.tended(q);
                    }
                }
                body.tick(&mut Rng::new(1), 1.0, Rest::Active);
                hours += 1;
            }
            assert!((hours as f32 / 24.0 - days).abs() < 0.1, "{kind:?} {quality:?}: {hours} h");
        }
    }
}

#[test]
fn stray_nanites_help_and_hurt() {
    let whole = Body::new().capacities();
    let nerve = with(ConditionKind::NerveNanites);
    assert!(nerve.capacities().sight > whole.sight && nerve.pain() > 0.0);
    let sinew = with(ConditionKind::SinewNanites);
    assert!(sinew.capacities().moving > whole.moving && sinew.pain() > 0.0);
    // Mild enough that nobody is kept in bed for them.
    assert!(sinew.health_fraction() >= crate::core::recreation::WELL);
}

#[test]
fn regular_care_eases_a_condition_for_three_days_and_stops_it_wearing_on() {
    let mut body = Body::new();
    assert!(body.catch(ConditionKind::BadBack, 0.5, 0));
    let untended = body.capacities().moving;
    let due = body.needing_tend();
    assert_eq!((due.len(), condition_of(&due[0])), (1, Some(0)));
    assert!(body.only_condition_care() && body.untended_wounds() == 0);
    let mut rng = Rng::new(1);
    let q = body.tend(&mut rng, due[0].part, due[0].injury, 10, Medicine::Herbal, TendCtx::default()).unwrap();
    assert!(q > 0.4 && body.needing_tend().is_empty());
    assert!(body.capacities().moving > untended + 0.03);
    body.tick(&mut rng, CHRONIC_TEND_HOURS - 1.0, Rest::Active);
    assert!(body.needing_tend().is_empty() && body.conditions[0].severity == 0.5);
    body.tick(&mut rng, 1.0, Rest::Active);
    assert_eq!(body.needing_tend().len(), 1);
    body.tick(&mut rng, 48.0, Rest::Active);
    assert!(body.conditions[0].severity > 0.5);
    let frail = with(ConditionKind::Frail);
    assert!(frail.needing_tend().is_empty(), "nothing a doctor could do");
}

#[test]
fn wounds_come_before_regular_care() {
    let mut body = with(ConditionKind::Asthma);
    let torso = body.find(Kind::Torso, Side::Center).unwrap();
    body.hurt(torso, 3.0, Damage::Cut);
    let due = body.needing_tend();
    assert!(condition_of(&due[0]).is_none() && condition_of(&due[1]).is_some());
    assert!(!body.only_condition_care());
}

#[test]
fn a_new_part_cures_what_sat_in_the_old_one() {
    for (kind, part, item) in [
        (ConditionKind::Cataracts, Kind::Eye, "foundry_settlements:bionic_eye"),
        (ConditionKind::BadBack, Kind::Spine, "foundry_settlements:bionic_spine"),
        (ConditionKind::ArteryBlockage, Kind::Heart, "foundry_settlements:bionic_heart"),
    ] {
        let mut body = with(kind);
        assert!(body.catch(ConditionKind::Frail, 0.3, 0));
        let at = body.conditions[0].part.unwrap().resolve(&body).unwrap();
        assert_eq!(body.parts[at].kind, part);
        let mut rng = Rng::new(3);
        let done = (0..20).any(|_| surgery::install(&mut body, &mut rng, at, &PartItem::artificial(item, 1.0), &Setting::good(10)).unwrap().success);
        assert!(done);
        assert_eq!(body.conditions.iter().map(|c| c.kind).collect::<Vec<_>>(), [ConditionKind::Frail], "{kind:?}");
    }
    let mut body = with(ConditionKind::Asthma);
    let lung = body.conditions[0].part.unwrap().resolve(&body).unwrap();
    body.force_state(lung, State::Missing);
    assert!(body.conditions.is_empty(), "a transplant starts with the old lung out");
}
