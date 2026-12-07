//! S0 data-map decoding, defaults and overlay merge tests (specs/ANIMALS.md 1).

use super::super::data::{self, AnimalDef, DEFAULT_FOOD, ProductType, Trainability};
use super::super::mobrules::{Behaviour, MobRule};
use serde_json::{Value, json};
use std::path::PathBuf;

#[test]
fn defaults_from_an_empty_value() {
    let def = data::decode(&json!({})).expect("empty object decodes");
    assert_eq!(def.wildness(), 0.5);
    assert_eq!(def.min_handling(), 5);
    assert_eq!(def.foods(), vec![DEFAULT_FOOD.to_owned()]);
    assert_eq!(def.trainability(), Trainability::None);
    assert_eq!(def.body_size(), 1.0);
    assert_eq!(def.revenge_tame(), 0.0);
    assert_eq!(def.revenge_harm(), 0.0);
    assert!(!def.pen());
    assert_eq!(def.herd, None);
    assert_eq!(def.nuzzle_hours(), 0);
    assert!(!def.tame_only_when_downed());
    assert!(!def.guards());
    assert!((def.hunger() - 0.36).abs() < 1e-5);
    assert!(!def.grazes());
    assert!(def.products().is_empty());
}

#[test]
fn overlay_merges_field_by_field() {
    let mut base = data::decode(&json!({
        "wildness": 0.0,
        "foods": ["minecraft:wheat"],
        "pen": true,
        "herd": "cowboy",
        "grazes": true,
        "hunger": 0.86
    }))
    .unwrap();
    let patch = data::decode(&json!({ "wildness": 0.6 })).unwrap();
    base.overlay(patch);

    assert_eq!(base.wildness(), 0.6);
    assert_eq!(base.foods(), vec!["minecraft:wheat".to_owned()]);
    assert!(base.pen());
    assert_eq!(base.herd.as_deref(), Some("cowboy"));
    assert!(base.grazes());
    assert!((base.hunger() - 0.86).abs() < 1e-5);

    let patch2 = data::decode(&json!({ "pen": false, "foods": ["minecraft:apple"] })).unwrap();
    base.overlay(patch2);
    assert!(!base.pen());
    assert_eq!(base.foods(), vec!["minecraft:apple".to_owned()]);
    assert_eq!(base.wildness(), 0.6);
    assert_eq!(base.herd.as_deref(), Some("cowboy"));
}

#[test]
fn min_handling_and_derived_defaults() {
    for (w, want) in [(0.0, 0), (0.25, 3), (0.35, 4), (0.5, 5), (0.6, 6), (0.85, 9), (1.0, 10)] {
        let def = AnimalDef { wildness: Some(w), ..Default::default() };
        assert_eq!(def.min_handling(), want, "wildness {w}");
    }
    let explicit = AnimalDef { wildness: Some(0.35), min_handling: Some(3), ..Default::default() };
    assert_eq!(explicit.min_handling(), 3);

    let wild = AnimalDef { wildness: Some(0.8), body_size: Some(2.0), ..Default::default() };
    assert!((wild.revenge_tame() - 0.06).abs() < 1e-5);
    assert!((wild.revenge_harm() - 0.06).abs() < 1e-5);
    assert!((wild.hunger() - 0.72).abs() < 1e-5);
}

#[test]
fn bad_types_are_refused_whole_and_logged() {
    let cases = [
        json!({ "wildness": "high" }),
        json!({ "min_handling": -3 }),
        json!({ "trainability": "expert" }),
        json!({ "pen": "yes" }),
        json!({ "products": "milk" }),
        json!({ "foods": 42 }),
        json!(123),
        json!("bad"),
    ];
    for bad in cases {
        let mut logged = Vec::new();
        let got = data::decode_with_log(&bad, |msg| logged.push(msg.to_owned()));
        assert!(got.is_none(), "bad value must be refused whole: {bad}");
        assert_eq!(logged.len(), 1, "bad value must be logged: {bad}");
        assert!(!logged[0].is_empty());
        assert!(data::decode(&bad).is_none());
    }
}

#[test]
fn every_shipped_row_decodes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| -> Value {
        let text = std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
    };

    let tag = read("data/foundry/tags/entity_type/tameable.json");
    let tag_ids: Vec<&str> = tag["values"].as_array().expect("tag values").iter().map(|v| v.as_str().expect("id")).collect();
    assert!(!tag_ids.is_empty());

    let map = read("data/foundry_settlements/data_maps/entity_type/animal.json");
    let values = map["values"].as_object().expect("animal map values");
    assert!(values.contains_key("#foundry:tameable"), "tag key gives defaults");

    let mut decoded = std::collections::HashMap::new();
    for (k, v) in values {
        let mut errs = Vec::new();
        let def = data::decode_with_log(v, |e| errs.push(e.to_owned())).unwrap_or_else(|| panic!("{k} failed to decode: {errs:?}"));
        assert!(errs.is_empty(), "{k}: {errs:?}");
        decoded.insert(k.as_str(), def);
    }

    for id in &tag_ids {
        assert!(decoded.contains_key(id), "tagged kind {id} has a shipped row");
    }

    // Spot-check shipped farm, creeper and undead rows (never pin spider values: MOBS 0.4 supersedes them).
    let cow = &decoded["minecraft:cow"];
    assert_eq!(cow.wildness(), 0.0);
    assert_eq!(cow.herd.as_deref(), Some("cowboy"));
    assert!(cow.pen() && cow.grazes());
    assert!(cow.products().iter().any(|p| p.kind == ProductType::Interact && p.result == "minecraft:milk_bucket"));

    let sheep = &decoded["minecraft:sheep"];
    assert!(sheep.products().iter().any(|p| p.kind == ProductType::Shear));

    let creeper = &decoded["minecraft:creeper"];
    assert_eq!(creeper.wildness(), 0.6);
    assert!(creeper.products().iter().any(|p| p.result == super::super::volatile_oil::VOLATILE_OIL));

    let zombie = &decoded["minecraft:zombie"];
    assert!(zombie.tame_only_when_downed() && zombie.guards());

    // Mob rules and animal food maps also decode cleanly.
    let mob_rules = read("data/foundry_settlements/data_maps/entity_type/mob_rules.json");
    let rules_map = mob_rules["values"].as_object().expect("mob_rules values");
    for (k, v) in rules_map {
        let rule: MobRule = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("mob_rules {k}: {e}"));
        if k == "minecraft:creeper" {
            assert_eq!(rule.behaviour, Some(Behaviour::Neutral));
        }
    }

    let foods = read("data/foundry_settlements/data_maps/item/animal_food.json");
    let foods_map = foods["values"].as_object().expect("animal_food values");
    assert!(!foods_map.is_empty());
    for (k, v) in foods_map {
        let n: f32 = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("animal_food {k}: {e}"));
        assert!(n > 0.0, "animal_food {k}: {n}");
    }
}
