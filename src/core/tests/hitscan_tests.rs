use super::*;
use crate::core::body::{Body, Kind, Rng, Side, State};
use crate::core::body_armour::{self, Armour};
use crate::core::{Hit, Slot};
use std::collections::BTreeMap;

fn target_at(pos: [f64; 3], yaw_deg: f32, pose: Pose) -> TargetTransform {
    TargetTransform { pos, yaw_deg, pose }
}

#[test]
fn humanoid_standing_crouching_and_prone_hitboxes_match_poses() {
    let standing = humanoid_boxes(Pose::Standing);
    let crouching = humanoid_boxes(Pose::Crouching);
    let prone = humanoid_boxes(Pose::Prone);
    assert_eq!(standing.len(), 10);
    assert_eq!(crouching.len(), 10);
    assert_eq!(prone.len(), 10);

    let max_y = |boxes: &[PartBox]| boxes.iter().map(|b| b.max[1]).fold(0.0_f32, f32::max);
    assert!(max_y(standing) > 1.85, "standing head reaches ~1.9 m");
    assert!(max_y(crouching) < 1.60 && max_y(crouching) > 1.40, "crouching is shorter than standing");
    assert!(max_y(prone) <= 0.60, "prone fits inside the 0.6 m low hitbox");

    // In prone pose, head lies forward (+Z) and feet extend back (-Z).
    let head = prone.iter().find(|b| b.kind == Kind::Head).unwrap();
    let foot = prone.iter().find(|b| b.kind == Kind::Foot && b.side == Side::Left).unwrap();
    assert!(head.min[2] > 0.3);
    assert!(foot.max[2] < -0.5);

    assert_eq!(Pose::from_name(Some("swimming"), false, false), Pose::Prone);
    assert_eq!(Pose::from_name(Some("sleeping"), false, false), Pose::Prone);
    assert_eq!(Pose::from_name(Some("crouching"), false, false), Pose::Crouching);
    assert_eq!(Pose::from_name(Some("standing"), true, false), Pose::Crouching);
    assert_eq!(Pose::from_name(Some("standing"), false, false), Pose::Standing);
}

