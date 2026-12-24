//! Body parts, surgery and bionics (BP1, BP2, BN1).

use super::bionics::{self, Tier};
use super::body::surgery::{self, Patient, Refusal, Setting};
use super::body::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn at(b: &Body, k: Kind, s: Side) -> usize {
    b.find(k, s).unwrap()
}

#[test]
fn traversal_uses_working_limb_chains_and_prosthetic_efficiency() {
    let mut body = Body::new();
    let left_arm = at(&body, Kind::Arm, Side::Left);
    let right_arm = at(&body, Kind::Arm, Side::Right);
    let left_leg = at(&body, Kind::Leg, Side::Left);
    let right_leg = at(&body, Kind::Leg, Side::Right);
    assert_eq!(body.traversal(), crate::core::pathing::Traversal { swim: true, climb: true });
    body.force_state(left_arm, State::Missing);
    body.force_state(left_leg, State::Missing);
    body.force_state(right_leg, State::Missing);
    assert!(!body.traversal().swim);
    assert!(!body.traversal().climb);
    body.force_state(left_leg, State::Fitted { item: "peg".into(), efficiency: 0.5 });
    assert!(body.traversal().swim);
    assert!(!body.traversal().climb);
    body.force_state(left_arm, State::Fitted { item: "bionic".into(), efficiency: 1.25 });
    assert!(body.traversal().climb);
    body.force_state(right_arm, State::Fitted { item: "damaged".into(), efficiency: 0.49 });
    assert!(!body.traversal().climb);
}

#[test]
fn injured_leg_below_half_no_longer_counts_for_swimming() {
    let mut body = Body::new();
    for side in [Side::Left, Side::Right] {
        let arm = at(&body, Kind::Arm, side);
        body.force_state(arm, State::Missing);
    }
    let leg = at(&body, Kind::Leg, Side::Left);
    assert!(body.traversal().swim);
    body.hurt(leg, 18.0, Damage::Stab);
    assert!(body.leg_efficiency(Side::Left) < 0.5);
    assert!(!body.traversal().swim);
}

/// Drops fresh stumps, so a test of what a lost part costs is not also counting their pain.
fn closed(b: &mut Body) -> &mut Body {
    for p in b.parts.iter_mut() {
        p.injuries.retain(|i| i.stump_of.is_none());
    }
    b
}

fn heart(b: &Body) -> usize {
    at(b, Kind::Heart, Side::Center)
}

/// Tries seeds until the operation succeeds; returns the body afterwards and the report.
fn until_success(body: &Body, mut op: impl FnMut(&mut Body, &mut Rng) -> Result<surgery::Report, Refusal>) -> (Body, surgery::Report) {
    for seed in 0..500 {
        let mut b = body.clone();
        let mut rng = Rng::new(seed);
        let r = op(&mut b, &mut rng).expect("not refused");
        if r.success {
            return (b, r);
        }
    }
    panic!("never succeeded");
}

fn until_failure(body: &Body, mut op: impl FnMut(&mut Body, &mut Rng) -> Result<surgery::Report, Refusal>) -> (Body, surgery::Report) {
    for seed in 0..2000 {
        let mut b = body.clone();
        let mut rng = Rng::new(seed);
        let r = op(&mut b, &mut rng).expect("not refused");
        if !r.success {
            return (b, r);
        }
    }
    panic!("never failed");
}

// ---------------------------------------------------------------------------------- BP1: the body

#[test]
fn a_new_body_has_every_part_and_full_capacities() {
    let b = Body::new();
    assert_eq!(b.all(Kind::Finger).len(), 10);
    assert_eq!(b.all(Kind::Toe).len(), 10);
    assert_eq!(b.all(Kind::Eye).len(), 2);
    assert_eq!(b.all(Kind::Lung).len(), 2);
    assert_eq!(b.all(Kind::Kidney).len(), 2);
    assert_eq!(b.all(Kind::Arm).len(), 2);
    assert_eq!(b.all(Kind::Leg).len(), 2);
    for k in [Kind::Head, Kind::Brain, Kind::Jaw, Kind::Nose, Kind::Neck, Kind::Torso, Kind::Heart, Kind::Liver, Kind::Stomach, Kind::Spine] {
        assert_eq!(b.all(k).len(), 1, "{k:?}");
    }
    let c = b.capacities();
    for v in [c.consciousness, c.sight, c.hearing, c.moving, c.manipulation, c.breathing, c.blood_pumping, c.filtration] {
        assert!(near(v, 1.0));
    }
    assert!(near(b.work_speed_factor(), 1.0));
    assert!(near(b.move_speed_factor(), 1.0));
    assert!(near(b.health_fraction(), 1.0));
    assert!(!b.is_dead());
}

