//! C-downed-colonists, pure part: when a body is down, the entity health band, the death causes.

use super::*;
use crate::core::body::{Body, Damage, Death, Kind, Rng, Side, DOWNED_BELOW};

/// A body whose consciousness is `c` (a scarred brain is the only thing wrong).
fn with_consciousness(c: f32) -> Body {
    let mut b = Body::new();
    let brain = b.find(Kind::Brain, Side::Center).expect("brain");
    b.parts[brain].scar = 1.0 - c;
    b
}

fn no_legs() -> Body {
    let mut b = Body::new();
    for side in [Side::Left, Side::Right] {
        let leg = b.find(Kind::Leg, side).expect("leg");
        b.hurt(leg, 1000.0, Damage::Cut);
    }
    b
}

#[test]
fn downed_by_consciousness() {
    assert!(status(&with_consciousness(0.29)).is);
    assert!(!status(&with_consciousness(0.31)).is);
    // Hysteresis: once down, up only above DOWNED_BELOW + LEAVE_MARGIN.
    assert!(status_with(&with_consciousness(0.34), true).is);
    assert!(!status_with(&with_consciousness(0.36), true).is);
    assert!((DOWNED_BELOW + LEAVE_MARGIN - 0.35).abs() < 1e-6);
    // Not down before, 0.34 is fine.
    assert!(!status_with(&with_consciousness(0.34), false).is);
}

#[test]
fn downed_by_no_legs() {
    let b = no_legs();
    let st = status(&b);
    assert!(st.is, "moving {}", b.capacities().moving);
    assert_eq!(st.why, Why::Legs);
    let mut one = Body::new();
    let leg = one.find(Kind::Leg, Side::Left).unwrap();
    one.hurt(leg, 1000.0, Damage::Cut);
    assert!(!status(&one).is, "one leg left: moving {}", one.capacities().moving);
    assert_eq!(MIN_MOVING, 0.15);
}

#[test]
fn downed_by_blood_loss() {
    let mut b = Body::new();
    b.blood = 0.15;
    let st = status(&b);
    assert!(st.is);
    assert_eq!(st.why, Why::BloodLoss);
    assert_eq!(b.death(), None);
    b.blood = 0.0;
    assert_eq!(b.death(), Some(Death::Blood));
}

#[test]
fn entity_health_never_reaches_zero_while_the_body_lives() {
    // With the death hook: the body's share, floored at 10%.
    assert_eq!(entity_health(0.0, 20.0, true), 2.0);
    assert_eq!(entity_health(0.5, 20.0, true), 10.0);
    // Without it: the band [0.5, 1.0] x max.
    assert_eq!(entity_health(0.0, 20.0, false), 10.0);
    assert_eq!(entity_health(1.0, 20.0, false), 20.0);
    assert_eq!(entity_health(0.5, 20.0, false), 15.0);
}

#[test]
fn vital_part_destroyed_kills() {
    let mut b = Body::new();
    let head = b.find(Kind::Head, Side::Center).unwrap();
    b.hurt(head, 1000.0, Damage::Blunt);
    assert!(matches!(b.death(), Some(Death::Brain)));
    let mut h = Body::new();
    let heart = h.find(Kind::Heart, Side::Center).unwrap();
    h.hurt(heart, 1000.0, Damage::Stab);
    assert!(h.death().is_some(), "a destroyed heart is death");
}

#[test]
fn downed_roll_is_theme_bs_function() {
    // A huge blow on a nearly dead body kills; a tiny one on a healthy body never does.
    let mut rng = Rng::new(7);
    assert!(downed_roll(200.0, Damage::Cut, 0.1, &mut rng));
    let mut rng = Rng::new(7);
    assert!(!(0..100).any(|_| downed_roll(0.0, Damage::Blunt, 1.0, &mut rng)));
}

#[test]
fn clamp_hit_leaves_one_health() {
    assert_eq!(clamp_hit(5.0, 20.0), 5.0);
    assert_eq!(clamp_hit(19.0, 20.0), 19.0);
    assert_eq!(clamp_hit(30.0, 20.0), 19.0);
    assert_eq!(clamp_hit(1000.0, 2.0), 1.0);
    assert_eq!(clamp_hit(4.0, 1.0), 0.0);
    assert_eq!(clamp_hit(4.0, 0.5), 0.0);
    assert_eq!(clamp_hit(0.0, 20.0), 0.0);
    assert_eq!(clamp_hit(f32::NAN, 20.0), 0.0);
}

#[test]
fn death_is_cancelled_only_while_the_body_lives() {
    assert!(cancel_death(true, false));
    assert!(!cancel_death(true, true), "a dead body lets the entity die");
    assert!(!cancel_death(false, false), "an unprotected entity dies as the game says");
    assert!(!cancel_death(false, true));
}
