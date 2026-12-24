//! #218: the extra damage types and the chance to destroy or crack a part.

use crate::core::Hit;
use crate::core::body::{
    self, Body, CRACK_HEAL_MULT, Damage, HitKind, Injury, Kind, Rest, Rng, Side, State,
    heal_per_day,
};
use crate::core::body_armour::apply_hit_kind;
use crate::core::damage_types::{ArmourCategory, Registry, SourceRegistry};

fn hit_on(part: (Kind, Side), amount: f32) -> Hit {
    Hit {
        raw: amount,
        fin: amount,
        source: "minecraft:mob_attack".into(),
        weapon: None,
        attacker: None,
        part: Some(part),
        ray: None,
        height: None,
        aim: None,
        from: None,
        struck_as: None,
    }
}

fn profile_kind(registry: &Registry, id: &str) -> HitKind {
    registry.get(id).unwrap().hit_kind()
}

#[test]
fn every_new_type_is_shipped_and_makes_its_own_injury() {
    let profiles = Registry::shipped();
    for (id, injury, armour) in [
        ("scratch", Damage::Scratch, ArmourCategory::Sharp),
        ("frostbite", Damage::Frostbite, ArmourCategory::Heat),
        ("bomb", Damage::Bomb, ArmourCategory::Sharp),
        ("electric", Damage::Electric, ArmourCategory::Heat),
    ] {
        let id = format!("foundry_settlements:{id}");
        assert_eq!(
            profiles.get(&id).map(|p| (p.injury, p.armour)),
            Some((injury, armour)),
            "{id}"
        );
        let mut body = Body::new();
        let torso = body.find(Kind::Torso, Side::Center).unwrap();
        let landed = apply_hit_kind(
            &mut body,
            &mut Rng::new(3),
            &hit_on((Kind::Torso, Side::Center), 2.0),
            None,
            1.0,
            profile_kind(&profiles, &id),
            0.0,
        );
        assert!(landed.dealt > 0.0, "{id}");
        assert!(
            body.parts[torso].injuries.iter().any(|w| w.kind == injury),
            "{id}"
        );
    }
}

#[test]
fn vanilla_blasts_shocks_and_cold_use_the_new_types() {
    let (profiles, sources) = (Registry::shipped(), SourceRegistry::shipped());
    let injury = |source: &str| match sources.classify(source, None, None, &profiles) {
        HitKind::Profiled(p) => Some(p.injury),
        HitKind::Wound(damage) => Some(damage),
        _ => None,
    };
    assert_eq!(injury("minecraft:explosion"), Some(Damage::Bomb));
    assert_eq!(injury("minecraft:player_explosion"), Some(Damage::Bomb));
    assert_eq!(injury("minecraft:lightning_bolt"), Some(Damage::Electric));
    assert_eq!(injury("minecraft:freeze"), Some(Damage::Frostbite));
}

#[test]
fn scratch_bleeds_and_stays_outside_while_cold_and_shock_stay_dry() {
    let body = Body::new();
    let mut rng = Rng::new(11);
    for _ in 0..400 {
        assert!(!body.parts[body.pick(&mut rng, Damage::Scratch)].inside);
    }
    let mut hurt = Body::new();
    let arm = hurt.find(Kind::Arm, Side::Left).unwrap();
    for (damage, bleeds) in [
        (Damage::Scratch, true),
        (Damage::Bomb, true),
        (Damage::Frostbite, false),
        (Damage::Electric, false),
    ] {
        hurt.parts[arm].injuries.clear();
        hurt.hurt(arm, 3.0, damage);
        assert_eq!(hurt.bleed_rate() > 0.0, bleeds, "{damage:?}");
    }
}

#[test]
fn frostbite_bites_only_the_extremities() {
    let body = Body::new();
    let mut rng = Rng::new(7);
    for _ in 0..500 {
        let kind = body.parts[body.pick(&mut rng, Damage::Frostbite)].kind;
        assert!(
            matches!(
                kind,
                Kind::Finger | Kind::Toe | Kind::Hand | Kind::Foot | Kind::Ear | Kind::Nose
            ),
            "{kind:?}"
        );
    }
}