#[test]
fn coverage_roots_sum_to_one() {
    let b = Body::new();
    let total: f32 = b.parts.iter().filter(|p| p.parent.is_none()).map(|p| p.coverage).sum();
    assert!(near(total, 1.0));
}

#[test]
fn hits_land_on_parts_by_coverage() {
    let mut rng = Rng::new(7);
    let b = Body::new();
    let (mut torso, mut head, mut limb) = (0, 0, 0);
    let n = 6000;
    for _ in 0..n {
        let i = b.pick(&mut rng, Damage::Blunt);
        match b.parts[i].kind {
            Kind::Torso | Kind::Heart | Kind::Lung | Kind::Liver | Kind::Kidney | Kind::Stomach | Kind::Spine | Kind::Neck => torso += 1,
            Kind::Head | Kind::Brain | Kind::Eye | Kind::Ear | Kind::Nose | Kind::Jaw => head += 1,
            _ => limb += 1,
        }
    }
    let f = |x: i32| x as f32 / n as f32;
    assert!((f(torso) - 0.46).abs() < 0.04, "torso {}", f(torso));
    assert!((f(head) - 0.08).abs() < 0.03, "head {}", f(head));
    assert!((f(limb) - 0.46).abs() < 0.04, "limbs {}", f(limb));
}

#[test]
fn organs_are_hit_only_through_the_torso_and_never_by_fire() {
    let b = Body::new();
    let mut rng = Rng::new(3);
    let mut organs = 0;
    for _ in 0..3000 {
        let i = b.pick(&mut rng, Damage::Burn);
        assert!(!b.parts[i].inside, "fire reached {:?}", b.parts[i].kind);
    }
    for _ in 0..3000 {
        let i = b.pick(&mut rng, Damage::Stab);
        if b.parts[i].inside {
            organs += 1;
        }
    }
    assert!(organs > 200, "stabs went through to an organ {organs} times");
}

#[test]
fn a_hit_makes_an_injury_and_lowers_the_part() {
    let mut b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    let h = b.hurt(arm, 10.0, Damage::Cut);
    assert_eq!(h.part, arm);
    assert!(near(h.damage, 10.0));
    assert!(near(b.parts[arm].hp(), 20.0));
    assert_eq!(b.parts[arm].injuries.len(), 1);
    assert!(h.destroyed.is_empty());
    assert!(b.capacities().manipulation < 1.0);
}

#[test]
fn damage_picks_a_part_and_applies() {
    let mut b = Body::new();
    let mut rng = Rng::new(11);
    let h = b.damage(&mut rng, 3.0, Damage::Blunt);
    assert!(near(h.damage, 3.0));
    assert!(near(b.parts[h.part].max_hp - b.parts[h.part].hp(), 3.0));
}

#[test]
fn a_destroyed_arm_takes_hand_and_fingers_with_it() {
    let mut b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    let h = b.hurt(arm, 100.0, Damage::Cut);
    assert_eq!(h.destroyed.len(), 1 + 1 + 5);
    assert!(b.is_missing(arm));
    for c in b.children(arm) {
        assert!(b.is_missing(c));
    }
    let c = closed(&mut b).capacities();
    assert!(near(c.manipulation, 0.5), "{}", c.manipulation);
    assert!(b.work_speed_factor() < 0.8);
    assert!(!b.is_dead());
}

#[test]
fn hits_on_a_missing_part_go_to_its_parent() {
    let mut b = Body::new();
    let hand = at(&b, Kind::Hand, Side::Left);
    let arm = at(&b, Kind::Arm, Side::Left);
    b.hurt(hand, 100.0, Damage::Cut);
    assert!(b.is_missing(hand));
    let h = b.hurt(hand, 5.0, Damage::Cut);
    assert_eq!(h.part, arm);
}

#[test]
fn lost_fingers_dull_the_hand_but_not_to_nothing() {
    let mut b = Body::new();
    for i in b.all(Kind::Finger).into_iter().filter(|&i| b.parts[i].side == Side::Left).collect::<Vec<_>>() {
        b.hurt(i, 50.0, Damage::Cut);
    }
    let m = b.capacities().manipulation;
    assert!(m < 1.0 && m > 0.65, "{m}");
}

