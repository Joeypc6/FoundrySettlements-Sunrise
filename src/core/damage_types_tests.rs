use super::*;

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
            Some(&Profile { armour, injury })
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
            injury: Damage::Bite
        })
    );
    assert_eq!(profiles.get("claw"), None);
    assert_eq!(profiles.get("foundry_settlements:claw"), None);
}

#[test]
fn invalid_rows_do_not_replace_valid_profiles() {
    let mut profiles = Registry::shipped();
    let before = profiles.get("foundry_settlements:cut").cloned();
    assert!(
        profiles
            .insert_json(
                "foundry_settlements:cut",
                r#"{"armour":"sharp","injury":"unknown"}"#
            )
            .is_err()
    );
    assert!(
        profiles
            .insert_json("unnamespaced", r#"{"armour":"sharp","injury":"cut"}"#)
            .is_err()
    );
    assert_eq!(profiles.get("foundry_settlements:cut"), before.as_ref());
    assert_eq!(profiles.get("unknown:missing"), None);
}
