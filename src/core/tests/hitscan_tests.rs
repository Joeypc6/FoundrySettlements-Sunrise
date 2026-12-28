use super::*;
use crate::core::body::{self, Body, Damage, Death, HitKind, Kind, Rng, Side, State};
use crate::core::body_armour::{self, Armour};
use crate::core::damage_types::{ArmourCategory, Profile};
use crate::core::Hit;
use crate::core::armour_data::{ArmourEntry, ArmourRegistry};
use crate::core::garments::{ArmourRating, Coverage};

fn worn(items: &[&str]) -> Armour {
    let registry = ArmourRegistry::shipped();
    items.iter().map(|id| registry.get(id).unwrap()).collect()
}

fn target_at(pos: [f64; 3], yaw_deg: f32, pose: Pose) -> TargetTransform {
    TargetTransform { pos, yaw_deg, pose }
}

#[test]
fn humanoid_standing_crouching_and_prone_hitboxes_match_poses() {
    let standing = humanoid_boxes(Pose::Standing);
    let crouching = humanoid_boxes(Pose::Crouching);
    let prone = humanoid_boxes(Pose::Prone);
    assert_eq!(standing.len(), 11);
    assert_eq!(crouching.len(), 11);
    assert_eq!(prone.len(), 11);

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
    assert_eq!(resolve_ray([0.0, 1.44, 2.0], dir, MELEE_MAX_REACH, tf), HitPart::new(Kind::Neck, Side::Center));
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
    let neck = resolve_segment([5.0, 65.44, 7.0], [5.0, 65.44, 5.12], standing);
    assert_eq!(neck, HitPart::new(Kind::Neck, Side::Center));
    let crouching = target_at([5.0, 64.0, 5.0], 0.0, Pose::Crouching);
    assert_eq!(resolve_ray([5.0, 65.13, 7.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, crouching), HitPart::new(Kind::Neck, Side::Center));
    // Arrow hitting left foot from side.
    let foot = resolve_segment([6.0, 64.10, 5.05], [5.25, 64.10, 5.05], standing);
    assert_eq!(foot, HitPart::new(Kind::Foot, Side::Left));
    // Arrow hitting torso.
    let torso = resolve_segment([5.0, 65.10, 7.0], [5.0, 65.10, 5.18], standing);
    assert_eq!(torso, HitPart::new(Kind::Torso, Side::Center));

    // Prone colonist facing +Z: arrow hitting front (+Z = 5.65) strikes Head; back (-Z = 4.20) strikes Foot.
    let prone = target_at([5.0, 64.0, 5.0], 0.0, Pose::Prone);
    assert_eq!(resolve_point([5.0, 64.30, 5.65], prone), HitPart::new(Kind::Head, Side::Center));
    assert_eq!(resolve_point([5.0, 64.25, 5.46], prone), HitPart::new(Kind::Neck, Side::Center));
    assert_eq!(resolve_point([5.10, 64.15, 4.20], prone), HitPart::new(Kind::Foot, Side::Left));
}

#[test]
fn hitscan_hit_damages_exact_part_and_reduces_only_matching_armor_slot() {
    // A helmet that always stops the blow; chest, legs and feet bare.
    let armour: Armour = vec![ArmourEntry { rating: ArmourRating { sharp: 2.0, blunt: 2.0, heat: 2.0 }, coverage: Coverage::HEAD }];

    // A head hit is stopped by the helmet.
    let mut body_head = Body::new();
    let mut rng = Rng::new(1);
    let head_hit = Hit {
        raw: 6.0,
        fin: 6.0,
        source: "minecraft:player_attack".into(),
        weapon: Some("minecraft:iron_sword".into()),
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Head, Side::Center)),
        ray: None,
        height: None,
        aim: None,
        from: None,
        struck_as: None,
    };
    let res_head = body_armour::apply_hit(&mut body_head, &mut rng, &head_hit, Some(&armour));
    assert!(res_head.blows.is_empty() && res_head.dealt == 0.0);

    // Torso hit with only a helmet worn is unreduced and lands on Torso.
    let mut body_torso = Body::new();
    let torso_hit = Hit {
        raw: 6.0,
        fin: 6.0,
        source: "minecraft:arrow".into(),
        weapon: None,
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Torso, Side::Center)),
        ray: None,
        height: None,
        aim: None,
        from: None,
        struck_as: None,
    };
    let res_torso = body_armour::apply_hit(&mut body_torso, &mut rng, &torso_hit, Some(&armour));
    let torso_idx = body_torso.find(Kind::Torso, Side::Center).unwrap();
    assert_eq!(res_torso.blows[0].part, torso_idx);
    assert!((res_torso.dealt - 6.0).abs() < 1e-4, "bare torso takes full damage");

    // Hand hit is never guarded even in full netherite armor.
    let full_netherite = worn(&["minecraft:netherite_helmet", "minecraft:netherite_chestplate", "minecraft:netherite_leggings", "minecraft:netherite_boots"]);
    let mut body_hand = Body::new();
    let hand_hit = Hit {
        raw: 4.0,
        fin: 4.0,
        source: "minecraft:player_attack".into(),
        weapon: Some("minecraft:iron_sword".into()),
        attacker: Some("minecraft:player".into()),
        part: Some((Kind::Hand, Side::Left)),
        ray: None,
        height: None,
        aim: None,
        from: None,
        struck_as: None,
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
        ray: None,
        height: None,
        aim: None,
        from: None,
        struck_as: None,
    };
    let landed = body_armour::apply_hit(&mut body, &mut rng, &hit, None);
    assert_eq!(landed.blows[0].part, left_arm, "missing hand redirects hit to parent arm");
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

