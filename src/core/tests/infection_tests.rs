//! BP1-infection: chances, timer, course, tending, amputation.

use super::*;
use crate::core::body::{Body, HurtCtx, Kind, Rest, Side};

fn cut() -> Injury {
    let mut i = Injury::new(Damage::Cut, 5.0, 0.0);
    i.infection = Some(Infection { severity: 0.0, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    i
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn chance_table() {
    assert_eq!(roll_chance(Damage::Cut, false, false, 1.0), 0.15);
    assert_eq!(roll_chance(Damage::Stab, false, false, 1.0), 0.15);
    assert_eq!(roll_chance(Damage::Bullet, false, false, 1.0), 0.15);
    assert_eq!(roll_chance(Damage::Burn, false, false, 1.0), 0.30);
    assert_eq!(roll_chance(Damage::Bite, false, false, 1.0), 0.30);
    assert_eq!(roll_chance(Damage::Blunt, false, false, 1.0), 0.0);
    assert_eq!(roll_chance(Damage::Cut, false, true, 1.0), 0.0);
    assert_eq!(roll_chance(Damage::Cut, true, false, 1.0), 0.0);
    assert!(near(roll_chance(Damage::Cut, false, false, cleanliness_factor(Place::Indoors)), 0.075, 1e-6));
    assert!(near(roll_chance(Damage::Cut, false, false, cleanliness_factor(Place::Sterile)), 0.048, 1e-6));
    assert_eq!(cleanliness_factor(Place::Unknown), 1.0);
}

#[test]
fn tended_factor() {
    assert!(near(tended_p(1.0, Some(0.0)), 0.85, 1e-6));
    assert!(near(tended_p(1.0, Some(1.0)), 0.05, 1e-6));
    assert!(near(tended_p(1.0, Some(0.5)), 0.45, 1e-6));
    assert!(near(tended_p(1.0, Some(2.0)), 0.05, 1e-6));
    assert_eq!(tended_p(0.3, None), 0.3);
}

#[test]
fn timer_6_to_18h() {
    for seed in 0..500 {
        let t = timer(&mut Rng::new(seed));
        assert!((6.0..18.0).contains(&t), "{t}");
    }
}

#[test]
fn untreated_course() {
    let mut rng = Rng::new(1);
    let mut i = cut();
    for _ in 0..480 {
        step(&mut i, 0.05, &mut rng);
    }
    // 24 h: 0.84 (immunity 0.6441 stays behind, so no recede).
    assert!(near(i.infection.unwrap().severity, 0.84, 0.005));
    let mut i = cut();
    let mut h = 0.0;
    loop {
        let e = step(&mut i, 0.01, &mut rng);
        h += 0.01;
        if e == InfectionEvent::Lethal {
            break;
        }
        assert!(h < 40.0);
    }
    assert!(near(h, 28.57, 0.1), "{h}");
}

#[test]
fn treated_q1_net_0_31() {
    // Immunity pinned at zero so the net climb shows: 0.84 - 0.53 = 0.31 a day while tended.
    let mut rng = Rng::new(1);
    let mut i = cut();
    let mut f = i.infection.unwrap();
    f.tended_q = Some(1.0);
    f.tended_left = 12.0;
    i.infection = Some(f);
    for n in 0..240 {
        step(&mut i, 0.05, &mut rng);
        let mut f = i.infection.unwrap();
        f.immunity = 0.0;
        if n == 119 {
            f.tended_left = 12.0; // renewed
        }
        i.infection = Some(f);
    }
    assert!(near(i.infection.unwrap().severity, 0.155, 0.01), "{:?}", i.infection);
    // The immunity then wins, so a tended infection is cured.
    let mut i = cut();
    let mut f = i.infection.unwrap();
    f.tended_q = Some(1.0);
    i.infection = Some(f);
    let mut cured = false;
    for _ in 0..2000 {
        if let Some(f) = i.infection.as_mut() {
            f.tended_left = 12.0;
        }
        if step(&mut i, 0.1, &mut rng) == InfectionEvent::Cured {
            cured = true;
            break;
        }
    }
    assert!(cured && i.infection.is_none());
}

#[test]
fn immune_recedes() {
    let mut rng = Rng::new(1);
    let mut i = cut();
    i.infection = Some(Infection { severity: 0.5, immunity: 0.6, tended_q: None, tended_left: 0.0 });
    for _ in 0..240 {
        step(&mut i, 0.1, &mut rng);
        if i.infection.is_none() {
            break;
        }
    }
    // First 24 h would read 0.5 - 0.7 = cured; check the rate on a short slice instead.
    let mut j = cut();
    j.infection = Some(Infection { severity: 0.5, immunity: 0.6, tended_q: None, tended_left: 0.0 });
    step(&mut j, 2.4, &mut rng);
    assert!(near(j.infection.unwrap().severity, 0.5 - 0.07, 1e-4));
}

#[test]
fn tend_expires_after_12h_and_is_listed_again() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.hurt(torso, 10.0, Damage::Cut);
    let mut rng = Rng::new(5);
    b.parts[torso].injuries[0].infection = Some(Infection { severity: 0.1, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    let q = b.tend(&mut rng, torso, 0, 5, crate::core::body::Medicine::Medicine, Default::default()).unwrap();
    let f = b.parts[torso].injuries[0].infection.unwrap();
    assert_eq!((f.tended_q, f.tended_left), (Some(q), 12.0));
    assert!(b.needing_tend().is_empty());
    for _ in 0..11 {
        b.tick(&mut rng, 1.0, Rest::Active);
    }
    assert!(b.needing_tend().is_empty());
    b.tick(&mut rng, 1.5, Rest::Active);
    assert_eq!(b.needing_tend().len(), 1);
    // The wound's own tending is permanent; only the infection is tended again.
    assert!(b.tend(&mut rng, torso, 0, 5, crate::core::body::Medicine::Medicine, Default::default()).is_some());
    assert!(b.needing_tend().is_empty());
}

#[test]
fn amputation_removes_infection() {
    let mut b = Body::new();
    let arm = b.find(Kind::Arm, Side::Left).unwrap();
    b.hurt(arm, 1.0, Damage::Cut);
    b.parts[arm].injuries[0].infection = Some(Infection { severity: 0.3, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    assert!(b.needs_bed());
    b.hurt(arm, 1000.0, Damage::Cut);
    assert!(!b.needs_bed(), "{:?}", b.parts[arm].injuries);
    assert_eq!(b.infection_load(), 0.0);
}

#[test]
fn old_save_without_infection_fields_loads() {
    let b = Body::new();
    let mut v: serde_json::Value = serde_json::to_value(&b).unwrap();
    let mut b2 = b.clone();
    let torso = b2.find(Kind::Torso, Side::Center).unwrap();
    b2.hurt(torso, 3.0, Damage::Cut);
    v = serde_json::to_value(&b2).unwrap();
    for p in v["parts"].as_array_mut().unwrap() {
        for i in p["injuries"].as_array_mut().unwrap() {
            let o = i.as_object_mut().unwrap();
            o.remove("infect_p");
            o.remove("infect_in");
            o.remove("infection");
        }
    }
    let back: Body = serde_json::from_value(v).unwrap();
    let i = &back.parts[torso].injuries[0];
    assert_eq!((i.infect_p, i.infect_in, i.infection), (0.0, None, None));
}

#[test]
fn infection_kills_and_adds_pain() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.hurt(torso, 2.0, Damage::Blunt);
    let before = b.pain();
    b.parts[torso].injuries[0].infection = Some(Infection { severity: 0.5, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    assert!(near(b.pain() - before, 0.15, 1e-4));
    assert!(near(b.infection_load(), 0.5, 1e-6));
    b.parts[torso].injuries[0].infection.as_mut().unwrap().severity = 1.0;
    assert_eq!(b.death(), Some(crate::core::body::Death::Infection));
    assert_eq!(crate::core::body::Death::Infection.line().to_english(), "infection");
}

#[test]
fn add_infection_check_for_surgery() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.hurt(torso, 2.0, Damage::Blunt);
    let mut rng = Rng::new(9);
    assert!(b.add_infection_check(&mut rng, torso, 0, 0.15, 0.5));
    let i = &b.parts[torso].injuries[0];
    assert!(near(i.infect_p, 0.075, 1e-6));
    assert!(i.infect_in.is_some_and(|t| (6.0..18.0).contains(&t)));
    assert!(!b.add_infection_check(&mut rng, torso, 7, 0.15, 1.0));
}

#[test]
fn seeded_cut_wounds_infect_at_the_base_rate() {
    let mut rng = Rng::new(0xC0FFEE);
    let mut infected = 0;
    for _ in 0..2000 {
        let mut b = Body::new();
        let torso = b.find(Kind::Torso, Side::Center).unwrap();
        let ctx = HurtCtx::roll(&mut rng, 1.0);
        b.hurt_ctx(torso, 12.0, Damage::Cut, ctx);
        b.tick(&mut rng, 19.0, Rest::Active);
        if b.needs_bed() {
            infected += 1;
        }
    }
    let rate = infected as f32 / 2000.0;
    assert!((0.05..=0.25).contains(&rate), "{rate}");
}