#[test]
fn leg_mobility_tracks_damage_healing_and_missing_limbs() {
    let mut b = Body::new();
    let left = at(&b, Kind::Leg, Side::Left);
    let right = at(&b, Kind::Leg, Side::Right);
    assert!(b.can_sprint());
    assert!(b.has_working_leg());
    assert_eq!(b.limp(), None);
    b.hurt(left, 18.0, Damage::Stab);
    let (side, severity) = b.limp().unwrap();
    assert_eq!(side, Side::Left);
    assert!(severity > 0.0 && severity < 1.0);
    assert!(b.leg_efficiency(Side::Left) < 0.5);
    assert!(!b.can_sprint());
    b.parts[left].injuries.clear();
    assert_eq!(b.limp(), None);
    assert!(b.can_sprint());
    b.force_state(left, State::Missing);
    assert_eq!(b.limp(), Some((Side::Left, 1.0)));
    assert!(b.has_working_leg());
    assert!(!b.can_sprint());
    b.force_state(right, State::Missing);
    assert!(!b.has_working_leg());
}

#[test]
fn leg_mobility_accounts_for_feet_and_prosthetics() {
    let mut b = Body::new();
    let left = at(&b, Kind::Leg, Side::Left);
    let foot = at(&b, Kind::Foot, Side::Right);
    b.hurt(foot, 13.0, Damage::Blunt);
    assert!(!b.can_sprint());
    assert_eq!(b.limp().unwrap().0, Side::Right);
    b.parts[foot].injuries.clear();
    b.force_state(left, State::Fitted { item: "foundry_settlements:peg_leg".into(), efficiency: 0.6 });
    assert!(!b.can_sprint());
    assert!(b.has_working_leg());
    b.force_state(left, State::Fitted { item: "bionic".into(), efficiency: 1.25 });
    assert!(b.can_sprint());
    assert_eq!(b.limp(), None);
    b.force_state(foot, State::Missing);
    assert!(!b.can_sprint());
    assert_eq!(b.limp(), Some((Side::Right, 1.0)));
}

#[test]
fn sprint_uses_shared_leg_efficiency_for_simple_prosthetics_and_natural_health_gates() {
    let mut b = Body::new();
    let left = at(&b, Kind::Leg, Side::Left);
    b.force_state(left, State::Fitted { item: "foundry_settlements:simple_prosthetic_leg".into(), efficiency: 0.85 });
    assert!(b.can_sprint());
    b.force_state(left, State::Fitted { item: "foundry_settlements:bionic_leg".into(), efficiency: 1.25 });
    assert!(b.can_sprint());
    b.force_state(left, State::Natural);
    b.hurt(left, 60.0, Damage::Cut);
    assert!(!b.can_sprint());
    let foot = at(&b, Kind::Foot, Side::Right);
    b.parts[left].injuries.clear();
    b.hurt(foot, 60.0, Damage::Cut);
    assert!(!b.can_sprint());
}

#[test]
fn a_damaged_fitted_leg_below_half_health_cannot_sprint_when_efficiency_is_still_half() {
    let mut b = Body::new();
    let left = at(&b, Kind::Leg, Side::Left);
    b.force_state(left, State::Fitted { item: "foundry_settlements:bionic_leg".into(), efficiency: 1.25 });
    b.hurt(left, 16.0, Damage::Cut);
    assert!(b.parts[left].hp_frac() < 0.5);
    assert!(b.leg_efficiency(Side::Left) >= 0.5);
    assert!(!b.can_sprint());
}

#[test]
fn legs_set_move_speed() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Leg, Side::Left), 100.0, Damage::Cut);
    assert!(near(closed(&mut b).move_speed_factor(), 0.5), "{}", b.move_speed_factor());
    b.hurt(at(&b, Kind::Leg, Side::Right), 100.0, Damage::Cut);
    assert!(near(b.move_speed_factor(), 0.0));
    assert!(!b.is_dead());
}

#[test]
fn a_hurt_foot_slows_the_walk_a_little() {
    let mut b = Body::new();
    for t in b.all(Kind::Toe).into_iter().filter(|&i| b.parts[i].side == Side::Left).collect::<Vec<_>>() {
        b.hurt(t, 50.0, Damage::Cut);
    }
    let m = b.move_speed_factor();
    assert!(m < 1.0 && m > 0.75, "{m}");
}