#[test]
fn old_save_without_neck_migrates_cleanly() {
    let mut legacy = Body::new();
    let neck_idx = legacy.find(Kind::Neck, Side::Center).unwrap();
    assert_eq!(neck_idx, legacy.parts.len() - 1);
    let arm_idx = legacy.find(Kind::Arm, Side::Left).unwrap();
    let finger_idx = legacy.find(Kind::Finger, Side::Left).unwrap();
    legacy.hurt(arm_idx, 5.0, Damage::Cut);
    legacy.force_state(finger_idx, State::Missing);
    let expected_prefix: Vec<_> = legacy.parts[..neck_idx]
        .iter()
        .map(|p| (p.kind, p.side, p.index, p.parent, p.state.clone(), p.injuries.clone()))
        .collect();
    legacy.parts.pop();
    assert!(legacy.find(Kind::Neck, Side::Center).is_none());

    let json = serde_json::to_string(&legacy).unwrap();
    let loaded: Body = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.parts.len(), expected_prefix.len() + 1);
    for (i, expected) in expected_prefix.iter().enumerate() {
        let p = &loaded.parts[i];
        assert_eq!((p.kind, p.side, p.index, p.parent, p.state.clone(), p.injuries.clone()), *expected);
    }
    let migrated_neck = loaded.find(Kind::Neck, Side::Center).unwrap();
    assert_eq!(migrated_neck, loaded.parts.len() - 1);
    assert_eq!(loaded.parts[migrated_neck].parent, loaded.find(Kind::Torso, Side::Center));
    assert_eq!(loaded.parts[migrated_neck].state, State::Natural);
    assert!((loaded.parts[migrated_neck].hp() - Kind::Neck.base_hp()).abs() < 1e-4);

    let roundtrip: Body = serde_json::from_str(&serde_json::to_string(&loaded).unwrap()).unwrap();
    assert_eq!(roundtrip.all(Kind::Neck).len(), 1);
}

#[test]
fn neck_wound_bleeds_heavily_and_severing_kills() {
    let mut neck_body = Body::new();
    let mut arm_body = Body::new();
    let neck = neck_body.find(Kind::Neck, Side::Center).unwrap();
    let arm = arm_body.find(Kind::Arm, Side::Left).unwrap();

    neck_body.hurt(neck, 10.0, Damage::Cut);
    arm_body.hurt(arm, 10.0, Damage::Cut);
    assert!((neck_body.bleed_rate() - arm_body.bleed_rate() * 3.5).abs() < 1e-6);
    assert!(!neck_body.is_dead());

    let blow = neck_body.hurt(neck, 20.0, Damage::Cut);
    assert_eq!(blow.death, Some(Death::Neck));
    assert_eq!(neck_body.death(), Some(Death::Neck));
    assert!(neck_body.is_dead());
    assert_eq!(Death::Neck.line().to_english(), "a severed neck");

    neck_body.force_state(neck, State::Missing);
    assert_eq!(neck_body.death(), Some(Death::Neck));
    neck_body.revive();
    assert_eq!(neck_body.parts[neck].state, State::Natural);
    assert_eq!(neck_body.death(), None);
}

