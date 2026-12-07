//! VILLAGES: the data files the mod ships.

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
