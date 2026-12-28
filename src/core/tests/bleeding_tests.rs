//! Bleeding and coagulation: the clot curve per wound, blood-loss stages, stumps, old saves, drips.

use super::*;
use crate::core::body::{Body, BloodLoss, Damage, Death, Flow, Injury, Kind, Medicine, Rest, Rng, Side, State, TendCtx};
use crate::core::{body_sheet, downed};


fn at(b: &Body, k: Kind, s: Side) -> usize {
    b.find(k, s).unwrap()
}

fn wounded(part: Kind, amount: f32, kind: Damage) -> Body {
    let mut b = Body::new();
    let side = if part == Kind::Torso { Side::Center } else { Side::Left };
    b.hurt(at(&b, part, side), amount, kind);
    b
}

/// Hours until the body stops bleeding on its own, ticking an hour at a time (`None`: not in `max`).
fn clots_within(mut b: Body, max: u32) -> Option<u32> {
    let mut rng = Rng::new(1);
    (1..=max).find(|_| {
        b.tick(&mut rng, 1.0, Rest::Active);
        b.bleed_rate() == 0.0
    })
}

#[test]
fn small_wounds_clot_by_themselves_within_hours() {
    assert_eq!(clots_within(wounded(Kind::Leg, 2.0, Damage::Cut), 48), Some(4));
    assert_eq!(clots_within(wounded(Kind::Leg, 2.0, Damage::Bite), 48), Some(5));
    assert_eq!(clots_within(wounded(Kind::Leg, 2.0, Damage::Stab), 48), Some(6), "healed shut before it clots at 7");
    // A gunshot takes longest; the wound has healed before then.
    let tau = |kind| Injury::new(kind, 2.0, 0.001).clot_tau().unwrap();
    assert_eq!([Damage::Cut, Damage::Bite, Damage::Stab, Damage::Bullet].map(tau), [1.5, 2.0, 3.0, 4.0]);
}

#[test]
fn the_rate_follows_the_exponential_curve() {
    let mut i = Injury::new(Damage::Cut, 3.0, 0.002);
    assert_eq!(i.flow(), Flow::Bleeding);
    assert!((i.bleeding() - 0.006).abs() < 1e-6);
    i.age = 1.5;
    assert!((i.bleeding() - 0.006 * (-1.0f32).exp()).abs() < 1e-6);
    assert_eq!(i.flow(), Flow::Clotting);
    i.age = 4.0;
    assert_eq!((i.bleeding(), i.flow()), (0.0, Flow::Clotted));
}

#[test]
fn a_wound_only_bandaged_reads_bandaged_until_a_doctor_tends_it() {
    let mut b = wounded(Kind::Arm, 2.0, Damage::Cut);
    let word = |b: &Body| body_sheet::wounds(b).into_iter().map(|w| (w.1, w.2.to_english())).collect::<Vec<_>>();
    b.bandage();
    assert_eq!(word(&b), [(Flow::Bandaged, "Bandaged".to_owned())]);
    let arm = at(&b, Kind::Arm, Side::Left);
    b.parts[arm].injuries[0].tended = Some(0.5);
    assert_eq!(word(&b), [(Flow::Tended, "Tended".to_owned())]);
}

#[test]
fn big_wounds_clot_slowly_or_barely() {
    let six = Injury::new(Damage::Cut, 6.0, 0.002).clot_tau().unwrap();
    assert!((six - 12.0).abs() < 1e-4, "{six}");
    assert!(Injury::new(Damage::Bullet, 12.0, 0.0012).clot_tau().unwrap() > 200.0);
    // A 15-point cut is still bleeding when the colonist dies of it.
    let mut b = wounded(Kind::Arm, 15.0, Damage::Cut);
    let first = b.bleed_rate();
    b.tick(&mut Rng::new(1), 24.0, Rest::Active);
    assert!(b.bleed_rate() > 0.3 * first, "{} of {first}", b.bleed_rate());
}

#[test]
fn a_stump_never_clots_and_does_not_close_until_tended() {
    let mut rng = Rng::new(3);
    for part in [Kind::Arm, Kind::Hand, Kind::Leg, Kind::Foot, Kind::Finger, Kind::Eye] {
        let mut b = wounded(part, 100.0, Damage::Cut);
        let rate = b.bleed_rate();
        assert!(rate > 0.0, "{part:?} torn off bleeds");
        b.tick(&mut rng, 24.0, Rest::Bed);
        assert_eq!(b.bleed_rate(), rate, "{part:?} after a day");
        assert!(body_sheet::wounds(&b).iter().any(|w| w.1 == Flow::Bleeding && w.0.to_english().ends_with(": stump")), "{part:?}");
    }
    // A whole arm: named for the arm, bleeds out untended, stops at once when tended.
    let mut b = wounded(Kind::Arm, 100.0, Damage::Cut);
    assert_eq!(body_sheet::wounds(&b)[0].0.to_english(), "Left arm: stump");
    assert_eq!(body_sheet::bleeding_line(&b).to_english(), "38%% a day");
    let mut dying = b.clone();
    dying.tick(&mut rng, 70.0, Rest::Active);
    assert_eq!(dying.death(), Some(Death::Blood));
    b.tend_all(&mut rng, 5, Medicine::Medicine, TendCtx::default()).unwrap();
    assert_eq!(b.bleed_rate(), 0.0);
    b.tick(&mut rng, 48.0, Rest::Bed);
    assert!(b.parts.iter().all(|p| p.injuries.is_empty()), "tended, it heals");
}