#[test]
fn eyes_make_sight_and_ears_hearing() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Eye, Side::Left), 50.0, Damage::Cut);
    assert!(near(closed(&mut b).capacities().sight, 0.5));
    assert!(near(b.capacities().hearing, 1.0));
    b.hurt(at(&b, Kind::Eye, Side::Right), 50.0, Damage::Cut);
    assert!(near(b.capacities().sight, 0.0));
    b.hurt(at(&b, Kind::Ear, Side::Left), 50.0, Damage::Cut);
    b.hurt(at(&b, Kind::Ear, Side::Right), 50.0, Damage::Cut);
    assert!(near(closed(&mut b).capacities().hearing, 0.0));
    assert!(!b.is_dead());
}

#[test]
fn blind_workers_are_slower_at_careful_work_than_at_hauling() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Eye, Side::Left), 50.0, Damage::Cut);
    b.hurt(at(&b, Kind::Eye, Side::Right), 50.0, Damage::Cut);
    let careful = closed(&mut b).work_speed_for(WorkClass::Careful);
    let haul = b.work_speed_for(WorkClass::Hauling);
    assert!(careful < haul, "{careful} {haul}");
    assert!(near(haul, 1.0));
}

#[test]
fn vital_parts_kill() {
    let mut b = Body::new();
    let h = b.hurt(heart(&b), 100.0, Damage::Stab);
    assert_eq!(h.death, Some(Death::Heart));

    let mut b = Body::new();
    let brain = at(&b, Kind::Brain, Side::Center);
    assert_eq!(b.hurt(brain, 10.0, Damage::Bullet).death, Some(Death::Brain));

    let mut b = Body::new();
    let torso = at(&b, Kind::Torso, Side::Center);
    assert_eq!(b.hurt(torso, 40.0, Damage::Blunt).death, Some(Death::Torso));

    let mut b = Body::new();
    let head = at(&b, Kind::Head, Side::Center);
    assert_eq!(b.hurt(head, 25.0, Damage::Blunt).death, Some(Death::Brain));

    let mut b = Body::new();
    let neck = at(&b, Kind::Neck, Side::Center);
    assert_eq!(b.hurt(neck, 25.0, Damage::Cut).death, Some(Death::Neck));
}

#[test]
fn lungs_liver_and_kidneys_each_have_their_rule() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Lung, Side::Left), 50.0, Damage::Stab);
    assert!(near(b.capacities().breathing, 0.5));
    assert!(!b.is_dead());
    assert_eq!(b.hurt(at(&b, Kind::Lung, Side::Right), 50.0, Damage::Stab).death, Some(Death::Breathing));

    let mut b = Body::new();
    assert_eq!(b.hurt(at(&b, Kind::Liver, Side::Center), 100.0, Damage::Stab).death, Some(Death::Filtration));

    let mut b = Body::new();
    b.hurt(at(&b, Kind::Kidney, Side::Left), 50.0, Damage::Stab);
    assert!(!b.is_dead(), "one kidney is enough");
    assert_eq!(b.hurt(at(&b, Kind::Kidney, Side::Right), 50.0, Damage::Stab).death, Some(Death::Filtration));
}

#[test]
fn a_broken_spine_stops_walking_but_not_the_hands() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Spine, Side::Center), 50.0, Damage::Blunt);
    let c = b.capacities();
    assert!(near(c.moving, 0.0));
    assert!(c.manipulation > 0.8);
    assert!(!b.is_dead());
}

#[test]
fn untended_bleeding_kills_and_tending_stops_it() {
    let mut b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    b.hurt(arm, 15.0, Damage::Cut);
    let rate = b.bleed_rate();
    assert!(rate > 0.02, "{rate}");
    let mut rng = Rng::new(1);
    let mut dead = b.clone();
    dead.tick(&mut rng, 60.0, Rest::Active);
    assert_eq!(dead.death(), Some(Death::Blood));

    let q = b.tend_all(&mut rng, 6, Medicine::Medicine, TendCtx::default()).unwrap();
    assert!(q > 0.3);
    assert!(near(b.bleed_rate(), 0.0));
    b.tick(&mut rng, 24.0, Rest::Active);
    assert!(!b.is_dead());
    assert!(b.blood > 0.99);
}

#[test]
fn blood_loss_dims_consciousness() {
    let mut b = Body::new();
    b.blood = 0.5;
    assert!(b.capacities().consciousness < 0.9);
    b.blood = 0.15;
    assert!(b.capacities().is_downed());
    assert!(near(b.move_speed_factor(), 0.0));
    assert!(near(b.work_speed_factor(), 0.0));
}

