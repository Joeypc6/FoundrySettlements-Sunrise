use super::{Disease, DiseaseKind, SICKNESS};
use crate::core::body::{Body, Death, Medicine, Rest, Rng, TendCtx};

fn sick(kind: DiseaseKind) -> Body {
    let mut body = Body::new();
    body.disease = Some(Disease::new(kind));
    body
}

/// Hourly ticks until cured or dead; `quality` is what every due tending leaves.
fn course(kind: DiseaseKind, quality: Option<f32>) -> Body {
    let mut body = sick(kind);
    let mut rng = Rng::new(1);
    for _ in 0..24 * 30 {
        if let (Some(q), Some(d)) = (quality, body.disease.as_mut().filter(|d| d.needs_tend())) {
            d.tended_q = Some(q);
            d.tended_left = crate::core::infection::TEND_HOURS;
        }
        body.tick(&mut rng, 1.0, Rest::Active);
        if body.disease.is_none() || body.is_dead() {
            break;
        }
    }
    body
}

#[test]
fn untended_illness_kills_and_tending_lets_immunity_win() {
    for kind in DiseaseKind::ALL {
        assert_eq!(course(kind, None).death(), Some(Death::Disease), "{kind:?}");
        let tended = course(kind, Some(0.6));
        assert_eq!((tended.death(), tended.disease), (None, None), "{kind:?}");
    }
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
}

#[test]
fn old_bodies_load_healthy_and_illness_round_trips() {
    let old = serde_json::to_value(Body::new()).unwrap();
    assert!(old.get("disease").is_none());
    assert_eq!(serde_json::from_value::<Body>(old).unwrap().disease, None);
    let body = sick(DiseaseKind::Malaria);
    let back: Body = serde_json::from_value(serde_json::to_value(&body).unwrap()).unwrap();
    assert_eq!(back.disease, body.disease);
}

#[test]
fn texts_are_translated() {
    for lang in [
        include_str!("../../../assets/foundry_settlements/lang/en_us.json"),
        include_str!("../../../assets/foundry_settlements/lang/de_de.json"),
    ] {
        let lang: serde_json::Value = serde_json::from_str(lang).unwrap();
        for key in [
            "ui.foundry_settlements.disease_flu",
            "ui.foundry_settlements.disease_plague",
            "ui.foundry_settlements.disease_malaria",
            "ui.foundry_settlements.event_name_disease_outbreak",
            "screen.foundry_settlements.disease_line",
            "screen.foundry_settlements.disease_line_tended",
            "message.foundry_settlements.disease_outbreak",
        ] {
            assert!(lang.get(key).is_some(), "missing {key}");
        }
    }
}
