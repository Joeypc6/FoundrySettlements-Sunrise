use super::*;
use std::sync::Arc;

const ACACIA_PLANKS: &str = include_str!("fixtures/vanilla_26_3/acacia_planks.json");
const IRON_INGOT_SMELTING: &str =
    include_str!("fixtures/vanilla_26_3/iron_ingot_from_smelting_raw_iron.json");

#[test]
fn offline_vanilla_entries_route_station_and_cooking_fields() {
    let cases = [
        (
            ACACIA_PLANKS,
            "minecraft:acacia_planks",
            "minecraft:crafting",
            "minecraft:crafting_shapeless",
            "minecraft:crafting_table",
        ),
        (
            IRON_INGOT_SMELTING,
            "minecraft:iron_ingot_from_smelting_raw_iron",
            "minecraft:smelting",
            "minecraft:smelting",
            "minecraft:furnace",
        ),
    ];

    for (source, id, kind, serializer, station_id) in cases {
        let value: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            value.get("type").and_then(serde_json::Value::as_str),
            Some(serializer)
        );
        let mut sdk_recipe = mod_api::Recipe::new(id, kind, Arc::new(value.clone()));
        sdk_recipe.cooking_time = value
            .get("cookingtime")
            .and_then(serde_json::Value::as_u64)
            .map(|ticks| ticks as u32);
        let mut diagnostics = Vec::new();
        let extracted = extract(
            &mod_api::testing::FakeHost::new(),
            &sdk_recipe,
            &mut diagnostics,
        );

        assert_eq!(extracted.id, id);
        assert_eq!(extracted.station, Some(BlockId(station_id.into())));
        assert_eq!(
            extracted.time_ticks,
            value.get("cookingtime").and_then(serde_json::Value::as_u64)
        );
    }
}

// The station comes from the serializer fallback in `station`; inputs and outputs stay unclaimed.
#[test]
fn offline_vanilla_serializer_with_wrong_sdk_kind_keeps_station_but_no_inputs_or_outputs() {
    let value: serde_json::Value = serde_json::from_str(IRON_INGOT_SMELTING).unwrap();
    let sdk_recipe = mod_api::Recipe::new(
        "minecraft:iron_ingot_from_smelting_raw_iron",
        "example:custom_cooking",
        Arc::new(value),
    );
    let mut diagnostics = Vec::new();

    let extracted = extract(
        &mod_api::testing::FakeHost::new(),
        &sdk_recipe,
        &mut diagnostics,
    );

    assert_eq!(extracted.station, Some(BlockId("minecraft:furnace".into())));
    assert_eq!(extracted.inputs, None);
    assert_eq!(extracted.outputs, None);
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic
            .reason
            .contains("unavailable as fixed inputs and outputs")
    }));
}