#[test]
fn a_heavy_blast_tears_a_limb_off_and_cracks_what_cannot_come_off() {
    let mut profiles = Registry::shipped();
    profiles
        .insert_json(
            "test:sure",
            r#"{"armour":"sharp","injury":"bomb","destroy":1.0}"#,
        )
        .unwrap();
    let sure = profile_kind(&profiles, "test:sure");

    let mut body = Body::new();
    let hand = body.find(Kind::Hand, Side::Left).unwrap();
    let landed = apply_hit_kind(
        &mut body,
        &mut Rng::new(1),
        &hit_on((Kind::Hand, Side::Left), 4.0),
        None,
        1.0,
        sure,
        0.0,
    );
    assert!(landed.blows[0].destroyed.contains(&hand));
    assert_eq!(body.parts[hand].state, State::Missing);

    let torso = body.find(Kind::Torso, Side::Center).unwrap();
    let landed = apply_hit_kind(
        &mut body,
        &mut Rng::new(1),
        &hit_on((Kind::Torso, Side::Center), 8.0),
        None,
        1.0,
        sure,
        0.0,
    );
    assert!(landed.blows[0].destroyed.is_empty() && landed.death.is_none());
    assert!(body.parts[torso].injuries.iter().any(|w| w.cracked));
}

#[test]
fn a_light_blow_never_destroys_and_a_type_without_the_chance_never_cracks() {
    let mut profiles = Registry::shipped();
    profiles
        .insert_json(
            "test:sure",
            r#"{"armour":"sharp","injury":"bomb","destroy":1.0}"#,
        )
        .unwrap();
    let mut body = Body::new();
    let hand = body.find(Kind::Hand, Side::Right).unwrap();
    apply_hit_kind(
        &mut body,
        &mut Rng::new(1),
        &hit_on((Kind::Hand, Side::Right), 1.0),
        None,
        1.0,
        profile_kind(&profiles, "test:sure"),
        0.0,
    );
    assert_eq!(body.parts[hand].state, State::Natural);
    let torso = body.find(Kind::Torso, Side::Center).unwrap();
    apply_hit_kind(
        &mut body,
        &mut Rng::new(1),
        &hit_on((Kind::Torso, Side::Center), 8.0),
        None,
        1.0,
        profile_kind(&profiles, "foundry_settlements:cut"),
        0.0,
    );
    assert!(body.parts[torso].injuries.iter().all(|w| !w.cracked));
}

#[test]
fn a_cracked_wound_hurts_more_and_heals_slower_and_survives_a_save() {
    let mut whole = Body::new();
    let torso = whole.find(Kind::Torso, Side::Center).unwrap();
    whole.parts[torso]
        .injuries
        .push(Injury::new(Damage::Blunt, 20.0, 0.0));
    let mut cracked = whole.clone();
    cracked.parts[torso].injuries[0].cracked = true;
    assert!(cracked.pain() > whole.pain());
    whole.tick(&mut Rng::new(1), 12.0, Rest::Active);
    cracked.tick(&mut Rng::new(1), 12.0, Rest::Active);
    let healed = heal_per_day(Rest::Active, None) / 2.0;
    assert!((20.0 - whole.parts[torso].injuries[0].hp - healed).abs() < 1e-3);
    assert!((20.0 - cracked.parts[torso].injuries[0].hp - healed * CRACK_HEAL_MULT).abs() < 1e-3);
    let saved = serde_json::to_string(&cracked).unwrap();
    assert_eq!(serde_json::from_str::<Body>(&saved).unwrap(), cracked);
}

#[test]
fn a_wound_saved_before_cracks_loads_whole() {
    let old = serde_json::to_string(&Injury::new(Damage::Blunt, 4.0, 0.0)).unwrap();
    assert!(!old.contains("cracked"));
    assert!(!serde_json::from_str::<body::Injury>(&old).unwrap().cracked);
}