fn ray_hit(source: &str, weapon: Option<&str>, raw: f32, ray: HitRay) -> Hit {
    Hit {
        raw,
        fin: raw,
        source: source.into(),
        weapon: weapon.map(str::to_owned),
        attacker: Some("minecraft:player".into()),
        part: Some((ray.part.kind, ray.part.side)),
        ray: Some(ray),
        height: None,
        aim: None,
        from: None,
        struck_as: None,
    }
}

#[test]
fn penetration_depth_scales_with_damage_type_remaining_damage_and_angle() {
    let bullet = body::penetration_depth(Damage::Bullet, 6.0, 1.0);
    let stab = body::penetration_depth(Damage::Stab, 6.0, 1.0);
    let cut = body::penetration_depth(Damage::Cut, 6.0, 1.0);
    let bite = body::penetration_depth(Damage::Bite, 6.0, 1.0);
    let blunt = body::penetration_depth(Damage::Blunt, 6.0, 1.0);
    let burn = body::penetration_depth(Damage::Burn, 20.0, 1.0);
    assert!(bullet > stab && stab > cut && cut > bite && bite > blunt && blunt > 0.0);
    assert_eq!(burn, 0.0);

    let weak = body::penetration_depth(Damage::Stab, 2.0, 1.0);
    assert!(stab > weak && weak > 0.0);
    let angled = body::penetration_depth(Damage::Stab, 6.0, 0.5);
    assert!((angled - stab * 0.5).abs() < 1e-5);
    assert_eq!(body::penetration_depth(Damage::Stab, 6.0, 0.0), 0.0);
    assert_eq!(body::penetration_depth(Damage::Stab, 0.0, 1.0), 0.0);
    assert_eq!(body::penetration_depth(Damage::Stab, f32::NAN, 1.0), 0.0);
}

