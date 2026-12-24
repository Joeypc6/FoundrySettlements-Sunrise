//! #218: a raid unit's own body: scaled blows, bleeding, limp, downing and saving.

use crate::core::body::{Damage, Kind, Rng, Side, standing_height};
use crate::core::hitboxes::{HitPart, HitRay, Pose};
use crate::core::raider_body::{Strike, Wounds};

fn blow(amount: f32, kind: Damage) -> Strike {
    Strike {
        amount,
        kind,
        height: None,
        ray: None,
        aim: None,
    }
}

#[test]
fn a_blow_wounds_a_part_and_a_tougher_raider_takes_it_lighter() {
    let hurt = |max_health: f32| -> f32 {
        (0..50)
            .map(|seed| {
                let mut wounds = Wounds::new();
                wounds.strike(
                    &mut Rng::new(seed),
                    max_health,
                    blow(6.0, Damage::Cut),
                    None,
                );
                assert!(!wounds.body.is_unhurt());
                wounds
                    .body
                    .parts
                    .iter()
                    .flat_map(|p| p.injuries.iter())
                    .map(|i| i.hp)
                    .sum::<f32>()
            })
            .sum()
    };
    let (common, tough) = (hurt(20.0), hurt(60.0));
    assert!(
        tough > 0.0 && tough < common * 0.6,
        "{tough} against {common}"
    );
}

#[test]
fn nothing_lands_from_a_blow_of_no_damage() {
    let mut wounds = Wounds::new();
    wounds.strike(&mut Rng::new(3), 20.0, blow(0.0, Damage::Cut), None);
    wounds.strike(&mut Rng::new(3), 0.0, blow(5.0, Damage::Cut), None);
    assert!(wounds.body.is_unhurt() && !wounds.is_down());
}

#[test]
fn blows_to_the_legs_make_it_limp_and_enough_of_them_put_it_down() {
    let mut wounds = Wounds::new();
    let mut rng = Rng::new(9);
    while wounds.body.limp().is_none() {
        wounds.strike(
            &mut rng,
            20.0,
            Strike {
                height: Some(0.25),
                ..blow(3.0, Damage::Blunt)
            },
            None,
        );
    }
    assert!(wounds.body.limp().is_some_and(|(_, share)| share > 0.0));
    for _ in 0..200 {
        wounds.strike(
            &mut rng,
            20.0,
            Strike {
                height: Some(0.25),
                ..blow(6.0, Damage::Blunt)
            },
            None,
        );
    }
    assert!(wounds.is_down());
}

#[test]
fn open_wounds_keep_bleeding_between_blows() {
    let mut wounds = Wounds::new();
    wounds.strike(&mut Rng::new(4), 20.0, blow(8.0, Damage::Cut), None);
    let before = wounds.body.blood;
    wounds.pass(&mut Rng::new(1), 1000);
    assert!(wounds.body.blood < before);
}

#[test]
fn saved_wounds_load_as_they_were() {
    let mut wounds = Wounds::new();
    wounds.strike(&mut Rng::new(12), 20.0, blow(7.0, Damage::Stab), None);
    wounds.mortal_since = Some(400);
    let saved = serde_json::to_vec(&wounds).unwrap();
    let loaded: Wounds = serde_json::from_slice(&saved).unwrap();
    assert_eq!(loaded.mortal_since, Some(400));
    assert_eq!(loaded.body.health_fraction(), wounds.body.health_fraction());
    assert_eq!(loaded.body.bleed_rate(), wounds.body.bleed_rate());
}

#[test]
fn a_victim_lying_down_is_not_weighted_by_height() {
    let tall = [[0.0, 64.0, 0.0], [0.6, 65.8, 0.6]];
    let lying = [[0.0, 64.0, 0.0], [0.6, 64.6, 0.6]];
    assert_eq!(standing_height(tall, tall), Some(1.0));
    assert_eq!(standing_height(tall, lying), None);
}

#[test]
fn a_burning_arrow_burns_the_part_it_strikes() {
    let burns = |burning: bool| {
        let mut wounds = Wounds::new();
        let mut ray = HitRay::surface(HitPart::new(Kind::Leg, Side::Left), Pose::Standing);
        ray.burning = burning;
        wounds.strike(
            &mut Rng::new(2),
            20.0,
            Strike {
                ray: Some(ray),
                ..blow(4.0, Damage::Stab)
            },
            None,
        );
        let at = wounds.body.find(Kind::Leg, Side::Left).unwrap();
        let injuries = &wounds.body.parts[at].injuries;
        injuries.iter().filter(|i| i.kind == Damage::Burn).count()
    };
    assert_eq!((burns(false), burns(true)), (0, 1));
}

#[test]
fn a_skilled_attacker_picks_a_raiders_head_and_neck_far_more_often() {
    let high = |aim: u32| {
        (0..400)
            .filter(|&seed| {
                let mut wounds = Wounds::new();
                wounds.strike(
                    &mut Rng::new(seed),
                    20.0,
                    Strike {
                        aim: Some(aim),
                        ..blow(2.0, Damage::Cut)
                    },
                    None,
                );
                wounds.body.parts.iter().any(|p| {
                    !p.injuries.is_empty()
                        && matches!(
                            p.kind,
                            Kind::Head
                                | Kind::Neck
                                | Kind::Brain
                                | Kind::Eye
                                | Kind::Ear
                                | Kind::Jaw
                                | Kind::Nose
                        )
                })
            })
            .count()
    };
    let (skilled, unskilled) = (high(crate::core::people::MAX_LEVEL), high(1));
    assert!(
        skilled > unskilled * 3 && skilled > 100,
        "{skilled} against {unskilled}"
    );
}

#[test]
fn a_raider_holds_by_the_same_hand_rule_as_a_colonist() {
    use crate::core::Slot;
    use crate::core::body::State;
    let mut wounds = Wounds::new();
    assert!(wounds.may_hold(Slot::MainHand, true, 0.25) && wounds.may_hold(Slot::OffHand, false, 0.25));
    let left = wounds.body.find(Kind::Arm, Side::Left).unwrap();
    wounds.body.force_state(left, State::Missing);
    assert!(wounds.may_hold(Slot::MainHand, false, 0.25), "one hand keeps a sword");
    assert!(!wounds.may_hold(Slot::MainHand, true, 0.25), "but no bow");
    assert!(!wounds.may_hold(Slot::OffHand, false, 0.25));
    let right = wounds.body.find(Kind::Arm, Side::Right).unwrap();
    wounds.body.force_state(right, State::Missing);
    assert!(!wounds.may_hold(Slot::MainHand, false, 0.25));
    assert!(wounds.may_hold(Slot::Head, false, 0.25), "armour stays on");
}
