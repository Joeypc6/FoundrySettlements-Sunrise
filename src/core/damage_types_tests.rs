use super::*;

#[test]
fn shipped_sources_match_existing_classification() {
    let sources = SourceRegistry::shipped();
    for source in [
        "arrow",
        "trident",
        "thrown",
        "spit",
        "mob_projectile",
        "in_fire",
        "on_fire",
        "lava",
        "hot_floor",
        "lightning_bolt",
        "fireball",
        "unattributed_fireball",
        "campfire",
        "explosion",
        "player_explosion",
        "fall",
        "fly_into_wall",
        "falling_block",
        "falling_anvil",
        "cactus",
        "sweet_berry_bush",
        "thorns",
        "stalagmite",
        "cramming",
        "drown",
        "starve",
        "freeze",
        "magic",
        "wither",
        "dragon_breath",
        "indirect_magic",
        "sonic_boom",
        "generic_kill",
        "out_of_world",
        "outside_border",
    ] {
        let id = format!("minecraft:{source}");
        let expected = super::super::body::damage_kind(&id, None, None);
        let actual = sources.resolve(&id, &Registry::shipped()).unwrap();
        assert_eq!(
            match actual {
                HitKind::Profiled(p) => HitKind::Wound(p.injury),
                other => other,
            },
            expected,
            "{id}"
        );
    }
    assert_eq!(
        sources.resolve("minecraft:mob_attack", &Registry::shipped()),
        None
    );
    assert_eq!(sources.resolve("mod:fall", &Registry::shipped()), None);
    assert_eq!(
        sources.resolve("minecraft:unknown", &Registry::shipped()),
        None
    );
    assert!(matches!(
        sources.resolve("minecraft:freeze", &Registry::shipped()),
        Some(HitKind::Profiled(p)) if p.injury == Damage::Frostbite
    ));
}

#[test]
fn source_rules_validate_before_replacing_and_resolve_profiles() {
    let profiles = Registry::shipped();
    let mut sources = SourceRegistry::shipped();
    sources
        .insert_json(
            "other:hit",
            r#"{"profile":"foundry_settlements:cut"}"#,
            &profiles,
        )
        .unwrap();
    assert_eq!(
        sources.resolve("other:hit", &profiles),
        Some(super::super::body::HitKind::Wound(Damage::Cut))
    );
    for row in [
        r#"{"profile":"missing:profile"}"#,
        r#"{"profile":"cut"}"#,
        r#"{"special":"invalid"}"#,
        r#"{"special":"diffuse","profile":"foundry_settlements:cut"}"#,
    ] {
        assert!(sources.insert_json("other:hit", row, &profiles).is_err());
    }
    assert!(sources
        .insert_json("hit", r#"{"special":"instant"}"#, &profiles)
        .is_err());
    assert_eq!(
        sources.resolve("other:hit", &profiles),
        Some(super::super::body::HitKind::Wound(Damage::Cut))
    );
}

#[test]
fn classification_prefers_exact_rules_and_preserves_dependent_fallbacks() {
    let profiles = Registry::shipped();
    let mut sources = SourceRegistry::shipped();
    sources
        .insert_json(
            "other:hit",
            r#"{"profile":"foundry_settlements:cut"}"#,
            &profiles,
        )
        .unwrap();
    sources
        .insert_json(
            "minecraft:mob_attack",
            r#"{"special":"instant"}"#,
            &profiles,
        )
        .unwrap();
    assert_eq!(
        sources.classify("other:hit", None, None, &profiles),
        HitKind::Wound(Damage::Cut)
    );
    assert_eq!(
        sources.classify("other:fall", None, None, &profiles),
        HitKind::Wound(Damage::Blunt)
    );
    assert_eq!(
        sources.classify(
            "minecraft:mob_attack",
            Some("minecraft:iron_sword"),
            None,
            &profiles
        ),
        HitKind::Wound(Damage::Cut)
    );
    assert_eq!(
        sources.classify(
            "minecraft:mob_attack",
            None,
            Some("minecraft:wolf"),
            &profiles
        ),
        HitKind::Wound(Damage::Bite)
    );
    assert_eq!(
        sources.classify("minecraft:drown", None, None, &profiles),
        HitKind::Diffuse
    );
    assert_eq!(
        sources.classify("minecraft:out_of_world", None, None, &profiles),
        HitKind::Instant
    );
}

#[test]
fn shipped_equipment_profiles_use_existing_wounds() {
    let profiles = Registry::shipped();
    for (id, armour, injury) in [
        ("cut", ArmourCategory::Sharp, Damage::Cut),
        ("stab", ArmourCategory::Sharp, Damage::Stab),
        ("bullet", ArmourCategory::Sharp, Damage::Bullet),
        ("blunt", ArmourCategory::Blunt, Damage::Blunt),
        ("burn", ArmourCategory::Heat, Damage::Burn),
        ("bite", ArmourCategory::Sharp, Damage::Bite),
    ] {
        assert_eq!(
            profiles.get(&format!("foundry_settlements:{id}")),
            Some(&Profile {
                armour,
                injury,
                bleed: None,
                pain: None,
                organ_reach: None,
                spread: if id == "blunt" { 0.2 } else { 0.0 },
                destroy: if id == "blunt" { 0.1 } else { 0.0 },
                mechanical: 1.0,
            })
        );
    }
}

#[test]
fn new_namespaced_type_needs_no_rust_id_registration() {
    let mut profiles = Registry::shipped();
    profiles
        .insert_json("other:claw", r#"{"armour":"sharp","injury":"bite"}"#)
        .unwrap();
    assert_eq!(
        profiles.get("other:claw"),
        Some(&Profile {
            armour: ArmourCategory::Sharp,
            injury: Damage::Bite,
            bleed: None,
            pain: None,
            organ_reach: None,
            spread: 0.0,
            destroy: 0.0,
            mechanical: 1.0,
        })
    );
    assert_eq!(profiles.get("claw"), None);
    assert_eq!(profiles.get("foundry_settlements:claw"), None);
}

#[test]
fn profile_multipliers_are_validated_before_replacement() {
    let mut profiles = Registry::shipped();
    let before = *profiles.get("foundry_settlements:cut").unwrap();
    for row in [
        r#"{"armour":"sharp","injury":"cut","bleed":-1}"#,
        r#"{"armour":"sharp","injury":"cut","pain":-1}"#,
        r#"{"armour":"sharp","injury":"cut","organ_reach":1}"#,
        r#"{"armour":"sharp","injury":"cut","spread":-0.1}"#,
        r#"{"armour":"sharp","injury":"cut","spread":0.51}"#,
    ] {
        assert!(profiles
            .insert_json("foundry_settlements:cut", row)
            .is_err());
    }
    assert_eq!(profiles.get("foundry_settlements:cut"), Some(&before));
}

#[test]
fn invalid_rows_do_not_replace_valid_profiles() {
    let mut profiles = Registry::shipped();
    let before = profiles.get("foundry_settlements:cut").cloned();
    assert!(profiles
        .insert_json(
            "foundry_settlements:cut",
            r#"{"armour":"sharp","injury":"unknown"}"#
        )
        .is_err());
    assert!(profiles
        .insert_json("unnamespaced", r#"{"armour":"sharp","injury":"cut"}"#)
        .is_err());
    assert_eq!(profiles.get("foundry_settlements:cut"), before.as_ref());
    assert_eq!(profiles.get("unknown:missing"), None);
}
