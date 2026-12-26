use super::{Ailment, Climate, DOSE_HOURS, Disease, DiseaseKind, SICKNESS, TEND_HOURS};
use crate::core::body::{Body, Death, Medicine, Rest, Rng, TendCtx};
use crate::core::chronic::ConditionKind;

fn sick(kind: DiseaseKind) -> Body {
    let mut body = Body::new();
    body.disease = Some(Disease::new(kind));
    body
}

/// Hourly ticks until cured or dead, and the Minecraft days it took; `quality` is what every due tending leaves.
fn course(kind: DiseaseKind, quality: Option<f32>, rest: Rest) -> (Body, f32) {
    let mut body = sick(kind);
    let mut rng = Rng::new(1);
    for hour in 1..=24 * 30 {
        if let (Some(q), Some(d)) = (quality, body.disease.as_mut().filter(|d| d.needs_tend())) {
            d.tended_q = Some(q);
            d.tended_left = TEND_HOURS;
        }
        body.tick(&mut rng, 1.0, rest);
        if body.disease.is_none() || body.is_dead() {
            return (body, hour as f32 / 24.0);
        }
    }
    panic!("{kind:?} never ends");
}

#[test]
fn a_race_takes_two_to_five_days_whoever_wins() {
    for kind in DiseaseKind::ALL {
        for quality in [None, Some(0.6), Some(1.0)] {
            for rest in [Rest::Active, Rest::Hospital] {
                let (body, days) = course(kind, quality, rest);
                assert!((2.0..=5.0).contains(&days), "{kind:?} {quality:?} {rest:?}: {days} days");
                let dies = quality.is_none() && kind != DiseaseKind::Flu;
                assert_eq!(body.death(), dies.then_some(Death::Disease), "{kind:?} {quality:?} {rest:?}");
            }
        }
    }
}

#[test]
fn better_tending_and_a_hospital_bed_keep_the_severity_lower() {
    let peak = |quality: f32, rest: Rest| {
        let mut d = Disease::new(DiseaseKind::Malaria);
        let mut peak: f32 = 0.0;
        while d.step(1.0, 1.0 + rest.bonus() / 100.0) {
            peak = peak.max(d.severity);
            if d.needs_tend() {
                d.tended_q = Some(quality);
                d.tended_left = TEND_HOURS;
            }
        }
        peak
    };
    assert!(peak(1.0, Rest::Active) < peak(0.4, Rest::Active) - 0.1);
    assert!(peak(0.6, Rest::Hospital) < peak(0.6, Rest::Active));
    let mut plain = Disease::new(DiseaseKind::Plague);
    let mut tended = Disease { tended_q: Some(1.0), tended_left: TEND_HOURS, ..plain };
    plain.step(12.0, 1.0);
    tended.step(12.0, 1.0);
    assert!(tended.immunity > plain.immunity && tended.severity < plain.severity);
}

#[test]
fn faster_healing_does_not_speed_an_illness_up() {
    let mut body = sick(DiseaseKind::Plague);
    let before = body.disease;
    body.heal(&mut Rng::new(1), 100.0, Rest::Bed);
    assert_eq!(body.disease, before);
}

#[test]
fn an_ill_body_asks_for_a_doctor_and_a_bed_until_tended() {
    let mut body = sick(DiseaseKind::Flu);
    assert!(body.needs_bed() && !body.is_unhurt());
    let wound = body.needing_tend()[0];
    assert_eq!(wound.injury, SICKNESS);
    let mut rng = Rng::new(1);
    let ctx = TendCtx {
        self_tend: false,
        bed_bonus: 0.0,
        room_factor: None,
    };
    assert!(
        body.tend(&mut rng, wound.part, wound.injury, 5, Medicine::Herbal, ctx)
            .is_some()
    );
    assert!(body.needing_tend().is_empty());
    assert_eq!(body.disease.unwrap().tended_left, TEND_HOURS);
}

#[test]
fn the_land_decides_what_breaks_out() {
    let share = |climate: Climate, a: Ailment| {
        let all = climate.ailments(false);
        let total: u64 = all.iter().map(|(_, n)| n).sum();
        all.iter().find(|(x, _)| *x == a).map_or(0.0, |(_, n)| *n as f32 / total as f32)
    };
    let flu = Ailment::Disease(DiseaseKind::Flu);
    for tropical in [DiseaseKind::Malaria, DiseaseKind::SleepingSickness].map(Ailment::Disease) {
        assert_eq!(share(Climate::Temperate, tropical), 0.0);
        assert_eq!(share(Climate::Cold, tropical), 0.0);
        assert!(share(Climate::HotWet, tropical) > 0.0 && share(Climate::Savanna, tropical) > 0.0);
    }
    assert!(share(Climate::Cold, flu) > share(Climate::Temperate, flu));
    assert!(share(Climate::Temperate, flu) > share(Climate::HotWet, flu));
    let stray = Ailment::Condition(ConditionKind::NerveNanites);
    let has = |bionics| Climate::Temperate.ailments(bionics).iter().any(|(a, _)| *a == stray);
    assert!(has(true) && !has(false), "nanites need bionics research");
}

#[test]
fn old_bodies_load_healthy_and_illness_round_trips() {
    let old = serde_json::to_value(Body::new()).unwrap();
    for field in ["disease", "dosed_left", "conditions"] {
        assert!(old.get(field).is_none(), "{field}");
    }
    assert_eq!(serde_json::from_value::<Body>(old).unwrap(), Body::new());
    for kind in DiseaseKind::ALL {
        let mut body = sick(kind);
        body.dosed_left = DOSE_HOURS;
        assert!(body.catch(ConditionKind::Cataracts, 0.4, 3));
        let back: Body = serde_json::from_value(serde_json::to_value(&body).unwrap()).unwrap();
        assert_eq!(back, body);
    }
}

#[test]
fn texts_are_translated() {
    for lang in [
        include_str!("../../../assets/foundry_settlements/lang/en_us.json"),
        include_str!("../../../assets/foundry_settlements/lang/de_de.json"),
        include_str!("../../../assets/foundry_settlements/lang/ar_sa.json"),
        include_str!("../../../assets/foundry_settlements/lang/tr_tr.json"),
    ] {
        let lang: serde_json::Value = serde_json::from_str(lang).unwrap();
        let named = DiseaseKind::ALL.map(|k| k.line().key).into_iter().chain(ConditionKind::ALL.map(|k| k.line().key));
        for key in named.chain([
            "ui.foundry_settlements.event_name_disease_outbreak",
            "screen.foundry_settlements.disease_line",
            "screen.foundry_settlements.disease_line_tended",
            "message.foundry_settlements.disease_outbreak",
            "message.foundry_settlements.disease_grave",
            "message.foundry_settlements.disease_recovered",
            "message.foundry_settlements.condition_onset",
        ]) {
            assert!(lang.get(key).is_some(), "missing {key}");
        }
    }
}