#[test]
fn needing_tend_lists_the_worst_bleeder_first() {
    let mut b = Body::new();
    let l = at(&b, Kind::Leg, Side::Left);
    let a = at(&b, Kind::Arm, Side::Right);
    b.hurt(l, 3.0, Damage::Blunt);
    b.hurt(a, 8.0, Damage::Cut);
    let w = b.needing_tend();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].part, a);
    let mut rng = Rng::new(2);
    assert!(b.tend(&mut rng, w[0].part, w[0].injury, 5, Medicine::None, TendCtx::default()).is_some());
    assert!(b.tend(&mut rng, w[0].part, w[0].injury, 5, Medicine::None, TendCtx::default()).is_none(), "already tended");
    assert_eq!(b.needing_tend().len(), 1);
}

#[test]
fn treatment_quality_follows_skill_and_medicine() {
    let q = |skill, med| {
        let mut sum = 0.0;
        for seed in 0..40 {
            let mut b = Body::new();
            b.hurt(at(&b, Kind::Arm, Side::Left), 5.0, Damage::Cut);
            sum += b.tend(&mut Rng::new(seed), at(&b, Kind::Arm, Side::Left), 0, skill, med, TendCtx::default()).unwrap();
        }
        sum / 40.0
    };
    assert!(q(9, Medicine::Medicine) > q(2, Medicine::Medicine));
    assert!(q(5, Medicine::Medicine) > q(5, Medicine::None));
    assert!(q(5, Medicine::Advanced) > q(5, Medicine::Medicine));
}

#[test]
fn wounds_heal_faster_tended_and_in_a_hospital_bed() {
    let wound = |tended: bool, rest: Rest| {
        let mut b = Body::new();
        let a = at(&b, Kind::Arm, Side::Left);
        b.hurt(a, 12.0, Damage::Blunt);
        let mut rng = Rng::new(5);
        if tended {
            b.tend_all(&mut rng, 8, Medicine::Medicine, TendCtx::default());
        }
        b.tick(&mut rng, 24.0, rest);
        b.parts[a].injuries.iter().map(|i| i.hp).sum::<f32>()
    };
    assert!(wound(false, Rest::Active) < 12.0);
    assert!(wound(true, Rest::Active) < wound(false, Rest::Active));
    assert!(wound(false, Rest::Hospital) < wound(false, Rest::Active));
    let mut b = Body::new();
    let a = at(&b, Kind::Arm, Side::Left);
    b.hurt(a, 12.0, Damage::Blunt);
    b.tick(&mut Rng::new(1), 24.0 * 10.0, Rest::Active);
    assert!(b.parts[a].injuries.is_empty());
}

#[test]
fn big_wounds_may_scar_small_ones_never() {
    // The colony sim: 2% at 14 hit points and over, none under 5 (see `body_wiring_tests` for the formula).
    let mut scarred = 0;
    for seed in 0..4000 {
        let mut b = Body::new();
        let a = at(&b, Kind::Arm, Side::Left);
        b.hurt(a, 15.0, Damage::Blunt);
        b.tick(&mut Rng::new(seed), 24.0 * 10.0, Rest::Active);
        if b.parts[a].scar > 0.0 {
            scarred += 1;
            assert!(b.eff(a) < 1.0);
        }
    }
    assert!(scarred > 20 && scarred < 160, "{scarred}");
    let mut b = Body::new();
    let a = at(&b, Kind::Arm, Side::Left);
    b.hurt(a, 2.0, Damage::Blunt);
    b.tick(&mut Rng::new(1), 240.0, Rest::Active);
    assert!(near(b.parts[a].scar, 0.0));
}

#[test]
fn pain_dims_consciousness_and_can_down_a_person() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Torso, Side::Center), 10.0, Damage::Blunt);
    b.hurt(at(&b, Kind::Leg, Side::Left), 25.0, Damage::Blunt);
    let c = b.capacities().consciousness;
    assert!(c < 0.7 && c > 0.5, "{c}");
    assert!(!b.capacities().is_downed());
    b.hurt(at(&b, Kind::Leg, Side::Right), 25.0, Damage::Blunt);
    b.hurt(at(&b, Kind::Arm, Side::Left), 25.0, Damage::Blunt);
    assert!(b.capacities().is_downed());
    assert!(b.health_fraction() < 0.3);
    assert!(near(b.work_speed_factor(), 0.0));
}

