//! Data-driven unit and fixture tests for #232 Foundry ores, materials, yield scaling, tool tiers,
//! worldgen, datapack overrides, lang, and recipes.

use super::filth_sources;
use super::fire_materials;
use super::jobs;
use super::ores::{self, OreRegistry, ToolTier};
use super::research_effects::{self, DropKind};
use super::rules::Rules;
use super::traders;
use std::path::PathBuf;

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn read_json(rel: &str) -> serde_json::Value {
    let path = repo_path(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid json {}: {e}", path.display()))
}

#[test]
fn drop_count_is_40_for_players_and_scales_by_mining_skill_and_difficulty() {
    let reg = OreRegistry::shipped();
    let mut from_dir = OreRegistry::new();
    let count = from_dir.load_dir(&repo_path("data/foundry_settlements/foundry_ores")).unwrap();
    assert_eq!(count, reg.rows().count(), "shipped bundle matches foundry_ores/ dir");
    assert!(reg.rows().count() >= 5, "shipped ore rows loaded from data/foundry_settlements/foundry_ores/");
    for b in reg.blocks() {
        assert_eq!(b.base_yield, 40);
        assert_eq!(reg.ore_drop_count(&b.block_id, None, 2), Some(40), "player hand mine on normal");
        assert_eq!(reg.ore_drop_count(&b.block_id, None, 3), Some(40), "player hand mine on hard");

        // Colonist mining skill scales yield monotonically (skill 1 = 50%, skill 6 = 100%, skill 10 = 140%).
        let low = reg.ore_drop_count(&b.block_id, Some(1), 2).unwrap();
        let mid = reg.ore_drop_count(&b.block_id, Some(6), 2).unwrap();
        let high = reg.ore_drop_count(&b.block_id, Some(10), 2).unwrap();
        assert_eq!((low, mid, high), (20, 40, 56));

        // Difficulty scales colonist yield: peaceful > easy > normal > hard.
        let p = reg.ore_drop_count(&b.block_id, Some(6), 0).unwrap();
        let e = reg.ore_drop_count(&b.block_id, Some(6), 1).unwrap();
        let n = reg.ore_drop_count(&b.block_id, Some(6), 2).unwrap();
        let h = reg.ore_drop_count(&b.block_id, Some(6), 3).unwrap();
        assert!(p > e && e > n && n > h, "difficulty scaling failed: {p} {e} {n} {h}");
    }
    assert_eq!(reg.ore_drop_count("minecraft:iron_ore", Some(6), 2), None);
}

#[test]
fn tool_tier_gates_mining_and_matches_block_tags() {
    let reg = OreRegistry::shipped();
    let pickaxe = read_json("data/minecraft/tags/block/mineable/pickaxe.json");
    let stone_tag = read_json("data/minecraft/tags/block/needs_stone_tool.json");
    let iron_tag = read_json("data/minecraft/tags/block/needs_iron_tool.json");
    let diamond_tag = read_json("data/minecraft/tags/block/needs_diamond_tool.json");

    let has = |v: &serde_json::Value, id: &str| v["values"].as_array().unwrap().iter().any(|x| x.as_str() == Some(id));
    for b in reg.blocks() {
        assert!(has(&pickaxe, &b.block_id), "missing from mineable/pickaxe: {}", b.block_id);
        match b.min_tier {
            ToolTier::Stone => {
                assert!(!reg.can_mine_with(&b.block_id, "minecraft:wooden_pickaxe"));
                assert!(reg.can_mine_with(&b.block_id, "minecraft:stone_pickaxe"));
                assert!(has(&stone_tag, &b.block_id), "missing from needs_stone_tool: {}", b.block_id);
            }
            ToolTier::Iron => {
                assert!(!reg.can_mine_with(&b.block_id, "minecraft:stone_pickaxe"));
                assert!(reg.can_mine_with(&b.block_id, "minecraft:iron_pickaxe"));
                assert!(has(&iron_tag, &b.block_id), "missing from needs_iron_tool: {}", b.block_id);
            }
            ToolTier::Diamond | ToolTier::Netherite => {
                assert!(!reg.can_mine_with(&b.block_id, "minecraft:iron_pickaxe"));
                assert!(reg.can_mine_with(&b.block_id, "minecraft:diamond_pickaxe"));
                assert!(has(&diamond_tag, &b.block_id), "missing from needs_diamond_tool: {}", b.block_id);
            }
            ToolTier::Wood => {}
        }
    }
}

#[test]
fn blocks_items_and_loot_tables_match_hardness_hp_and_no_fortune_40_yield() {
    let reg = OreRegistry::shipped();
    for b in reg.blocks() {
        let short = super::short(&b.block_id);
        let blk = read_json(&format!("data/foundry_settlements/sunrise/block/{short}.json"));
        let hardness = blk["properties"]["hardness"].as_f64().unwrap() as f32;
        assert!((hardness - b.hardness).abs() < 1e-4, "{short} hardness mismatch: {hardness} vs {}", b.hardness);
        assert_eq!(blk["properties"]["requires_tool"], serde_json::json!(true), "{short} requires_tool");

        // Loot table drops exact base_yield of material with no Fortune apply_bonus.
        let loot = read_json(&format!("data/foundry_settlements/loot_table/blocks/{short}.json"));
        let entry = &loot["pools"][0]["entries"][0];
        assert_eq!(entry["name"].as_str(), Some(b.material_id.as_str()));
        let funcs = entry["modifier"].as_array().unwrap();
        assert!(funcs.iter().any(|f| f["type"] == "minecraft:set_count" && f["count"] == b.base_yield));
        assert!(!funcs.iter().any(|f| f["type"] == "minecraft:apply_bonus"), "fortune must not apply to {short}");

        assert!(repo_path(&format!("assets/foundry_settlements/blockstates/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/models/block/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/items/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/textures/block/{short}.png")).exists());
    }

    for row in reg.rows() {
        let short = super::short(&row.drop_item);
        let item = read_json(&format!("data/foundry_settlements/sunrise/item/{short}.json"));
        assert_eq!(item["max_stack_size"], serde_json::json!(64), "{short} uses vanilla stack size 64 for now");
        assert!(repo_path(&format!("assets/foundry_settlements/items/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/models/item/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/textures/item/{short}.png")).exists());
    }
}

#[test]
fn worldgen_features_registered_veins_4_to_12_rarity_ordered_and_config_toggle() {
    let reg = OreRegistry::shipped();
    let mut budgets: Vec<(String, u32)> = Vec::new();
    for row in reg.rows() {
        let w = row.worldgen.as_ref().expect("shipped ore has worldgen");
        assert!((4..=12).contains(&w.vein_size), "vein size out of 4..=12 for {}", w.feature);
        let feat_short = super::short(&w.feature);
        let feat = read_json(&format!("data/foundry_settlements/worldgen/feature/{feat_short}.json"));
        assert_eq!(feat["type"], "minecraft:ore");
        assert_eq!(feat["size"], w.vein_size);
        let targets = feat["targets"].as_array().unwrap();
        assert_eq!(targets[0]["state"], row.id);
        if let Some(deep) = &row.deepslate_id {
            assert_eq!(targets[1]["state"], *deep);
        }

        let placed = read_json(&format!("data/foundry_settlements/worldgen/placed_feature/{feat_short}.json"));
        assert_eq!(placed["feature"], w.feature);
        assert_eq!(placed["placement"][0]["count"], w.veins_per_chunk);
        budgets.push((row.id.clone(), w.vein_size * w.veins_per_chunk));
    }

    let budget_of = |id: &str| budgets.iter().find(|(k, _)| k == id).unwrap().1;
    assert!(budget_of("foundry_settlements:compacted_plasteel") < budget_of("foundry_settlements:uranium_ore"));
    assert!(budget_of("foundry_settlements:uranium_ore") < budget_of("foundry_settlements:jade_ore"));
    assert!(budget_of("foundry_settlements:jade_ore") < budget_of("foundry_settlements:silver_ore"));
    assert!(budget_of("foundry_settlements:silver_ore") < budget_of("foundry_settlements:compacted_steel"));

    assert!(ores::parse_ore_worldgen_toml(""));
    assert!(ores::parse_ore_worldgen_toml("ore_worldgen = true\n"));
    assert!(!ores::parse_ore_worldgen_toml("ore_worldgen = false\n"));
    let mut rules = Rules::default();
    assert!(rules.ore_worldgen);
    rules.set("ore_worldgen", "false").unwrap();
    assert!(!rules.ore_worldgen);
}

#[test]
fn lang_keys_exist_in_en_us_and_de_de() {
    let reg = OreRegistry::shipped();
    let en = read_json("assets/foundry_settlements/lang/en_us.json");
    let de = read_json("assets/foundry_settlements/lang/de_de.json");
    for b in reg.blocks() {
        let key = format!("block.foundry_settlements.{}", super::short(&b.block_id));
        assert!(en.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "en_us missing {key}");
        assert!(de.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "de_de missing {key}");
    }
    for row in reg.rows() {
        let key = format!("item.foundry_settlements.{}", super::short(&row.drop_item));
        assert!(en.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "en_us missing {key}");
        assert!(de.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "de_de missing {key}");
    }
}

#[test]
fn recipes_colony_miners_fire_and_trade_values_resolve() {
    let reg = OreRegistry::shipped();
    for (file, expected_mat) in [
        ("fabrication_bench.json", "foundry_settlements:steel"),
        ("electric_furnace.json", "foundry_settlements:steel"),
        ("electric_freezer.json", "foundry_settlements:steel"),
        ("electric_workshop.json", "foundry_settlements:steel"),
        ("combustion_generator_lv.json", "foundry_settlements:steel"),
        ("steam_turbine_lv.json", "foundry_settlements:steel"),
        ("combustion_generator_mv.json", "foundry_settlements:plasteel"),
        ("rf_converter.json", "foundry_settlements:plasteel"),
    ] {
        let r = read_json(&format!("data/foundry_settlements/recipe/{file}"));
        let uses_mat = r["key"].as_object().unwrap().values().any(|v| v.as_str() == Some(expected_mat));
        assert!(uses_mat, "recipe {file} should use {expected_mat}");
    }

    // Vanilla gold ore & gold_ingot are used for gold (no duplicate Foundry gold block/item).
    assert!(!repo_path("data/foundry_settlements/sunrise/block/foundry_gold_ore.json").exists());
    assert!(!repo_path("data/foundry_settlements/sunrise/item/gold.json").exists());
    assert_eq!(traders::value("minecraft:gold_ingot"), Some(30));

    for b in reg.blocks() {
        assert_eq!(jobs::dig_ticks(&b.block_id), b.dig_ticks);
        assert_eq!(research_effects::drop_kind(&b.block_id), Some(DropKind::Ore));
        assert!(filth_sources::is_rock(&b.block_id));
        assert_eq!(fire_materials::foundry(super::short(&b.block_id)), Some(None));
    }
    for row in reg.rows() {
        if row.drop_item == traders::SILVER {
            assert_eq!(traders::value(&row.drop_item), None, "the currency is not a trade good");
        } else {
            assert!(traders::value(&row.drop_item).is_some_and(|v| v > 0), "missing trade value for {}", row.drop_item);
        }
    }
    assert!(reg.rows().any(|row| row.drop_item == traders::SILVER), "silver ore must yield the currency");
    assert_eq!(traders::value(traders::EMERALD), Some(super::silver::PER_EMERALD));
    assert_eq!(traders::EMERALD, "minecraft:emerald");
}

#[test]
fn fixture_ore_from_another_namespace_and_datapack_override_work_with_zero_rust_changes() {
    const FIXTURE_JSON: &str = r#"{
        "id": "testpack:mithril_ore",
        "deepslate_id": "testpack:deepslate_mithril_ore",
        "drop_item": "testpack:mithril",
        "hit_points": 3000,
        "yield": 25,
        "min_tool_tier": "iron",
        "explosion_resistance": 5.0,
        "trade_value": 22,
        "trader_pool": { "kind": "exotic", "lot": 8 },
        "worldgen": {
            "feature": "testpack:ore_mithril",
            "vein_size": 7,
            "veins_per_chunk": 3,
            "min_y": -64,
            "max_y": 24,
            "distribution": "trapezoid"
        },
        "texture": {
            "pattern": "crystals",
            "item_shape": "bar_diag",
            "palette": [[40, 60, 110], [90, 130, 210], [150, 195, 245], [220, 242, 255]]
        }
    }"#;

    const OVERRIDE_STEEL_JSON: &str = r#"{
        "id": "foundry_settlements:compacted_steel",
        "deepslate_id": "foundry_settlements:deepslate_compacted_steel",
        "drop_item": "foundry_settlements:steel",
        "hit_points": 1500,
        "yield": 60,
        "min_tool_tier": "stone"
    }"#;

    let mut reg = OreRegistry::shipped();
    reg.load_json(FIXTURE_JSON).expect("fixture ore loads cleanly");
    reg.load_json(OVERRIDE_STEEL_JSON).expect("datapack override loads cleanly");

    // Stone & deepslate variants of foreign-namespace ore work with HP-derived hardness and dig ticks.
    let stone = reg.block("testpack:mithril_ore").expect("stone fixture registered");
    let deep = reg.block("testpack:deepslate_mithril_ore").expect("deepslate fixture registered");
    assert!((stone.hardness - 6.0).abs() < 1e-4, "3000 HP -> 6.0 stone hardness");
    assert!((deep.hardness - 9.0).abs() < 1e-4, "3000 HP -> 9.0 deepslate hardness");
    assert_eq!(stone.dig_ticks, 80);
    assert_eq!(deep.dig_ticks, 100);

    // Yield, skill scaling, difficulty scaling, and tool tier gating work with zero Rust changes.
    assert_eq!(reg.ore_drop_count("testpack:mithril_ore", None, 2), Some(25));
    assert_eq!(reg.ore_drop_count("testpack:mithril_ore", Some(6), 2), Some(25));
    assert_eq!(reg.ore_drop_count("testpack:mithril_ore", Some(10), 2), Some(35));
    assert!(!reg.can_mine_with("testpack:mithril_ore", "minecraft:stone_pickaxe"));
    assert!(reg.can_mine_with("testpack:mithril_ore", "minecraft:iron_pickaxe"));
    assert_eq!(reg.trade_value("testpack:mithril"), Some(22));
    assert!(reg.trader_pool("exotic").iter().any(|(i, lot)| i == "testpack:mithril" && *lot == 8));
    assert!(reg.placed_features().iter().any(|f| f == "testpack:ore_mithril"));

    // Datapack override replaced compacted_steel's yield from 40 -> 60.
    assert_eq!(reg.ore_drop_count("foundry_settlements:compacted_steel", None, 2), Some(60));

    // Also verify live registry hooks (jobs, research, filth, traders) see the foreign ore when published.
    ores::publish_registry(reg);
    let live_dig = jobs::dig_ticks("testpack:mithril_ore");
    let live_drop = research_effects::drop_kind("testpack:mithril_ore");
    let live_rock = filth_sources::is_rock("testpack:mithril_ore");
    let live_trade = traders::value("testpack:mithril");
    ores::reset_registry();

    assert_eq!(live_dig, 80);
    assert_eq!(live_drop, Some(DropKind::Ore));
    assert!(live_rock);
    assert_eq!(live_trade, Some(22));
}

/// 26.3 reads `modifier`, `condition` and `type`; it drops the older keys without a word (every stack was 1).
#[test]
fn every_loot_table_uses_the_keys_the_engine_reads() {
    fn old_key(value: &serde_json::Value) -> Option<&'static str> {
        match value {
            serde_json::Value::Array(list) => list.iter().find_map(old_key),
            serde_json::Value::Object(map) => ["functions", "conditions", "function"]
                .into_iter()
                .find(|&k| map.contains_key(k) && !(k == "functions" && map.get("type").is_some_and(|t| t == "minecraft:sequence")))
                .or_else(|| map.values().find_map(old_key)),
            _ => None,
        }
    }
    let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data"))];
    let mut tables = 0;
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.components().any(|c| c.as_os_str() == "loot_table") {
                let table: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                assert_eq!(old_key(&table), None, "{}", path.display());
                tables += 1;
            }
        }
    }
    assert!(tables > 100, "only {tables} loot tables found");
}
