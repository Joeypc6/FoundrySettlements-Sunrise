use super::*;

const ROW: &str = r#"{"damage":12,"damage_type":"foundry_settlements:cut","penetration":0.2,"cooldown_ticks":24,"range":2,"accuracy":[]}"#;

#[test]
fn modded_weapon_type_is_guessed_from_item_tags() {
    for (tag, expected) in [
        ("minecraft:swords", GuessedWeaponType::Cut),
        ("minecraft:axes", GuessedWeaponType::Cut),
        ("minecraft:spears", GuessedWeaponType::Stab),
        ("c:tools/mace", GuessedWeaponType::Blunt),
        ("c:tools/trident", GuessedWeaponType::Stab),
    ] {
        assert_eq!(guess_weapon_type(&[tag]), Some(expected), "{tag}");
    }
    assert_eq!(guess_weapon_type(&[]), None);
    assert_eq!(guess_weapon_type(&["example:unknown"]), None);
}

#[test]
fn non_melee_tool_tags_do_not_guess_weapon_profiles() {
    for tag in ["minecraft:pickaxes", "minecraft:shovels", "minecraft:hoes"] {
        assert_eq!(guess_weapon_type(&[tag]), None, "{tag}");
    }
    for tag in ["minecraft:bows", "minecraft:crossbows", "c:tools/maces", "c:tools/spears"] {
        assert_eq!(guess_weapon_type(&[tag]), None, "{tag}");
    }
}

#[test]
fn modded_weapon_damage_and_penetration_scale_and_the_other_reference_fields_stay() {
    let mut reference = Registry::default();
    reference
        .insert_json("example:reference", ROW, |_| true)
        .unwrap();
    let prof = reference.get("example:reference").unwrap();
    let guessed = fallback_profile(GuessedWeaponType::Cut, 6.0, prof).unwrap();
    assert!((guessed.damage - 23.0).abs() < f64::EPSILON);
    assert_eq!(guessed.damage_type, prof.damage_type);
    assert!((guessed.penetration - 0.2 * 23.0 / 12.0).abs() < 1e-12);
    assert_eq!(guessed.cooldown_ticks, prof.cooldown_ticks);
    assert_eq!(guessed.range, prof.range);
    assert_eq!(guessed.accuracy, prof.accuracy);
    assert!(fallback_profile(GuessedWeaponType::Blunt, 6.0, prof).is_none());
    assert!(fallback_profile(GuessedWeaponType::Cut, f64::NAN, prof).is_none());
}

#[test]
fn fallback_logs_once_per_item_id() {
    let mut logged = FallbackLogOnce::default();
    assert!(logged.should_log("example:sword"));
    assert!(!logged.should_log("example:sword"));
    assert!(logged.should_log("example:axe"));
}

#[test]
fn fallback_uses_current_first_use_inputs_without_caching_native_damage() {
    let mut reference = Registry::default();
    reference
        .insert_json("example:reference", ROW, |_| true)
        .unwrap();
    let profile = reference.get("example:reference").unwrap();
    let first = fallback_profile(GuessedWeaponType::Cut, 4.0, profile).unwrap();
    let next = fallback_profile(GuessedWeaponType::Cut, 7.0, profile).unwrap();
    assert!((first.damage - 4.0 * NATIVE_DAMAGE_SCALE).abs() < f64::EPSILON);
    assert!((next.damage - 7.0 * NATIVE_DAMAGE_SCALE).abs() < f64::EPSILON);
}