#[test]
fn a_wound_hurts_more_in_the_eye_hand_and_trunk_than_in_a_leg() {
    let pain = |kind: Kind, side: Side| {
        let mut body = Body::new();
        let at = body.find(kind, side).unwrap();
        body.parts[at]
            .injuries
            .push(Injury::new(Damage::Blunt, 5.0, 0.0));
        body.pain()
    };
    let leg = pain(Kind::Leg, Side::Left);
    assert!(pain(Kind::Eye, Side::Left) > pain(Kind::Hand, Side::Left));
    assert!(pain(Kind::Hand, Side::Left) > pain(Kind::Torso, Side::Center));
    assert!(pain(Kind::Torso, Side::Center) > leg);
    assert!((leg - 0.05).abs() < 1e-6);
}

#[test]
fn every_vanilla_weapon_and_tool_has_a_profile() {
    let mut profiles = crate::core::weapon_profiles::Registry::default();
    for (name, json) in [
        (
            "vanilla_melee_cut",
            include_str!(
                "../../../data/foundry_settlements/foundry_weapons/vanilla_melee_cut.json"
            ),
        ),
        (
            "vanilla_melee_stab",
            include_str!(
                "../../../data/foundry_settlements/foundry_weapons/vanilla_melee_stab.json"
            ),
        ),
        (
            "vanilla_melee_blunt",
            include_str!(
                "../../../data/foundry_settlements/foundry_weapons/vanilla_melee_blunt.json"
            ),
        ),
        (
            "vanilla_ranged_stab",
            include_str!(
                "../../../data/foundry_settlements/foundry_weapons/vanilla_ranged_stab.json"
            ),
        ),
    ] {
        profiles
            .insert_json(&format!("foundry_settlements:{name}"), json, |_| true)
            .unwrap();
    }
    profiles
        .insert_bindings_json(include_str!(
            "../../../data/foundry_settlements/foundry_weapon_bindings/vanilla.json"
        ))
        .unwrap();
    let mut items = vec![
        "bow".to_owned(),
        "crossbow".into(),
        "trident".into(),
        "mace".into(),
    ];
    for material in [
        "wooden",
        "stone",
        "copper",
        "iron",
        "golden",
        "diamond",
        "netherite",
    ] {
        for kind in ["sword", "axe", "pickaxe", "shovel", "hoe", "spear"] {
            items.push(format!("{material}_{kind}"));
        }
    }
    for item in items {
        let id = format!("minecraft:{item}");
        assert!(
            profiles.raw_profile_for_item(&id).is_some(),
            "{id} has no weapon profile"
        );
    }
}

#[test]
fn a_blow_report_names_the_part_and_what_the_armour_did() {
    use crate::core::armour_data::{ArmourEntry, ArmourRegistry};
    use crate::core::body_armour::ArmourOutcome;
    use crate::core::operations::part_line;
    use crate::core::surgery::PartRef;
    let helmet = vec![
        ArmourRegistry::shipped()
            .get("minecraft:netherite_helmet")
            .unwrap(),
    ];
    let report = |seed: u64, armour: Option<&Vec<ArmourEntry>>| {
        let mut body = Body::new();
        let hit = hit_on((Kind::Head, Side::Center), 6.0);
        let kind = HitKind::Wound(Damage::Cut);
        let landed = apply_hit_kind(&mut body, &mut Rng::new(seed), &hit, armour, 1.0, kind, 0.0);
        landed.report(&body).unwrap()
    };
    let bare = report(1, None);
    let head = PartRef {
        kind: Kind::Head,
        side: Side::Center,
        index: 0,
    };
    assert_eq!(
        (bare.part, bare.armour),
        (part_line(head), ArmourOutcome::Penetrate)
    );
    assert!(bare.lost > 0.0);
    let guarded: Vec<_> = (0..200).map(|seed| report(seed, Some(&helmet))).collect();
    assert!(guarded.iter().any(|r| r.armour != ArmourOutcome::Penetrate));
    assert!(
        guarded
            .iter()
            .all(|r| (r.armour == ArmourOutcome::Deflect) == (r.lost == 0.0))
    );
}
