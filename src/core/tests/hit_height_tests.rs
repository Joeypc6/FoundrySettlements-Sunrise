//! #218: the attacker's height weighs where an unaimed blow lands.

use crate::core::body::{Body, Damage, Kind, Rng, attacker_height, height_weight};
use crate::core::body_armour::aim_part;

const ROLLS: usize = 4000;

/// Head-and-neck hits and leg hits out of [`ROLLS`] picks.
fn spread(height: Option<f32>) -> (usize, usize) {
    let body = Body::new();
    let mut rng = Rng::new(11);
    let (mut high, mut low) = (0, 0);
    for _ in 0..ROLLS {
        match body.parts[body.pick_at_height(&mut rng, Damage::Blunt, Some(false), height)].kind {
            Kind::Head | Kind::Eye | Kind::Ear | Kind::Jaw | Kind::Nose | Kind::Neck => high += 1,
            Kind::Leg | Kind::Foot | Kind::Toe => low += 1,
            _ => {}
        }
    }
    (high, low)
}

#[test]
fn a_low_attacker_finds_the_legs_and_a_tall_one_the_head() {
    let level = spread(None);
    let (short, tall) = (spread(Some(0.5)), spread(Some(1.5)));
    assert!(
        short.1 > level.1 && short.0 * 2 < level.0,
        "{short:?} against {level:?}"
    );
    assert!(
        tall.0 > level.0 && tall.1 * 2 < level.1,
        "{tall:?} against {level:?}"
    );
    assert_eq!(spread(Some(1.0)), level);
}

#[test]
fn the_height_is_read_from_the_two_boxes() {
    let stands = |height: f64| [[0.0, 64.0, 0.0], [0.6, 64.0 + height, 0.6]];
    assert_eq!(attacker_height(stands(2.0), stands(2.0)), Some(1.0));
    assert_eq!(attacker_height(stands(1.0), stands(2.0)), Some(0.5));
    let above = [[0.0, 65.0, 0.0], [0.6, 67.0, 0.6]];
    assert_eq!(attacker_height(above, stands(2.0)), Some(1.5));
    assert_eq!(attacker_height(stands(2.0), stands(0.0)), None);
    assert_eq!(height_weight(Kind::Head, Some(f32::NAN)), 1.0);
    assert_eq!(
        height_weight(Kind::Leg, Some(9.0)),
        height_weight(Kind::Leg, Some(1.75))
    );
}

#[test]
fn an_npc_aiming_from_low_down_picks_more_legs() {
    let body = Body::new();
    let legs = |height: Option<f32>| {
        let mut rng = Rng::new(5);
        (0..ROLLS)
            .filter(|_| {
                aim_part(&body, &mut rng, 2, Damage::Cut, Some(false), None, height)
                    .is_some_and(|(k, _)| k == Kind::Leg)
            })
            .count()
    };
    assert!(legs(Some(0.5)) > legs(None) * 3 / 2);
}