#[test]
fn native_fields_are_metadata_and_never_numeric_profiles() {
    let mut registry = Registry::default();
    for field in [
        "damage",
        "penetration",
        "cooldown_ticks",
        "range",
        "accuracy",
    ] {
        let mut row: serde_json::Value = serde_json::from_str(ROW).unwrap();
        row[field] = serde_json::json!("native");
        registry
            .insert_json("other:family", &row.to_string(), |_| true)
            .unwrap();
        registry.bind("other:item", "other:family").unwrap();
        let raw = registry.raw_profile("other:family").unwrap();
        assert_eq!(registry.raw_profile_for_item("other:item"), Some(raw));
        assert!(registry.get("other:family").is_none(), "{field}");
        assert!(registry.for_item("other:item").is_none(), "{field}");
    }
    registry.insert_json("other:family", ROW, |_| true).unwrap();
    assert_eq!(registry.get("other:family").unwrap().damage, 12.0);
    assert_eq!(registry.for_item("other:item").unwrap().damage, 12.0);
    assert_eq!(
        registry.raw_profile("other:family").unwrap().damage,
        NativeOrFixed::Fixed(12.0)
    );
    let all_native = r#"{"damage":"native","damage_type":"foundry_settlements:cut","penetration":"native","cooldown_ticks":"native","range":"native","accuracy":"native"}"#;
    registry
        .insert_json("other:family", all_native, |_| true)
        .unwrap();
    let raw = registry.raw_profile("other:family").unwrap();
    assert_eq!(raw.damage, NativeOrFixed::Native);
    assert_eq!(raw.penetration, NativeOrFixed::Native);
    assert_eq!(raw.cooldown_ticks, NativeOrFixed::Native);
    assert_eq!(raw.range, NativeOrFixed::Native);
    assert_eq!(raw.accuracy, NativeOrFixed::Native);
    assert!(registry.get("other:family").is_none());
    registry
        .insert_bindings_json(r#"[{"item":"other:second","profile":"other:family"}]"#)
        .unwrap();
    assert_eq!(
        registry.raw_profile_for_item("other:second"),
        registry.raw_profile("other:family")
    );
    assert!(registry.for_item("other:second").is_none());
}

#[test]
fn required_fields_accept_only_fixed_values_or_exact_native() {
    let mut registry = Registry::default();
    registry.insert_json("other:family", ROW, |_| true).unwrap();
    for field in [
        "damage",
        "penetration",
        "cooldown_ticks",
        "range",
        "accuracy",
    ] {
        let original: serde_json::Value = serde_json::from_str(ROW).unwrap();
        for invalid in [
            serde_json::json!("Native"),
            serde_json::json!("other"),
            serde_json::Value::Null,
        ] {
            let mut row = original.clone();
            row[field] = invalid;
            assert!(
                registry
                    .insert_json("other:family", &row.to_string(), |_| true)
                    .is_err(),
                "{field}"
            );
        }
        let mut row = original;
        row.as_object_mut().unwrap().remove(field);
        assert!(
            registry
                .insert_json("other:family", &row.to_string(), |_| true)
                .is_err(),
            "{field}"
        );
    }
    assert_eq!(registry.get("other:family").unwrap().damage, 12.0);
    let native = ROW.replace("\"damage\":12", "\"damage\":\"native\"");
    assert!(
        registry
            .insert_json("other:family", &native, |_| false)
            .is_err()
    );
    assert_eq!(registry.get("other:family").unwrap().damage, 12.0);
    let invalid_mixed = ROW
        .replace("\"damage\":12", "\"damage\":\"native\"")
        .replace("\"penetration\":0.2", "\"penetration\":1.1");
    assert!(
        registry
            .insert_json("other:family", &invalid_mixed, |_| true)
            .is_err()
    );
    assert_eq!(registry.get("other:family").unwrap().damage, 12.0);
}

#[test]
fn warmup_is_optional_and_shipped_bows_have_distinct_draw_times() {
    let mut registry = Registry::default();
    registry.insert_json("other:old", ROW, |_| true).unwrap();
    assert_eq!(registry.get("other:old").unwrap().warmup_ticks, None);
    for (name, row, ticks) in [
        (
            "short_bow",
            include_str!("../../data/foundry_settlements/foundry_weapons/short_bow.json"),
            81,
        ),
        (
            "recurve_bow",
            include_str!("../../data/foundry_settlements/foundry_weapons/recurve_bow.json"),
            87,
        ),
        (
            "greatbow",
            include_str!("../../data/foundry_settlements/foundry_weapons/greatbow.json"),
            120,
        ),
    ] {
        let id = format!("foundry_settlements:{name}");
        registry.insert_json(&id, row, |_| true).unwrap();
        assert_eq!(registry.get(&id).unwrap().warmup_ticks, Some(ticks));
    }
    assert!(
        registry
            .insert_json(
                "other:invalid",
                &ROW.replace("\"range\":2", "\"range\":2,\"warmup_ticks\":0"),
                |_| true
            )
            .is_err()
    );
}

#[test]
fn binding_data_uses_exact_ids_and_rejects_invalid_batches() {
    let mut registry = Registry::default();
    registry.insert_json("other:family", ROW, |_| true).unwrap();
    registry
        .insert_bindings_json(r#"[{"item":"other:unusual_weapon","profile":"other:family"}]"#)
        .unwrap();
    assert_eq!(
        registry.for_item("other:unusual_weapon").unwrap().damage,
        12.0
    );
    assert!(registry.for_item("other:unusual_weapon_extra").is_none());
    assert!(registry.insert_bindings_json(r#"[{"item":"other:new","profile":"other:family"},{"item":"other:bad","profile":"other:missing"}]"#).is_err());
    assert!(registry.for_item("other:new").is_none());
    assert!(registry.for_item("other:bad").is_none());
    assert!(
        registry
            .insert_bindings_json(r#"[{"item":"other:unusual_weapon","profile":"other:missing"}]"#)
            .is_err()
    );
    assert_eq!(
        registry.for_item("other:unusual_weapon").unwrap().damage,
        12.0
    );
    assert!(registry.insert_bindings_json(r#"[{"item":"other:new","profile":"other:family"},{"item":"other:new","profile":"other:family"}]"#).is_err());
}

#[test]
fn shipped_rows_parse_against_damage_registry() {
    let damage = crate::core::damage_types::Registry::shipped();
    let mut profiles = Registry::default();
    for (name, row) in [
        (
            "knife",
            include_str!("../../data/foundry_settlements/foundry_weapons/knife.json"),
        ),
        (
            "gladius",
            include_str!("../../data/foundry_settlements/foundry_weapons/gladius.json"),
        ),
        (
            "longsword",
            include_str!("../../data/foundry_settlements/foundry_weapons/longsword.json"),
        ),
        (
            "ikwa",
            include_str!("../../data/foundry_settlements/foundry_weapons/ikwa.json"),
        ),
        (
            "spear",
            include_str!("../../data/foundry_settlements/foundry_weapons/spear.json"),
        ),
        (
            "axe",
            include_str!("../../data/foundry_settlements/foundry_weapons/axe.json"),
        ),
        (
            "breach_axe",
            include_str!("../../data/foundry_settlements/foundry_weapons/breach_axe.json"),
        ),
        (
            "club",
            include_str!("../../data/foundry_settlements/foundry_weapons/club.json"),
        ),
        (
            "mace",
            include_str!("../../data/foundry_settlements/foundry_weapons/mace.json"),
        ),
        (
            "warhammer",
            include_str!("../../data/foundry_settlements/foundry_weapons/warhammer.json"),
        ),
        (
            "short_bow",
            include_str!("../../data/foundry_settlements/foundry_weapons/short_bow.json"),
        ),
        (
            "recurve_bow",
            include_str!("../../data/foundry_settlements/foundry_weapons/recurve_bow.json"),
        ),
        (
            "greatbow",
            include_str!("../../data/foundry_settlements/foundry_weapons/greatbow.json"),
        ),
    ] {
        profiles
            .insert_json(&format!("foundry_settlements:{name}"), row, |id| {
                damage.get(id).is_some()
            })
            .unwrap();
    }
    profiles
        .insert_bindings_json(include_str!(
            "../../data/foundry_settlements/foundry_weapon_bindings/art.json"
        ))
        .unwrap();
    for material in ["steel", "plasteel", "uranium", "jade", "gold"] {
        for family in [
            "knife",
            "gladius",
            "longsword",
            "ikwa",
            "spear",
            "axe",
            "breach_axe",
            "club",
            "mace",
            "warhammer",
        ] {
            assert_eq!(
                profiles.for_item(&format!("foundry_settlements:{material}_{family}")),
                profiles.get(&format!("foundry_settlements:{family}"))
            );
        }
    }
    for family in ["short_bow", "recurve_bow", "greatbow"] {
        assert!(
            profiles
                .for_item(&format!("foundry_settlements:{family}"))
                .is_some()
        );
    }
    assert!(profiles.for_item("minecraft:crossbow").is_none());
}

#[test]
fn arbitrary_ids_bind_explicitly_and_missing_returns_none() {
    let mut registry = Registry::default();
    registry.insert_json("other:family", ROW, |_| true).unwrap();
    registry
        .bind("other:unusual_weapon", "other:family")
        .unwrap();
    assert_eq!(
        registry.for_item("other:unusual_weapon").unwrap().damage,
        12.0
    );
    assert!(registry.for_item("other:family").is_none());
    assert!(registry.for_item("missing:weapon").is_none());
}

#[test]
fn invalid_rows_and_bindings_leave_previous_values_intact() {
    let mut registry = Registry::default();
    registry.insert_json("other:family", ROW, |_| true).unwrap();
    for row in [
        ROW.replace("12", "-1"),
        ROW.replace("0.2", "1.1"),
        ROW.replace("24", "0"),
        ROW.replace("foundry_settlements:cut", "bad"),
        ROW.replace("[]", "[{\"distance\":2,\"chance\":1.1}]"),
        ROW.replace(
            "[]",
            "[{\"distance\":2,\"chance\":0.5},{\"distance\":1,\"chance\":0.5}]",
        ),
    ] {
        assert!(
            registry
                .insert_json("other:family", &row, |_| true)
                .is_err()
        );
    }
    assert!(registry.insert_json("INVALID:id", ROW, |_| true).is_err());
    assert!(
        registry
            .insert_json("other:family", ROW, |_| false)
            .is_err()
    );
    assert!(registry.bind("bad", "other:family").is_err());
    assert!(registry.bind("other:item", "other:missing").is_err());
    assert_eq!(registry.get("other:family").unwrap().damage, 12.0);
}

#[test]
fn entity_bindings_are_separate_from_item_bindings_and_exactly_one_target() {
    let mut registry = Registry::default();
    registry
        .insert_json(
            "other:family",
            &ROW.replace("\"damage\":12", "\"damage\":\"native\""),
            |_| true,
        )
        .unwrap();
    registry.insert_bindings_json(r#"[{"entity":"other:mob","profile":"other:family"},{"item":"other:mob","profile":"other:family"}]"#).unwrap();
    assert!(registry.raw_profile_for_entity("other:mob").is_some());
    assert!(registry.for_entity("other:mob").is_none());
    assert!(registry.raw_profile_for_item("other:mob").is_some());
    assert!(registry.raw_profile_for_entity("other:other").is_none());
    for bad in [
        r#"[{"profile":"other:family"}]"#,
        r#"[{"item":"other:a","entity":"other:a","profile":"other:family"}]"#,
        r#"[{"entity":"Bad","profile":"other:family"}]"#,
        r#"[{"entity":"other:m","profile":"other:missing"}]"#,
        r#"[{"entity":"other:m","profile":"other:family"},{"entity":"other:m","profile":"other:family"}]"#,
    ] {
        assert!(registry.insert_bindings_json(bad).is_err(), "{bad}");
    }
    registry.insert_json("other:fixed", ROW, |_| true).unwrap();
    registry
        .insert_bindings_json(r#"[{"entity":"other:fixed_mob","profile":"other:fixed"}]"#)
        .unwrap();
    assert_eq!(registry.for_entity("other:fixed_mob").unwrap().damage, 12.0);
    let mut bindings = Bindings::default();
    bindings
        .insert_json(r#"[{"entity":"other:mob","profile":"other:family"}]"#)
        .unwrap();
    assert_eq!(
        bindings.profile_for_entity("other:mob"),
        Some("other:family")
    );
    assert!(bindings.profile_for_item("other:mob").is_none());
    assert!(bindings.insert_json(r#"[{"entity":"other:mob"}]"#).is_err());
}

#[test]
fn every_foundry_blade_outside_the_material_set_is_bound() {
    let rows: serde_json::Value = serde_json::from_str(include_str!("../../data/foundry_settlements/foundry_weapon_bindings/scimitar.json")).unwrap();
    for item in ["foundry_settlements:scimitar", "foundry_settlements:chief_sword"] {
        assert!(rows.as_array().unwrap().iter().any(|row| row["item"] == item), "{item}");
    }
}

#[test]
fn the_shipped_weapons_strike_with_the_damage_types_of_the_table() {
    let mut registry = Registry::default();
    for (name, row, first, second) in [
        ("knife", include_str!("../../data/foundry_settlements/foundry_weapons/knife.json"), "stab", Some("cut")),
        ("gladius", include_str!("../../data/foundry_settlements/foundry_weapons/gladius.json"), "cut", Some("stab")),
        ("longsword", include_str!("../../data/foundry_settlements/foundry_weapons/longsword.json"), "cut", Some("stab")),
        ("ikwa", include_str!("../../data/foundry_settlements/foundry_weapons/ikwa.json"), "stab", Some("cut")),
        ("spear", include_str!("../../data/foundry_settlements/foundry_weapons/spear.json"), "stab", None),
        ("axe", include_str!("../../data/foundry_settlements/foundry_weapons/axe.json"), "cut", Some("blunt")),
        ("breach_axe", include_str!("../../data/foundry_settlements/foundry_weapons/breach_axe.json"), "cut", None),
        ("club", include_str!("../../data/foundry_settlements/foundry_weapons/club.json"), "blunt", None),
        ("mace", include_str!("../../data/foundry_settlements/foundry_weapons/mace.json"), "blunt", None),
        ("warhammer", include_str!("../../data/foundry_settlements/foundry_weapons/warhammer.json"), "blunt", None),
    ] {
        let id = format!("foundry_settlements:{name}");
        registry.insert_json(&id, row, |_| true).unwrap();
        let weapon = registry.raw_profile(&id).unwrap();
        let blows: Vec<&str> = (0..6).map(|roll| weapon.blow_type(roll).rsplit(':').next().unwrap()).collect();
        let other = second.unwrap_or(first);
        assert_eq!(blows, [first, first, other, first, first, other], "{name}");
    }
}

#[test]
fn a_weapon_name_holds_the_materials_word_once() {
    let named = |name: &str| ROW.replace("\"penetration\"", &format!("\"names\":{{\"en_us\":\"{name}\"}},\"penetration\""));
    let mut registry = Registry::default();
    registry.insert_json("other:family", &named("%s Halberd"), |_| true).unwrap();
    assert_eq!(registry.raw_profile("other:family").unwrap().names["en_us"], "%s Halberd");
    for bad in ["Halberd", "%s %s"] {
        assert!(registry.insert_json("other:family", &named(bad), |_| true).is_err(), "{bad}");
    }
}

#[test]
fn a_second_damage_type_must_be_a_known_one() {
    let row = ROW.replace("\"penetration\"", "\"second_damage_type\":\"other:pierce\",\"penetration\"");
    let mut registry = Registry::default();
    let refused = registry.insert_json("other:family", &row, |id| id == "foundry_settlements:cut").unwrap_err();
    assert!(refused.contains("other:pierce"), "{refused}");
    registry.insert_json("other:family", &row, |_| true).unwrap();
    assert_eq!(registry.raw_profile("other:family").unwrap().blow_type(2), "other:pierce");
}
