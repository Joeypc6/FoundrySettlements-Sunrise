use super::*;

const ROW: &str = r#"{"damage":12,"damage_type":"foundry_settlements:cut","penetration":0.2,"cooldown_ticks":24,"range":2,"accuracy":[]}"#;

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