#[test]
fn health_fraction_is_what_rc4_reads() {
    let mut b = Body::new();
    assert!(near(b.health_fraction(), 1.0));
    b.hurt(at(&b, Kind::Torso, Side::Center), 12.0, Damage::Blunt);
    let h = b.health_fraction();
    assert!(h < 0.95 && h > 0.5, "{h}");
    let mut b = Body::new();
    b.hurt(heart(&b), 100.0, Damage::Stab);
    assert!(near(b.health_fraction(), 0.0));
}

#[test]
fn bodies_survive_a_save() {
    let mut b = Body::new();
    b.hurt(at(&b, Kind::Arm, Side::Left), 100.0, Damage::Cut);
    b.hurt(at(&b, Kind::Leg, Side::Right), 5.0, Damage::Cut);
    let s = serde_json::to_string(&b).unwrap();
    let back: Body = serde_json::from_str(&s).unwrap();
    assert_eq!(b, back);
}

#[test]
fn the_rng_is_deterministic_and_even() {
    let mut a = Rng::new(9);
    let mut b = Rng::new(9);
    assert_eq!(a.next_u64(), b.next_u64());
    let mut r = Rng::new(1);
    let mean: f32 = (0..5000).map(|_| r.f32()).sum::<f32>() / 5000.0;
    assert!((mean - 0.5).abs() < 0.03);
    assert!((0..100).all(|_| (0.0..1.0).contains(&r.f32())));
}

// ---------------------------------------------------------------------------------- BN1: bionics

#[test]
fn the_registry_is_complete_and_consistent() {
    let naturals = natural_part_items();
    assert_eq!(naturals.len(), 15);
    let bion = bionics::items();
    assert_eq!(bion.len(), 18);
    let mut all: Vec<&str> = naturals.iter().chain(bion.iter()).copied().collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 33, "ids are unique");
    assert!(all.iter().all(|i| i.starts_with("foundry_settlements:")));
    for want in ["peg_leg", "wooden_hand", "simple_prosthetic_arm", "simple_prosthetic_leg", "cochlear_implant", "bionic_arm", "bionic_leg", "bionic_eye", "bionic_ear", "bionic_spine", "bionic_heart", "bionic_stomach", "advanced_bionic_arm", "advanced_bionic_leg", "advanced_bionic_eye", "relic_arm", "relic_leg", "relic_eye"] {
        assert!(bionics::def(&format!("foundry_settlements:{want}")).is_some(), "{want}");
    }
    for k in NATURAL_KINDS {
        assert_eq!(Kind::of_item(k.natural_item().unwrap()), Some(k));
    }
    assert_eq!(Kind::of_item("foundry_settlements:peg_leg"), None);
}

#[test]
fn efficiencies_follow_the_tiers() {
    let e = |id: &str| bionics::efficiency_of(&format!("foundry_settlements:{id}")).unwrap();
    assert!(near(e("peg_leg"), 0.6));
    assert!(near(e("bionic_arm"), 1.25));
    assert!(near(e("advanced_bionic_arm"), 1.35));
    for d in bionics::DEFS {
        let want = match d.tier {
            Tier::Wooden => 0.6..=0.6,
            Tier::Simple => 0.5..=0.85,
            // The bionic spine only makes good (the colony sim 100%).
            Tier::Bionic => 1.0..=1.25,
            Tier::Advanced => 1.35..=1.35,
            Tier::Relic => 1.5..=1.5,
        };
        assert!(want.contains(&bionics::efficiency_of(d.id).unwrap()), "{}", d.id);
        // Only what the bench makes has a recipe and a work time.
        assert!(d.is_craftable() != d.ingredients.is_empty() && d.ingredients.iter().all(|(i, n)| i.contains(':') && *n > 0), "{}", d.id);
        assert!(d.is_craftable() == (d.work_secs > 0) && d.skill <= 10);
    }
    let mut last = Tier::Wooden;
    for d in bionics::DEFS {
        assert!(d.tier >= last, "cheapest first");
        last = d.tier;
    }
}

#[test]
fn recipes_unlock_by_research_and_skill() {
    let none = |_: &str| false;
    assert_eq!(bionics::craftable(&none, 10).len(), 2, "the wooden ones need no research");
    let simple = |r: &str| r == bionics::PROSTHETICS;
    let low = bionics::craftable(&simple, 0);
    assert_eq!(low.len(), 2, "peg leg and wooden hand at skill 0");
    assert!(bionics::craftable(&simple, 10).len() == 5);
    let all = |_: &str| true;
    assert_eq!(bionics::craftable(&all, 10).len(), 15);
}