#[test]
fn pierce_reaches_inner_organs_by_depth_while_burn_stays_surface() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let cases = [
        ([0.03, 1.20, 2.0], [0.0, 0.0, -1.0], Kind::Heart, Side::Center),
        ([0.12, 1.25, 2.0], [0.0, 0.0, -1.0], Kind::Lung, Side::Left),
        ([-0.12, 1.25, 2.0], [0.0, 0.0, -1.0], Kind::Lung, Side::Right),
        ([-0.09, 1.02, 2.0], [0.0, 0.0, -1.0], Kind::Liver, Side::Center),
        ([0.09, 1.00, 2.0], [0.0, 0.0, -1.0], Kind::Stomach, Side::Center),
        ([0.0, 1.10, -2.0], [0.0, 0.0, 1.0], Kind::Spine, Side::Center),
        ([0.10, 0.94, -2.0], [0.0, 0.0, 1.0], Kind::Kidney, Side::Left),
        ([0.0, 1.72, 2.0], [0.0, 0.0, -1.0], Kind::Brain, Side::Center),
    ];
    for (origin, dir, expected_kind, expected_side) in cases {
        let mut body = Body::new();
        let mut rng = Rng::new(3);
        let ray = resolve_ray_hit(origin, dir, MELEE_MAX_REACH, tf);
        let hit = ray_hit("minecraft:arrow", None, 6.0, ray);
        let res = body_armour::apply_hit(&mut body, &mut rng, &hit, None);
        let expected = body.find(expected_kind, expected_side).unwrap();
        assert_eq!(res.blows[0].part, expected, "expected {expected_kind:?} ({expected_side:?})");
    }

    let heart_ray = resolve_ray_hit([0.03, 1.20, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    let mut burn_body = Body::new();
    let burn_hit = ray_hit("minecraft:on_fire", None, 20.0, heart_ray);
    let burn_res = body_armour::apply_hit(&mut burn_body, &mut Rng::new(3), &burn_hit, None);
    assert_eq!(burn_res.blows[0].part, burn_body.find(Kind::Torso, Side::Center).unwrap());

    let mut weak_body = Body::new();
    let weak_hit = ray_hit("minecraft:arrow", None, 2.0, heart_ray);
    let weak_res = body_armour::apply_hit(&mut weak_body, &mut Rng::new(3), &weak_hit, None);
    assert_eq!(weak_res.blows[0].part, weak_body.find(Kind::Torso, Side::Center).unwrap());

    let oblique_ray = resolve_ray_hit([0.03, 0.8184, 0.26], [0.0, 0.953939, -0.3], MELEE_MAX_REACH, tf);
    assert_eq!(oblique_ray.part, HitPart::new(Kind::Torso, Side::Center));
    assert!(oblique_ray.cos_angle < 0.35);
    let mut oblique_body = Body::new();
    let oblique_hit = ray_hit("minecraft:arrow", None, 6.0, oblique_ray);
    let oblique_res = body_armour::apply_hit(&mut oblique_body, &mut Rng::new(3), &oblique_hit, None);
    assert_eq!(oblique_res.blows[0].part, oblique_body.find(Kind::Torso, Side::Center).unwrap());
}

#[test]
fn armour_reducing_remaining_damage_stops_shallow_organ_penetration() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let ray = resolve_ray_hit([0.03, 1.20, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    let hit = ray_hit("minecraft:arrow", None, 3.2, ray);

    let mut bare = Body::new();
    let bare_res = body_armour::apply_hit(&mut bare, &mut Rng::new(1), &hit, None);
    assert_eq!(bare_res.blows[0].part, bare.find(Kind::Heart, Side::Center).unwrap());

    // A rating that halves seed 1's roll: the arrow arrives blunt and too weak to reach the heart.
    let rating = Rng::new(1).f32() * 1.5;
    let armour = vec![ArmourEntry { rating: ArmourRating { sharp: rating, blunt: 0.0, heat: 0.0 }, coverage: Coverage::TORSO }];
    let mut armoured = Body::new();
    let armoured_res = body_armour::apply_hit(&mut armoured, &mut Rng::new(1), &hit, Some(&armour));
    assert_eq!(armoured_res.blows[0].part, armoured.find(Kind::Torso, Side::Center).unwrap());
}

#[test]
fn organ_reach_false_missing_organ_prone_pose_and_save_compatibility() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let heart_ray = resolve_ray_hit([0.03, 1.20, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    let hit = ray_hit("minecraft:arrow", None, 6.0, heart_ray);
    let no_organ = HitKind::Profiled(Profile {
        armour: ArmourCategory::Sharp,
        injury: Damage::Stab,
        bleed: None,
        pain: None,
        organ_reach: Some(false),
        spread: 0.0,
        destroy: 0.0,
        mechanical: 1.0,
    });
    let mut blocked = Body::new();
    let blocked_res = body_armour::apply_hit_kind(&mut blocked, &mut Rng::new(2), &hit, None, 1.0, no_organ, 0.0);
    assert_eq!(blocked_res.blows[0].part, blocked.find(Kind::Torso, Side::Center).unwrap());

    let rear_ray = resolve_ray_hit([0.10, 0.94, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf);
    let rear_hit = ray_hit("minecraft:arrow", None, 6.0, rear_ray);
    let mut with_kidney = Body::new();
    let first_res = body_armour::apply_hit(&mut with_kidney, &mut Rng::new(2), &rear_hit, None);
    let left_kidney = with_kidney.find(Kind::Kidney, Side::Left).unwrap();
    assert_eq!(first_res.blows[0].part, left_kidney);

    let mut no_kidney = Body::new();
    no_kidney.force_state(left_kidney, State::Missing);
    let second_res = body_armour::apply_hit(&mut no_kidney, &mut Rng::new(2), &rear_hit, None);
    assert_eq!(second_res.blows[0].part, no_kidney.find(Kind::Stomach, Side::Center).unwrap());

    let prone = target_at([0.0, 0.0, 0.0], 0.0, Pose::Prone);
    let prone_ray = resolve_segment_hit([0.0, 2.0, 0.12], [0.0, 0.40, 0.12], prone);
    assert_eq!(prone_ray.part, HitPart::new(Kind::Torso, Side::Center));
    let mut prone_body = Body::new();
    let prone_hit = ray_hit("minecraft:arrow", None, 6.0, prone_ray);
    let prone_res = body_armour::apply_hit(&mut prone_body, &mut Rng::new(2), &prone_hit, None);
    assert_eq!(prone_res.blows[0].part, prone_body.find(Kind::Spine, Side::Center).unwrap());

    let saved = serde_json::to_string(&prone_body).unwrap();
    let loaded: Body = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, prone_body);
}

#[test]
fn animal_box_tables_match_shipped_body_plans() {
    use crate::core::health::{BIRD, FISH, FOLDER, GOLEM, HUMANOID, HealthData, INSECT, QUADRUPED, SLIME, UNDEAD_HUMANOID};
    use std::path::PathBuf;

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements").join(FOLDER).join("body");
    let mut raw = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("body folder") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "json") {
            let stem = path.file_stem().expect("stem").to_string_lossy().into_owned();
            raw.push((format!("body/{stem}"), std::fs::read_to_string(&path).expect("read")));
        }
    }
    let (data, problems) = HealthData::load(raw.iter().map(|(p, t)| ("foundry_settlements", p.as_str(), t.as_str())));
    assert!(problems.is_empty(), "{problems:?}");

    assert_eq!(AnimalShape::for_plan(QUADRUPED, 0.9, 1.4), AnimalShape::Quadruped);
    assert_eq!(AnimalShape::for_plan(QUADRUPED, 0.6, 0.85), AnimalShape::Quadruped);
    assert_eq!(AnimalShape::for_plan(QUADRUPED, 1.4, 1.6), AnimalShape::Quadruped);
    assert_eq!(AnimalShape::for_plan(QUADRUPED, 0.9, 1.87), AnimalShape::Tall);
    assert_eq!(AnimalShape::for_plan(QUADRUPED, 1.7, 2.375), AnimalShape::Tall);
    assert_eq!(AnimalShape::for_plan(QUADRUPED, 0.6, 1.7), AnimalShape::Tall);
    assert_eq!(AnimalShape::for_plan(BIRD, 0.4, 0.7), AnimalShape::Bird);
    assert_eq!(AnimalShape::for_plan(HUMANOID, 0.6, 1.95), AnimalShape::TallHumanoid);
    assert_eq!(AnimalShape::for_plan(UNDEAD_HUMANOID, 0.6, 1.95), AnimalShape::TallHumanoid);
    assert_eq!(AnimalShape::for_plan(GOLEM, 1.4, 2.7), AnimalShape::TallHumanoid);
    assert_eq!(AnimalShape::for_plan(INSECT, 1.4, 0.9), AnimalShape::Insect);
    assert_eq!(AnimalShape::for_plan(FISH, 0.5, 0.3), AnimalShape::Fish);
    assert_eq!(AnimalShape::for_plan(SLIME, 0.52, 0.52), AnimalShape::Slime);

    let pairs = [
        (AnimalShape::Quadruped, QUADRUPED),
        (AnimalShape::Tall, QUADRUPED),
        (AnimalShape::Bird, BIRD),
        (AnimalShape::TallHumanoid, HUMANOID),
        (AnimalShape::TallHumanoid, UNDEAD_HUMANOID),
        (AnimalShape::TallHumanoid, GOLEM),
        (AnimalShape::Insect, INSECT),
        (AnimalShape::Fish, FISH),
        (AnimalShape::Slime, SLIME),
    ];
    for (shape, plan_id) in pairs {
        let plan = data.plan(plan_id).unwrap_or_else(|| panic!("missing plan {plan_id}"));
        for pose in [Pose::Standing, Pose::Crouching, Pose::Prone] {
            let boxes = animal_boxes(shape, pose);
            assert!(!boxes.is_empty(), "{shape:?} {pose:?}");
            for b in boxes {
                for axis in 0..3 {
                    assert!(b.min[axis] < b.max[axis], "{shape:?} {pose:?} {} axis {axis}", b.part);
                }
                let p = plan.part(b.part).unwrap_or_else(|| panic!("{shape:?} part {} not in {plan_id}", b.part));
                assert!(!p.inside, "{shape:?} part {} must be outer in {plan_id}", b.part);
            }
        }
    }

    for shape in [AnimalShape::Quadruped, AnimalShape::Bird, AnimalShape::Tall] {
        let max_y = animal_boxes(shape, Pose::Prone).iter().map(|b| b.max[1]).fold(0.0_f32, f32::max);
        assert!(max_y <= 0.50, "{shape:?} prone max_y {max_y} exceeds 0.50 m");
    }
}

#[test]
fn animal_melee_ray_hits_exact_part_on_quadruped_bird_and_tall() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let from_front = [0.0, 0.0, -1.0];
    let cow = Some([0.9, 1.4]);
    assert_eq!(resolve_animal_ray([0.0, 1.15, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "head");
    assert_eq!(resolve_animal_ray([0.0, 0.85, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "torso");
    assert_eq!(resolve_animal_ray([0.22, 0.32, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "front_left_leg");
    assert_eq!(resolve_animal_ray([0.22, 0.07, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "front_left_foot");
    assert_eq!(resolve_animal_ray([-0.22, 0.32, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "front_right_leg");
    assert_eq!(resolve_animal_ray([0.22, 0.32, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "rear_left_leg");
    assert_eq!(resolve_animal_ray([-0.22, 0.32, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf, AnimalShape::Quadruped, cow), "rear_right_leg");

    // Rotated quadruped facing West (-X, yaw = 90 deg): its left side points South (+Z).
    let west = target_at([10.0, 64.0, 20.0], 90.0, Pose::Standing);
    assert_eq!(
        resolve_animal_ray([8.0, 64.32, 20.22], [1.0, 0.0, 0.0], MELEE_MAX_REACH, west, AnimalShape::Quadruped, cow),
        "front_left_leg"
    );
    assert_eq!(
        resolve_animal_ray([8.0, 64.32, 19.78], [1.0, 0.0, 0.0], MELEE_MAX_REACH, west, AnimalShape::Quadruped, cow),
        "front_right_leg"
    );

    // Baby cow (half size) places head around y = 0.58 instead of y = 1.15.
    let baby_cow = Some([0.45, 0.7]);
    assert_eq!(resolve_animal_ray([0.0, 0.58, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Quadruped, baby_cow), "head");

    let chicken = Some([0.4, 0.7]);
    assert_eq!(resolve_animal_ray([0.0, 0.53, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Bird, chicken), "beak");
    assert_eq!(resolve_animal_ray([0.0, 0.65, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Bird, chicken), "head");
    assert_eq!(resolve_animal_ray([0.0, 0.35, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf, AnimalShape::Bird, chicken), "tail");
    assert_eq!(resolve_animal_ray([0.08, 0.13, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Bird, chicken), "left_leg");
    assert_eq!(resolve_animal_ray([-0.08, 0.03, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Bird, chicken), "right_foot");

    let llama = Some([0.9, 1.9]);
    assert_eq!(resolve_animal_ray([0.0, 1.70, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Tall, llama), "head");
    assert_eq!(resolve_animal_ray([0.0, 1.30, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Tall, llama), "neck");
    assert_eq!(resolve_animal_ray([0.0, 0.95, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf, AnimalShape::Tall, llama), "torso");
    assert_eq!(resolve_animal_ray([0.22, 0.45, 2.0], from_front, MELEE_MAX_REACH, tf, AnimalShape::Tall, llama), "front_left_leg");
}

#[test]
fn animal_arrow_segment_and_prone_hit_exact_part() {
    let standing = target_at([5.0, 64.0, 5.0], 0.0, Pose::Standing);
    let cow = Some([0.9, 1.4]);
    assert_eq!(resolve_animal_segment([5.0, 65.15, 7.0], [5.0, 65.15, 5.85], standing, AnimalShape::Quadruped, cow), "head");
    assert_eq!(resolve_animal_segment([4.78, 64.30, 3.0], [4.78, 64.30, 4.45], standing, AnimalShape::Quadruped, cow), "rear_right_leg");

    let chicken = Some([0.4, 0.7]);
    assert_eq!(resolve_animal_segment([5.0, 64.35, 3.5], [5.0, 64.35, 4.65], standing, AnimalShape::Bird, chicken), "tail");

    let llama = Some([0.9, 1.9]);
    assert_eq!(resolve_animal_segment([5.0, 65.30, 7.0], [5.0, 65.30, 5.45], standing, AnimalShape::Tall, llama), "neck");

    let prone = target_at([5.0, 64.0, 5.0], 0.0, Pose::Prone);
    let downed_cow = Some([0.9, 0.5]);
    assert_eq!(resolve_animal_point([5.0, 64.25, 5.65], prone, AnimalShape::Quadruped, downed_cow), "head");
    assert_eq!(resolve_animal_point([5.48, 64.15, 5.15], prone, AnimalShape::Quadruped, downed_cow), "front_left_leg");
    assert_eq!(resolve_animal_point([5.0, 64.25, 4.80], prone, AnimalShape::Quadruped, downed_cow), "torso");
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
fn animal_melee_ray_out_of_reach_or_angle_is_refused() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let from = |dist: f64, yaw_off: f32| {
        let dir = look_dir(180.0 + yaw_off, 0.0);
        melee_animal_ray_possible([0.0, 0.9, dist], dir, 3.0, tf, AnimalShape::Quadruped, Some([0.9, 1.4]))
    };
    assert!(from(2.5, 0.0));
    assert!(!from(7.0, 0.0), "out of reach");
    assert!(!from(2.5, 90.0), "off angle");
    assert!(!from(2.5, 180.0), "looking away");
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

fn vital_share(skill: u32, armour: Option<&Armour>) -> f32 {
    let body = Body::new();
    let mut rng = Rng::new(425);
    let vital = (0..2000)
        .filter(|_| {
            let (kind, side) = body_armour::aim_part(&body, &mut rng, skill, Damage::Cut, Some(false), armour, None).unwrap();
            assert!(body.find(kind, side).is_some());
            matches!(kind, Kind::Head | Kind::Neck)
        })
        .count();
    vital as f32 / 2000.0
}

#[test]
fn npc_aim_skill_shifts_hits_from_limbs_to_vitals() {
    assert!(vital_share(1, None) < 0.08);
    assert!(vital_share(10, None) > 0.4);
}

#[test]
fn skilled_npc_aim_seeks_the_unarmoured_head() {
    let helmet = worn(&["minecraft:iron_helmet"]);
    let chest = worn(&["minecraft:diamond_chestplate", "minecraft:diamond_leggings", "minecraft:diamond_boots"]);
    assert!(vital_share(10, Some(&chest)) > vital_share(10, Some(&helmet)) + 0.1);
}

#[test]
fn npc_aim_never_overrides_a_contact_point_or_a_player() {
    let body = Body::new();
    let mut rng = Rng::new(425);
    let mut hit = Hit { raw: 4.0, fin: 4.0, source: "minecraft:mob_attack".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
    let cut = HitKind::Wound(Damage::Cut);
    assert_eq!(body_armour::aimed(&body, &mut rng, &hit, cut, None), None);
    hit.aim = Some(body_armour::npc_aim("foundry_settlements:chiefpirate"));
    assert!(body_armour::aimed(&body, &mut rng, &hit, cut, None).unwrap().part.is_some());
    hit.part = Some((Kind::Leg, Side::Left));
    assert_eq!(body_armour::aimed(&body, &mut rng, &hit, cut, None), None);
    assert!(body_armour::npc_aim("foundry_settlements:barbarian") > body_armour::npc_aim("minecraft:zombie"));
}

#[test]
fn a_direct_head_hit_reaches_eyes_nose_jaw_and_ears() {
    let tf = target_at([0.0, 0.0, 0.0], 0.0, Pose::Standing);
    let cases = [
        ([0.09, 1.76, 2.0], [0.0, 0.0, -1.0], Kind::Eye, Side::Left),
        ([-0.09, 1.76, 2.0], [0.0, 0.0, -1.0], Kind::Eye, Side::Right),
        ([0.0, 1.66, 2.0], [0.0, 0.0, -1.0], Kind::Nose, Side::Center),
        ([0.0, 1.55, 2.0], [0.0, 0.0, -1.0], Kind::Jaw, Side::Center),
        ([2.0, 1.70, 0.0], [-1.0, 0.0, 0.0], Kind::Ear, Side::Left),
        ([-2.0, 1.70, 0.0], [1.0, 0.0, 0.0], Kind::Ear, Side::Right),
    ];
    for (origin, dir, kind, side) in cases {
        let ray = resolve_ray_hit(origin, dir, MELEE_MAX_REACH, tf);
        assert_eq!(ray.part, HitPart::new(Kind::Head, Side::Center));
        assert_eq!(surface_part(&ray), Some(HitPart::new(kind, side)));
        let mut body = Body::new();
        let hit = ray_hit("minecraft:player_attack", Some("minecraft:stick"), 1.0, ray);
        let res = body_armour::apply_hit(&mut body, &mut Rng::new(3), &hit, None);
        let part = body.find(kind, side).unwrap();
        assert_eq!(res.blows[0].part, part, "{kind:?} {side:?}");
        assert_eq!(res.struck, Some(part));
    }
    let forehead = resolve_ray_hit([0.0, 1.85, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    assert_eq!(surface_part(&forehead), None);
    let from_behind = resolve_ray_hit([0.09, 1.76, -2.0], [0.0, 0.0, 1.0], MELEE_MAX_REACH, tf);
    assert_eq!(surface_part(&from_behind), None);
    let mut body = Body::new();
    let lost = body.find(Kind::Eye, Side::Left).unwrap();
    body.force_state(lost, State::Missing);
    let eye = resolve_ray_hit([0.09, 1.76, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, tf);
    let res = body_armour::apply_hit(&mut body, &mut Rng::new(3), &ray_hit("minecraft:player_attack", Some("minecraft:stick"), 1.0, eye), None);
    assert_eq!(res.blows[0].part, body.find(Kind::Head, Side::Center).unwrap());
}

#[test]
fn a_lost_limb_has_no_box_and_a_fitted_one_keeps_it() {
    let mut body = Body::new();
    assert!(lost_parts(&body).is_empty());
    let leg = body.find(Kind::Leg, Side::Left).unwrap();
    let foot = body.find(Kind::Foot, Side::Left).unwrap();
    body.parts[leg].state = State::Missing;
    body.parts[foot].state = State::Missing;
    let lost = lost_parts(&body);
    assert!(lost.contains(&(Kind::Leg, Side::Left)) && lost.contains(&(Kind::Foot, Side::Left)));
    assert_eq!(lost.len(), 2);
    body.parts[leg].state = State::Fitted { item: "foundry_settlements:peg_leg".into(), efficiency: 0.6 };
    assert!(lost_parts(&body).is_empty(), "the peg stands where the leg and foot were");
}

#[test]
fn a_blow_at_a_body_on_its_back_finds_the_side_that_is_drawn_there() {
    // Head forward (+Z), seen from above: its left arm lies at -X and its hand beside the hips.
    let target = target_at([0.0, 0.0, 0.0], 0.0, Pose::Supine);
    let from_above = |x: f64, z: f64| resolve_ray([x, 2.0, z], [0.0, -1.0, 0.0], 3.0, target);
    for (x, side) in [(-0.3, Side::Left), (0.3, Side::Right)] {
        assert_eq!(from_above(x, 0.3), HitPart::new(Kind::Arm, side));
        assert_eq!(from_above(x, -0.05), HitPart::new(Kind::Hand, side));
    }
    for (x, side) in [(-0.11, Side::Left), (0.11, Side::Right)] {
        assert_eq!(from_above(x, -0.4), HitPart::new(Kind::Leg, side));
        assert_eq!(from_above(x, -0.75), HitPart::new(Kind::Foot, side));
    }
    assert_eq!(from_above(0.0, 0.2), HitPart::new(Kind::Torso, Side::Center));
    // Its face looks up: the left eye is at -X too, and the heart lies inside the chest on the left.
    let ray = resolve_ray_hit([-0.09, 2.0, 0.91], [0.0, -1.0, 0.0], 3.0, target);
    assert_eq!(surface_part(&ray), Some(HitPart::new(Kind::Eye, Side::Left)));
    let heart = inner_organ_boxes(Pose::Supine, HitPart::new(Kind::Torso, Side::Center)).into_iter().find(|b| b.kind == Kind::Heart).unwrap();
    assert!(heart.min[0] < 0.0 && heart.max[0] < 0.1, "{heart:?}");
    let chest = humanoid_boxes(Pose::Supine).iter().find(|b| b.kind == Kind::Torso).unwrap();
    assert!((0..3).all(|i| heart.min[i] >= chest.min[i] - 1e-5 && heart.max[i] <= chest.max[i] + 1e-5));
}
