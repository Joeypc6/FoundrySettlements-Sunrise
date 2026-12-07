//! VILLAGES: the data files the mod ships.

use mod_foundry_settlements::core::sites;
use std::path::Path;

#[test]
fn the_village_structure_set_is_empty_and_keeps_vanillas_placement() {
    let set: serde_json::Value = serde_json::from_str(include_str!("../data/foundry_settlements/datapacks/no_villages/data/minecraft/worldgen/structure_set/villages.json")).unwrap();
    assert_eq!(
        set,
        serde_json::json!({
            "structures": [],
            "placement": { "type": "minecraft:random_spread", "salt": 10387312, "spacing": 34, "separation": 8 }
        })
    );
}

#[test]
fn the_data_pack_is_for_this_games_format() {
    let meta: serde_json::Value = serde_json::from_str(include_str!("../data/foundry_settlements/datapacks/no_villages/pack.mcmeta")).unwrap();
    assert_eq!((&meta["pack"]["min_format"], &meta["pack"]["max_format"]), (&serde_json::json!(121), &serde_json::json!(121)));
}

#[test]
fn existing_seed_sets_keep_their_indexes_and_settlement_is_index_5() {
    let expected_existing = [
        ("empty_colony", 95, 45, 1_225_566_777),
        ("amazon_camp", 55, 25, 1_223_366_777),
        ("barbarian_camp", 55, 25, 1_223_366_777),
        ("desert_camp", 55, 25, 1_223_366_777),
        ("ship", 55, 25, 1_225_566_777),
    ];
    for (i, &(name, spacing, separation, salt)) in expected_existing.iter().enumerate() {
        let s = &sites::SETS[i];
        assert_eq!((s.name, s.spacing, s.separation, s.salt), (name, spacing, separation, salt), "index {i}");
    }

    let settlement = &sites::SETS[5];
    assert_eq!((settlement.name, settlement.spacing, settlement.separation, settlement.salt), ("settlement", 50, 20, 1_229_911_377));

    let json: serde_json::Value = serde_json::from_str(include_str!("../data/foundry_settlements/worldgen/structure_set/settlement.json")).unwrap();
    let empty: serde_json::Value = serde_json::from_str(include_str!("../data/foundry_settlements/worldgen/structure_set/empty_colony.json")).unwrap();
    assert_eq!(json["structures"], empty["structures"]);

    let p = &json["placement"];
    assert_eq!(p["type"], "minecraft:random_spread");
    assert_eq!(p["spacing"], 50);
    assert_eq!(p["separation"], 20);
    assert_eq!(p["salt"], 1_229_911_377);
    assert_eq!(
        p["sunrise:exclusion_zone"],
        serde_json::json!({
            "other_sets": [
                "foundry_settlements:empty_colony",
                "foundry_settlements:amazon_camp",
                "foundry_settlements:barbarian_camp",
                "foundry_settlements:desert_camp",
                "foundry_settlements:ship"
            ],
            "chunk_count": 6
        })
    );
}

#[test]
fn settlement_owner_matches_empty_colony_for_the_same_roll() {
    let structures = [
        "foundry_settlements:medieval_oak_colony",
        "foundry_settlements:shire_colony",
        "foundry_settlements:incan_colony",
        "foundry_settlements:asian_colony",
    ];
    for &structure in &structures {
        for &percent in &[0, 50, 70, 100] {
            for cx in -20..20 {
                let seed = 0x1234_5678_9abc_def0u64;
                // `roll` XORs `seed` with `set`, so `seed ^ 5` for set 5 gives the exact roll of `seed` for set 0.
                let empty = sites::owner(seed, 0, cx, 7, structure, percent);
                let settlement = sites::owner(seed ^ 5, 5, cx, 7, structure, percent);
                assert_eq!(settlement, empty, "structure={structure} percent={percent} cx={cx}");
            }
        }
    }
    let site = sites::Site::new_seed(0x1234_5678_9abc_def0u64, 5, 1, 2, "foundry_settlements:medieval_oak_colony", 100);
    assert!(site.is_colony());
    assert!((site.population - 0.6 * sites::capacity(true, 0)).abs() < 1e-6);
}

#[test]
fn every_seed_set_has_a_structure_tag_listing_all_its_structures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for set in &sites::SETS {
        let set_path = root.join(format!("data/foundry_settlements/worldgen/structure_set/{}.json", set.name));
        let tag_path = root.join(format!("data/foundry_settlements/tags/worldgen/structure/{}.json", set.name));
        let set_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&set_path).unwrap()).unwrap();
        let tag_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&tag_path).unwrap()).unwrap();
        let members: Vec<&str> = set_json["structures"].as_array().unwrap().iter().map(|s| s["structure"].as_str().unwrap()).collect();
        let tagged: Vec<&str> = tag_json["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert!(!members.is_empty(), "{}", set.name);
        assert_eq!(tagged, members, "{}", set.name);
    }
}