#[test]
fn a_peg_leg_stands_in_for_a_lost_leg() {
    let mut b = Body::new();
    let leg = at(&b, Kind::Leg, Side::Left);
    b.hurt(leg, 100.0, Damage::Cut);
    assert!(near(closed(&mut b).move_speed_factor(), 0.5));
    let peg = PartItem::artificial("foundry_settlements:peg_leg", 1.0);
    let (b2, r) = until_success(&b, |b, rng| surgery::install(b, rng, leg, &peg, &Setting::good(10)));
    assert!(r.replaced.is_none());
    assert!(near(b2.move_speed_factor(), 0.8), "{}", b2.move_speed_factor());
    let both = {
        let mut x = b2.clone();
        x.hurt(at(&x, Kind::Leg, Side::Right), 100.0, Damage::Cut);
        x
    };
    let leg_r = at(&both, Kind::Leg, Side::Right);
    let (b3, _) = until_success(&both, |b, rng| surgery::install(b, rng, leg_r, &peg, &Setting::good(10)));
    assert!(near(b3.move_speed_factor(), 0.6));
}

#[test]
fn a_wooden_hand_needs_the_arm_and_works_at_sixty_percent() {
    let mut b = Body::new();
    let hand = at(&b, Kind::Hand, Side::Left);
    b.hurt(hand, 100.0, Damage::Cut);
    let wood = PartItem::artificial("foundry_settlements:wooden_hand", 1.0);
    let (b2, _) = until_success(&b, |b, rng| surgery::install(b, rng, hand, &wood, &Setting::good(10)));
    // Left arm chain 0.6, right 1.0.
    let m = b2.capacities().manipulation;
    assert!(m > 0.74 && m < 0.82, "{m}");

    let mut no_arm = Body::new();
    no_arm.hurt(at(&no_arm, Kind::Arm, Side::Left), 100.0, Damage::Cut);
    assert_eq!(surgery::install(&mut no_arm, &mut Rng::new(1), hand, &wood, &Setting::good(10)).unwrap_err(), Refusal::ParentMissing);
}

#[test]
fn bionic_arms_beat_natural_ones() {
    let mut b = Body::new();
    let bionic = PartItem::artificial("foundry_settlements:bionic_arm", 1.0);
    for s in [Side::Left, Side::Right] {
        let arm = at(&b, Kind::Arm, s);
        let (b2, r) = until_success(&b, |b, rng| surgery::install(b, rng, arm, &bionic, &Setting::good(10)));
        let old = r.replaced.unwrap();
        assert_eq!(old.item, "foundry_settlements:part_arm", "the living arm comes out as an item");
        b = b2;
    }
    let c = b.capacities();
    assert!(near(c.manipulation, 1.25), "{}", c.manipulation);
    assert!(b.work_speed_factor() > 1.1);
    // Fingers under a fitted arm are hidden, and a hit takes the arm.
    let f = b.all(Kind::Finger)[0];
    assert!(b.is_covered(f) && b.is_missing(f));
    let h = b.hurt(at(&b, Kind::Arm, Side::Left), 5.0, Damage::Cut);
    assert_eq!(h.part, at(&b, Kind::Arm, Side::Left));
}

#[test]
fn advanced_legs_make_a_runner() {
    let mut b = Body::new();
    let adv = PartItem::artificial("foundry_settlements:advanced_bionic_leg", 1.0);
    for s in [Side::Left, Side::Right] {
        let leg = at(&b, Kind::Leg, s);
        b = until_success(&b, |b, rng| surgery::install(b, rng, leg, &adv, &Setting::good(10))).0;
    }
    assert!(near(b.move_speed_factor(), 1.35));
}

#[test]
fn bionic_eyes_ears_spine_heart_and_stomach_fit_their_own_slots_only() {
    let b = Body::new();
    let s = Setting::good(10);
    let try_fit = |id: &str, k: Kind, side: Side| {
        let mut x = b.clone();
        surgery::install(&mut x, &mut Rng::new(1), at(&b, k, side), &PartItem::artificial(id, 1.0), &s).map(|_| ())
    };
    assert!(try_fit("foundry_settlements:bionic_eye", Kind::Eye, Side::Left).is_ok());
    assert!(try_fit("foundry_settlements:bionic_ear", Kind::Ear, Side::Left).is_ok());
    assert!(try_fit("foundry_settlements:cochlear_implant", Kind::Ear, Side::Right).is_ok());
    assert!(try_fit("foundry_settlements:bionic_spine", Kind::Spine, Side::Center).is_ok());
    assert!(try_fit("foundry_settlements:bionic_heart", Kind::Heart, Side::Center).is_ok());
    assert!(try_fit("foundry_settlements:bionic_stomach", Kind::Stomach, Side::Center).is_ok());
    assert_eq!(try_fit("foundry_settlements:bionic_eye", Kind::Ear, Side::Left), Err(Refusal::WrongSlot));
    assert_eq!(try_fit("foundry_settlements:bionic_leg", Kind::Arm, Side::Left), Err(Refusal::WrongSlot));
}

