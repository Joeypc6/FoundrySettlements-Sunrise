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
    let tag_ids: Vec<&str> = tag["values"]
        .as_array()
        .expect("tag values")
        .iter()
        .map(|v| v.as_str().or_else(|| v.get("id").and_then(Value::as_str)).expect("id"))
        .collect();
    assert!(!tag_ids.is_empty());

    let map = read("data/foundry_settlements/data_maps/entity_type/animal.json");
    let values = map["values"].as_object().expect("animal map values");
    assert!(values.contains_key("#foundry:tameable"), "tag key gives defaults");

    let mut decoded = std::collections::HashMap::new();
    for (k, v) in values {
        let payload = v.get("value").unwrap_or(v);
        let mut errs = Vec::new();
        let def = data::decode_with_log(payload, |e| errs.push(e.to_owned())).unwrap_or_else(|| panic!("{k} failed to decode: {errs:?}"));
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

#[test]
fn sunrise_creatures_entries_are_mod_gated_and_exclude_non_animals() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| -> Value {
        let text = std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
    };

    let tag = read("data/foundry/tags/entity_type/tameable.json");
    let tag_entries = tag["values"].as_array().expect("tag values");
    let mut tag_mod_ids = Vec::new();
    for entry in tag_entries {
        if let Some(id) = entry.as_str() {
            assert!(id.starts_with("minecraft:"), "modded tag entry must be optional: {id}");
        } else {
            let id = entry["id"].as_str().expect("optional tag id");
            assert_eq!(entry["required"].as_bool(), Some(false), "{id} must have required: false");
            tag_mod_ids.push(id.to_owned());
        }
    }
    assert!(tag_mod_ids.iter().any(|id| id == "crocodile:crocodile"));
    assert!(tag_mod_ids.iter().any(|id| id == "scorpions:scorpion"));

    let map = read("data/foundry_settlements/data_maps/entity_type/animal.json");
    let values = map["values"].as_object().expect("animal map values");

    let mut modded = std::collections::HashMap::new();
    for (k, v) in values {
        if k.starts_with('#') || k.starts_with("minecraft:") {
            continue;
        }
        let expected_mod = k.split(':').next().expect("namespaced id");
        let conds = v["neoforge:conditions"].as_array().unwrap_or_else(|| panic!("{k} missing neoforge:conditions"));
        assert!(
            conds.iter().any(|c| c["type"] == "neoforge:mod_loaded" && c["modid"] == expected_mod),
            "{k} must gate on neoforge:mod_loaded for {expected_mod}"
        );
        let inner = v.get("value").unwrap_or_else(|| panic!("{k} missing wrapped value"));
        let def = data::decode(inner).unwrap_or_else(|| panic!("{k} failed to decode"));
        modded.insert(k.as_str(), def);
    }

    for id in &tag_mod_ids {
        assert!(modded.contains_key(id.as_str()), "tagged modded kind {id} missing from animal.json");
    }

    for forbidden in [
        "cyclops:boulder",
        "scorpions:thrown_dagger",
        "magma_golem:magma_glob",
        "gecko:gecko_egg",
        "cyclops:cyclops",
        "magma_golem:magma_golem",
        "storm_spirits:storm_spirit",
        "aether_maw:aether_maw",
        "sporelins:sporelin",
        "living_flowers:living_flower",
        "butterflies:butterfly",
        "butterflies:moth",
        "fireflies:firefly",
        "ladybugs:ladybug",
        "phasmids:leaf_insect",
        "phasmids:stick_insect",
        "dung_beetles:dung_beetle",
        "worms:worm",
    ] {
        assert!(!values.contains_key(forbidden), "{forbidden} must not appear in animal.json");
        assert!(!tag_mod_ids.iter().any(|id| id == forbidden), "{forbidden} must not appear in tameable.json");
    }

    let excluded = read("data/foundry/tags/entity_type/not_animals.json");
    let excluded: Vec<&str> = excluded["values"].as_array().expect("tag values").iter().filter_map(|e| (e["required"] == false).then(|| e["id"].as_str()).flatten()).collect();
    for id in ["cyclops:boulder", "cyclops:cyclops", "magma_golem:magma_golem", "storm_spirits:storm_spirit", "aether_maw:aether_maw", "sporelins:sporelin", "living_flowers:living_flower", "butterflies:butterfly", "worms:worm"] {
        assert!(excluded.contains(&id), "{id} must be in not_animals.json, or the unlisted default takes it");
    }
    assert!(data::NOT_ANIMAL_TAGS.contains(&"foundry:not_animals"));

    // Huntable defaults to chores::GAME, and data-map huntable overrides it.
    assert!(data::is_huntable("minecraft:cow", None));
    assert!(!data::is_huntable("minecraft:wolf", None));
    assert!(data::is_huntable("auk:auk", modded.get("auk:auk")));
    assert!(data::is_huntable("flying_fish:flying_fish", modded.get("flying_fish:flying_fish")));
    assert!(!data::is_huntable("elephant:elephant", modded.get("elephant:elephant")));

    // Hostile data-map flag lets wandering_trader-template threats count as hostile while wild.
    assert!(data::is_hostile(false, modded.get("scorpions:scorpion")));
    assert!(data::is_hostile(false, modded.get("crocodile:crocodile")));
    assert!(data::is_hostile(false, modded.get("jellyfish:jellyfish")));
    assert!(!data::is_hostile(false, modded.get("elephant:elephant")));
    assert!(data::is_hostile(true, None));

    // Own-taming creatures stay out of Foundry taming.
    for own in ["elephant:elephant", "vulture:vulture", "fairies:fairy", "snow_leopard:snow_leopard", "toucan:toucan", "blackbirds:blackbird", "seagulls:seagull", "auk:auk", "gecko:gecko"] {
        let def = &modded[own];
        assert!(!def.tameable(), "{own} has its own taming");
        assert!(!super::super::tame::colonist_may(def, 20), "{own} must not be Foundry-tamed");
        let saved = def.own_taming.as_ref().map(|o| (o.attachment.as_str(), o.key.as_str()));
        assert_eq!(saved, Some(("creature:friend", "Friend")), "{own}: where its mod keeps the owner");
    }

    // Every own-taming row: Foundry taming and the mod's own never apply to the same animal.
    let own_rows: Vec<_> = modded.iter().filter(|(_, def)| def.own_taming.is_some()).collect();
    assert_eq!(own_rows.len(), 10, "the nine befriended kinds and the hatched crocodile");
    for (id, def) in own_rows {
        use super::super::tame::{apply_tame, own_mod_handles, own_tame_due};
        assert!(own_mod_handles(def, Some(5)), "{id}: an animal its mod owns is left to the mod");
        assert_eq!(own_mod_handles(def, None), !def.tameable(), "{id}: an unowned one is Foundry's only if the kind is tameable");
        assert_eq!(def.tameable(), *id == "crocodile:crocodile", "{id}: only wild crocodiles have no taming of their own");
        let mut claimed = super::super::AnimalData::default();
        assert!(own_tame_due(def, Some(&claimed)), "{id}: control, an unowned one can be taken over");
        apply_tame(&mut claimed, super::super::Owner::Colony(1), None, 0, 1.0);
        assert!(!own_tame_due(def, Some(&claimed)), "{id}: a Foundry-tamed one is never taken over");
    }
    assert!(!super::super::tame::own_mod_handles(&modded["scorpions:scorpion"], Some(5)), "no own taming, no pass-through");

    // `/foundry animal info` summary resolves one creature from each role.
    for (kind, needle) in [
        ("elephant:elephant", "herd stable"),
        ("vulture:vulture", "tameable false"),
        ("snow_leopard:snow_leopard", "guards true"),
        ("crocodile:crocodile", "tame_only_when_downed true"),
        ("auk:auk", "huntable true"),
        ("scorpions:scorpion", "hostile true"),
        ("jellyfish:jellyfish", "hostile true"),
        ("flying_fish:flying_fish", "huntable true"),
    ] {
        let line = data::info_summary(kind, &modded[kind]);
        assert!(line.contains(needle), "{kind} info summary `{line}` missing `{needle}`");
    }
}