#[test]
fn melee_ray_hits_exact_head_torso_arm_hand_leg_and_foot() {
    // Target standing at origin, facing +Z (yaw = 0). Attacker stands in front at z = 2.0 looking -Z.
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let dir = [0.0, 0.0, -1.0];

    assert_eq!(resolve_ray([0.0, 1.70, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Head, Side::Center));
    assert_eq!(resolve_ray([0.0, 1.10, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Torso, Side::Center));
    // +X is the target's left side when facing +Z; -X is the target's right side.
    assert_eq!(resolve_ray([0.30, 1.20, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Arm, Side::Left));
    assert_eq!(resolve_ray([0.30, 0.80, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Hand, Side::Left));
    assert_eq!(resolve_ray([-0.30, 1.20, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Arm, Side::Right));
    assert_eq!(resolve_ray([-0.30, 0.80, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Hand, Side::Right));
    assert_eq!(resolve_ray([0.11, 0.50, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Leg, Side::Left));
    assert_eq!(resolve_ray([0.11, 0.10, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Foot, Side::Left));
    assert_eq!(resolve_ray([-0.11, 0.50, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Leg, Side::Right));
    assert_eq!(resolve_ray([-0.11, 0.10, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Foot, Side::Right));
}

#[test]
fn melee_ray_respects_target_yaw_rotation() {
    // Target faces West (-X, yaw = 90 deg). Its left side (+local X) points South (+Z).
    let tf = target_at([10.0, 64.0, 20.0], 90.0, Pose::Standing);
    // Ray from West (x = 8.0) heading East (+X) aimed at +Z offset 0.30 hits Left Arm.
    let left_arm = resolve_ray([8.0, 65.2, 20.30], [1.0, 0.0, 0.0], MELEE_MAX_REACH, tf);
    assert_eq!(left_arm, HitPart::new(Kind::Arm, Side::Left));
    // Aimed at -Z offset 0.30 hits Right Arm.
    let right_arm = resolve_ray([8.0, 65.2, 19.70], [1.0, 0.0, 0.0], MELEE_MAX_REACH, tf);
    assert_eq!(right_arm, HitPart::new(Kind::Arm, Side::Right));

    // Verify look_dir(yaw, pitch): yaw 0 -> +Z, yaw 90 -> -X, pitch 0 -> horizontal.
    let d0 = look_dir(0.0, 0.0);
    assert!(d0[0].abs() < 1e-6 && d0[1].abs() < 1e-6 && (d0[2] - 1.0).abs() < 1e-6);
    let d90 = look_dir(90.0, 0.0);
    assert!((d90[0] + 1.0).abs() < 1e-6 && d90[1].abs() < 1e-6 && d90[2].abs() < 1e-6);
}

#[test]
fn grazing_ray_snaps_to_nearest_part() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    // Ray passes slightly above the head (y = 2.02) without piercing any box -> snaps to Head.
    let graze_head = resolve_ray([0.0, 2.02, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    assert_eq!(graze_head, HitPart::new(Kind::Head, Side::Center));
    // Ray passes slightly outside the right foot (x = -0.35, y = 0.08) -> snaps to Right Foot.
    let graze_foot = resolve_ray([-0.35, 0.08, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    assert_eq!(graze_foot, HitPart::new(Kind::Foot, Side::Right));
}

#[test]
fn arrow_segment_and_contact_point_map_to_exact_struck_part() {
    let standing = target_at([5.0, 64.0, 5.0], 0.0, Pose::Standing);
    // Arrow flying from z = 7.0 to impact at z = 5.25 at head height -> Head.
    let head = resolve_segment([5.0, 65.65, 7.0], [5.0, 65.65, 5.25], standing);
    assert_eq!(head, HitPart::new(Kind::Head, Side::Center));
    // Arrow hitting left foot from side.
    let foot = resolve_segment([6.0, 64.10, 5.05], [5.25, 64.10, 5.05], standing);
    assert_eq!(foot, HitPart::new(Kind::Foot, Side::Left));
    // Arrow hitting torso.
    let torso = resolve_segment([5.0, 65.10, 7.0], [5.0, 65.10, 5.18], standing);
    assert_eq!(torso, HitPart::new(Kind::Torso, Side::Center));

    // Prone colonist facing +Z: arrow hitting front (+Z = 5.65) strikes Head; back (-Z = 4.20) strikes Foot.
    let prone = target_at([5.0, 64.0, 5.0], 0.0, Pose::Prone);
    assert_eq!(resolve_point([5.0, 64.30, 5.65], prone), HitPart::new(Kind::Head, Side::Center));
    assert_eq!(resolve_point([5.10, 64.15, 4.20], prone), HitPart::new(Kind::Foot, Side::Left));
}

#[test]
fn hitscan_hit_damages_exact_part_and_reduces_only_matching_armor_slot() {
    // Iron helmet only (Slot::Head = (2.0, 0.0); chest/legs/feet bare).
    let mut worn = BTreeMap::new();
    worn.insert(Slot::Head, "minecraft:iron_helmet".to_owned());
    let armour: Armour = body_armour::armour_from_equipment(&worn);
    assert_eq!(armour[0], (2.0, 0.0));
    assert_eq!(armour[1], (0.0, 0.0));

    // Head hit is reduced by the helmet and lands on Head (never another part).
    let mut body_head = Body::new();
    let mut rng = Rng::new(1);
    let head_hit = Hit {
        raw: 6.0,
        fin: 6.0,
        source: "minecraft:player_attack".into(),
        weapon: Some("minecraft:iron_sword".into()),
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Head, Side::Center)),
        from: None,
    };
    let res_head = body_armour::apply_hit(&mut body_head, &mut rng, &head_hit, Some(&armour));
    let head_idx = body_head.find(Kind::Head, Side::Center).unwrap();
    assert_eq!(res_head.blows.len(), 1);
    assert_eq!(res_head.blows[0].part, head_idx);
    let expected_reduced = body_armour::reduce(6.0, (2.0, 0.0));
    assert!((res_head.dealt - expected_reduced).abs() < 1e-4);
    assert!(res_head.dealt < 6.0, "helmet reduces head damage");

    // Torso hit with only a helmet worn is unreduced and lands on Torso.
    let mut body_torso = Body::new();
    let torso_hit = Hit {
        raw: 6.0,
        fin: 6.0,
        source: "minecraft:arrow".into(),
        weapon: None,
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Torso, Side::Center)),
        from: None,
    };
    let res_torso = body_armour::apply_hit(&mut body_torso, &mut rng, &torso_hit, Some(&armour));
    let torso_idx = body_torso.find(Kind::Torso, Side::Center).unwrap();
    assert_eq!(res_torso.blows[0].part, torso_idx);
    assert!((res_torso.dealt - 6.0).abs() < 1e-4, "bare torso takes full damage");

    // Hand hit is never guarded even in full netherite armor.
    let full_netherite: Armour = [(3.0, 3.0), (8.0, 3.0), (6.0, 3.0), (3.0, 3.0)];
    let mut body_hand = Body::new();
    let hand_hit = Hit {
        raw: 4.0,
        fin: 4.0,
        source: "minecraft:player_attack".into(),
        weapon: Some("minecraft:iron_sword".into()),
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Hand, Side::Left)),
        from: None,
    };
    let res_hand = body_armour::apply_hit(&mut body_hand, &mut rng, &hand_hit, Some(&full_netherite));
    let hand_idx = body_hand.find(Kind::Hand, Side::Left).unwrap();
    assert_eq!(res_hand.blows[0].part, hand_idx);
    assert!((res_hand.dealt - 4.0).abs() < 1e-4, "hands have no armor slot");
}

#[test]
fn missing_struck_part_lands_on_nearest_present_ancestor() {
    let mut body = Body::new();
    let left_hand = body.find(Kind::Hand, Side::Left).unwrap();
    let left_arm = body.find(Kind::Arm, Side::Left).unwrap();
    body.force_state(left_hand, State::Missing);

    let mut rng = Rng::new(7);
    let hit = Hit {
        raw: 3.0,
        fin: 3.0,
        source: "minecraft:arrow".into(),
        weapon: None,
        attacker: None,
        part: Some((Kind::Hand, Side::Left)),
        from: None,
    };
    let landed = body_armour::apply_hit(&mut body, &mut rng, &hit, None);
    assert_eq!(landed.blows[0].part, left_arm, "missing hand redirects hit to parent arm");
}

#[test]
fn armour_from_equipment_maps_vanilla_slots_and_toughness() {
    let mut worn = BTreeMap::new();
    worn.insert(Slot::Head, "minecraft:diamond_helmet".to_owned());
    worn.insert(Slot::Chest, "minecraft:iron_chestplate".to_owned());
    worn.insert(Slot::Legs, "minecraft:netherite_leggings".to_owned());
    worn.insert(Slot::Feet, "minecraft:leather_boots".to_owned());
    let a = body_armour::armour_from_equipment(&worn);
    assert_eq!(a, [(3.0, 2.0), (6.0, 0.0), (6.0, 3.0), (1.0, 0.0)]);
}

#[test]
fn local_to_world_round_trips_rotated_target_points() {
    let target = target_at([12.0, 5.0, -3.0], 37.0, Pose::Prone);
    let local = [0.3, 0.4, -0.7];
    let actual = world_to_local(local_to_world(local, target), target);
    for axis in 0..3 {
        assert!((actual[axis] - local[axis]).abs() < 1e-5);
    }
}

/// Eye 1.62 m up, `dist` m in front of a standing target at the origin, turned `yaw_off` degrees off it.
fn melee_from(dist: f64, yaw_off: f32, reach: f64) -> bool {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    melee_ray_possible([0.0, 1.62, dist], look_dir(180.0 + yaw_off, 0.0), reach, tf)
}

#[test]
fn melee_ray_out_of_reach_is_refused_with_latency_slack() {
    assert!(melee_from(2.5, 0.0, 3.0));
    // The head's front face is 0.2 m out, so 3.0 + 0.75 slack reaches 3.95 m.
    assert!(melee_from(3.9, 0.0, 3.0));
    assert!(!melee_from(4.1, 0.0, 3.0));
}

#[test]
fn melee_reach_follows_the_attack_range_and_creative() {
    assert!(!melee_from(5.0, 0.0, 3.0));
    assert!(melee_from(5.0, 0.0, 5.0));
    assert!(!melee_from(2.5, 0.0, 1.0));
}

#[test]
fn melee_ray_outside_the_allowed_angle_is_refused() {
    assert!(melee_from(2.0, 15.0, 3.0), "a near miss inside the tolerance");
    assert!(!melee_from(2.0, 50.0, 3.0));
    assert!(!melee_from(2.0, 180.0, 3.0), "looking away");
}

#[test]
fn melee_ray_with_non_finite_input_is_refused() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let (eye, dir) = ([0.0, 1.62, 2.0], [0.0, 0.0, -1.0]);
    assert!(melee_ray_possible(eye, dir, 3.0, tf));
    for bad in [f64::NAN, f64::INFINITY] {
        assert!(!melee_ray_possible([bad, 1.62, 2.0], dir, 3.0, tf));
        assert!(!melee_ray_possible(eye, [0.0, bad, -1.0], 3.0, tf));
        assert!(!melee_ray_possible(eye, dir, bad, tf));
        assert!(!melee_ray_possible(eye, dir, 3.0, target_at([0.0, bad, 0.0], 0.0, Pose::Standing)));
    }
    assert!(!melee_ray_possible(eye, dir, 3.0, target_at([0.0, 0.0, 0.0], f32::NAN, Pose::Standing)));
    assert!(!melee_ray_possible(eye, [0.0; 3], 3.0, tf));
}

#[test]
fn staged_melee_part_goes_to_the_direct_hit_of_its_attacker() {
    assert!(Struck::Melee(7).matches(7, 7, "minecraft:player_attack"));
    assert!(!Struck::Melee(7).matches(8, 8, "minecraft:player_attack"));
}

#[test]
fn projectile_damage_keeps_its_impact_part_and_takes_no_melee_part() {
    // No range or angle gate on impacts: an arrow from 40 m still resolves the head.
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    assert_eq!(resolve_segment([0.0, 1.70, 40.0], [0.0, 1.70, 0.2], tf), HitPart::new(Kind::Head, Side::Center));
    assert!(Struck::Arrow(30).matches(7, 30, "minecraft:arrow"));
    assert!(!Struck::Melee(7).matches(7, 30, "minecraft:arrow"));
}

#[test]
fn thorns_damage_takes_no_melee_part() {
    assert!(!Struck::Melee(7).matches(7, 7, "minecraft:thorns"));
}

#[test]
fn mob_attack_takes_no_player_melee_part() {
    assert!(!Struck::Melee(7).matches(12, 12, "minecraft:mob_attack"));
}