#[test]
fn bionic_eyes_and_spine_raise_capacities() {
    let mut b = Body::new();
    let eye = PartItem::artificial("foundry_settlements:bionic_eye", 1.0);
    for s in [Side::Left, Side::Right] {
        let i = at(&b, Kind::Eye, s);
        b = until_success(&b, |b, rng| surgery::install(b, rng, i, &eye, &Setting::good(10))).0;
    }
    assert!(near(b.capacities().sight, 1.25));
    let spine = at(&b, Kind::Spine, Side::Center);
    let sp = PartItem::artificial("foundry_settlements:bionic_spine", 1.0);
    b = until_success(&b, |b, rng| surgery::install(b, rng, spine, &sp, &Setting::good(10))).0;
    // A bionic spine is as good as a sound one (the colony sim 100%).
    assert!(near(b.capacities().moving, 1.0));
}

#[test]
fn a_cochlear_implant_restores_hearing() {
    let mut b = Body::new();
    for s in [Side::Left, Side::Right] {
        b.hurt(at(&b, Kind::Ear, s), 50.0, Damage::Cut);
    }
    assert!(near(b.capacities().hearing, 0.0));
    let ci = PartItem::artificial("foundry_settlements:cochlear_implant", 1.0);
    for s in [Side::Left, Side::Right] {
        let ear = at(&b, Kind::Ear, s);
        b = until_success(&b, |b, rng| surgery::install(b, rng, ear, &ci, &Setting::good(10))).0;
    }
    assert!(near(b.capacities().hearing, 0.65));
}

#[test]
fn a_bionic_heart_keeps_a_body_alive_and_comes_out_as_an_item() {
    let mut b = Body::new();
    b.hurt(heart(&b), 100.0, Damage::Stab);
    let h = heart(&b);
    let bh = PartItem::artificial("foundry_settlements:bionic_heart", 1.0);
    let (b2, _) = until_success(&b, |b, rng| surgery::install(b, rng, h, &bh, &Setting::good(10)));
    assert!(!b2.is_dead());
    assert!(near(b2.capacities().blood_pumping, 1.25));
    let (_, r) = until_success(&b2, |b, rng| surgery::remove(b, rng, h, &Setting::good(10), Patient::Prisoner));
    assert_eq!(r.item.unwrap().item, "foundry_settlements:bionic_heart");
}

#[test]
fn prosthetics_neither_bleed_nor_hurt() {
    let mut b = Body::new();
    let arm = at(&b, Kind::Arm, Side::Left);
    let adv = PartItem::artificial("foundry_settlements:bionic_arm", 1.0);
    b = until_success(&b, |b, rng| surgery::install(b, rng, arm, &adv, &Setting::good(10))).0;
    b.hurt(arm, 10.0, Damage::Cut);
    assert!(near(b.bleed_rate(), 0.0));
    assert!(near(b.pain(), 0.0));
    assert!(b.eff(arm) < 1.25, "damage still dulls it");
    // And the doctor may still tend (repair) it.
    assert_eq!(b.needing_tend().len(), 1);
}

#[test]
fn medicine_items_map() {
    assert_eq!(Medicine::of_item("minecraft:honey_bottle"), Medicine::Herbal);
    assert_eq!(Medicine::of_item("minecraft:glistering_melon_slice"), Medicine::Medicine);
    assert_eq!(Medicine::of_item("minecraft:golden_apple"), Medicine::Advanced);
    assert_eq!(Medicine::of_item("minecraft:dirt"), Medicine::None);
}

#[test]
fn an_unhurt_body_bleeds_plus_zero_not_minus_zero() {
    let b = Body::new();
    assert!(b.bleed_rate() == 0.0 && b.bleed_rate().is_sign_positive(), "printed as \"-0.0%/day\" before (bleeding-1672)");
}