#[test]
fn a_surgeons_cut_clots_and_a_new_limb_closes_the_stump() {
    let mut b = Body::new();
    let hand = at(&b, Kind::Hand, Side::Left);
    b.destroy_for_surgery(hand);
    let arm = at(&b, Kind::Arm, Side::Left);
    assert!(b.parts[arm].injuries.iter().all(|i| i.stump_of.is_none()));
    assert!(clots_within(b, 24).is_some());

    let mut t = wounded(Kind::Leg, 100.0, Damage::Cut);
    let leg = at(&t, Kind::Leg, Side::Left);
    t.force_state(leg, State::Natural);
    assert!(t.bleed_rate() == 0.0 && t.is_unhurt(), "the stump goes with the leg's return");
}

#[test]
fn blood_loss_stages_and_their_effect_on_the_capacities() {
    let stages = [(0.86, None), (0.85, Some(BloodLoss::Minor)), (0.70, Some(BloodLoss::Moderate)), (0.55, Some(BloodLoss::Severe)), (0.41, Some(BloodLoss::Severe)), (0.40, Some(BloodLoss::Extreme))];
    for (blood, want) in stages {
        assert_eq!(BloodLoss::of(blood), want, "{blood}");
    }
    for (blood, consciousness, down) in [(1.0, 1.0, false), (0.8, 0.9, false), (0.65, 0.8, false), (0.5, 0.6, false), (0.35, 0.1, true)] {
        let mut b = Body::new();
        b.blood = blood;
        let c = b.capacities();
        assert!((c.consciousness - consciousness).abs() < 1e-5, "{blood}: {}", c.consciousness);
        assert!((c.moving - consciousness).abs() < 1e-5, "{blood}: moving {}", c.moving);
        let st = downed::status(&b);
        assert_eq!(st.is, down, "{blood}");
        assert!(!down || st.why == downed::Why::BloodLoss);
        assert_eq!(b.death(), None);
    }
}

#[test]
fn bleeding_to_zero_in_the_camp_downs_and_then_kills() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    let arm = at(&camp.colonists[0].body, Kind::Arm, Side::Left);
    camp.colonists[0].body.hurt(arm, 100.0, Damage::Cut);
    // Hurt elsewhere too, so the health share stays put while the last blood goes.
    let torso = at(&camp.colonists[0].body, Kind::Torso, Side::Center);
    camp.colonists[0].body.hurt(torso, 30.0, Damage::Blunt);
    camp.colonists[0].body.blood = 0.41;
    let hours = |camp: &mut Camp, m: &mut Mock, n: u32| {
        for _ in 0..n * 5 {
            m.time += 200;
            camp.tick(m);
        }
    };
    hours(&mut camp, &mut m, 2);
    assert!(camp.colonist_downed(id), "extreme blood loss");
    assert!(m.killed.is_empty());
    camp.colonists[0].body.blood = 0.01;
    hours(&mut camp, &mut m, 3);
    assert_eq!(m.killed.len(), 1, "blood at 0 is death");
}

#[test]
fn an_old_save_wound_loads_fresh() {
    let new = Injury::new(Damage::Cut, 4.0, 0.002);
    let mut v = serde_json::to_value(&new).unwrap();
    let o = v.as_object_mut().unwrap();
    assert!(o.remove("age").is_some() && o.remove("stump_of").is_some());
    let old: Injury = serde_json::from_value(v).unwrap();
    assert_eq!(old, new);
}

#[test]
fn drips_stop_once_the_wound_has_clotted() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [30.5, 64.0, 30.5]);
    m.health.insert(id, (20.0, 20.0));
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    let leg = at(&camp.colonists[0].body, Kind::Leg, Side::Left);
    camp.colonists[0].body.hurt(leg, 3.0, Damage::Cut);
    // #346: keep the wound untreated; no self-tend.
    assert!(camp.set_medicine_policy(id, crate::core::medical_policy::MedicinePolicy::NoCare));
    // FILTH-FL1: the drops pool underfoot, one level each.
    let drops = |m: &Mock| m.blocks.keys().filter_map(|p| m.filth_at(*p)).map(|(_, level)| u32::from(level)).sum::<u32>();
    for _ in 0..100 {
        camp.tick(&mut m);
        m.advance();
    }
    // FILTH-FL2: a small cut drips only now and then, so give it time to show.
    for _ in 0..400 {
        camp.tick(&mut m);
        m.advance();
    }
    assert!(drops(&m) > 0);
    // Five game hours: clotted, still untended.
    for _ in 0..25 {
        m.time += 200;
        camp.tick(&mut m);
    }
    assert_eq!(camp.colonists[0].body.bleed_rate(), 0.0);
    assert_eq!(camp.colonists[0].body.needing_tend().len(), 1);
    let after = drops(&m);
    for _ in 0..200 {
        camp.tick(&mut m);
        m.advance();
    }
    assert_eq!(drops(&m), after, "no more drips");
}

#[test]
fn the_body_tab_shows_bleeding_stage_and_each_wound() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let leg = at(&camp.colonists[0].body, Kind::Leg, Side::Left);
    camp.colonists[0].body.hurt(leg, 2.0, Damage::Cut);
    camp.colonists[0].body.blood = 0.65;
    let texts = |camp: &Camp| crate::core::ui::paper_tests::texts_of(&crate::core::ui::paper_tests::built(camp, screens::Screen::ColonistTab(id, 1), &screens::Live::default()).0);
    let t = texts(&camp);
    for want in ["Moderate", "10% a day", "Left leg: cut", "Bleeding"] {
        assert!(t.iter().any(|l| l == want), "{want}: {t:?}");
    }
    camp.colonists[0].body.tick(&mut Rng::new(1), 2.0, Rest::Active);
    assert!(texts(&camp).iter().any(|l| l == "Clotting"));
}
