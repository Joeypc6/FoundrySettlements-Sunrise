//! Unit and data tests for #232 Foundry ores, materials, yield scaling, tool tiers, worldgen, lang, and recipes.

use super::filth_sources;
use super::fire_materials;
use super::jobs;
use super::ores::{self, BASE_YIELD, ORE_DEFS, ToolTier, WORLDGEN_DEFS};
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
    for d in &ORE_DEFS {
        assert_eq!(d.base_yield, BASE_YIELD);
        assert_eq!(ores::ore_drop_count(d.block_id, None, 2), Some(40), "player hand mine on normal");
        assert_eq!(ores::ore_drop_count(d.block_id, None, 3), Some(40), "player hand mine on hard");

        // Colonist mining skill scales yield monotonically (skill 1 = 50%, skill 6 = 100%, skill 10 = 140%).
        let low = ores::ore_drop_count(d.block_id, Some(1), 2).unwrap();
        let mid = ores::ore_drop_count(d.block_id, Some(6), 2).unwrap();
        let high = ores::ore_drop_count(d.block_id, Some(10), 2).unwrap();
        assert_eq!((low, mid, high), (20, 40, 56));

        // Difficulty scales colonist yield: peaceful > easy > normal > hard.
        let p = ores::ore_drop_count(d.block_id, Some(6), 0).unwrap();
        let e = ores::ore_drop_count(d.block_id, Some(6), 1).unwrap();
        let n = ores::ore_drop_count(d.block_id, Some(6), 2).unwrap();
        let h = ores::ore_drop_count(d.block_id, Some(6), 3).unwrap();
        assert!(p > e && e > n && n > h, "difficulty scaling failed: {p} {e} {n} {h}");
    }
    assert_eq!(ores::ore_drop_count("minecraft:iron_ore", Some(6), 2), None);
}

#[test]
fn tool_tier_gates_mining_and_matches_block_tags() {
    // Stone-tier ores: wood refused, stone+ allowed.
    for b in [ores::COMPACTED_STEEL, ores::DEEPSLATE_COMPACTED_STEEL, ores::SILVER_ORE, ores::DEEPSLATE_SILVER_ORE] {
        assert!(!ores::can_mine_with(b, "minecraft:wooden_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:stone_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:iron_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:diamond_pickaxe"));
    }
    // Iron-tier ores: stone refused, iron+ allowed.
    for b in [ores::URANIUM_ORE, ores::DEEPSLATE_URANIUM_ORE, ores::JADE_ORE, ores::DEEPSLATE_JADE_ORE] {
        assert!(!ores::can_mine_with(b, "minecraft:stone_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:iron_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:diamond_pickaxe"));
    }
    // Diamond-tier ores: iron refused, diamond+ allowed.
    for b in [ores::COMPACTED_PLASTEEL, ores::DEEPSLATE_COMPACTED_PLASTEEL] {
        assert!(!ores::can_mine_with(b, "minecraft:iron_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:diamond_pickaxe"));
        assert!(ores::can_mine_with(b, "minecraft:netherite_pickaxe"));
    }

    let pickaxe = read_json("data/minecraft/tags/block/mineable/pickaxe.json");
    let stone_tag = read_json("data/minecraft/tags/block/needs_stone_tool.json");
    let iron_tag = read_json("data/minecraft/tags/block/needs_iron_tool.json");
    let diamond_tag = read_json("data/minecraft/tags/block/needs_diamond_tool.json");

    let has = |v: &serde_json::Value, id: &str| v["values"].as_array().unwrap().iter().any(|x| x.as_str() == Some(id));
    for d in &ORE_DEFS {
        assert!(has(&pickaxe, d.block_id), "missing from mineable/pickaxe: {}", d.block_id);
        match d.min_tier {
            ToolTier::Stone => assert!(has(&stone_tag, d.block_id), "missing from needs_stone_tool: {}", d.block_id),
            ToolTier::Iron => assert!(has(&iron_tag, d.block_id), "missing from needs_iron_tool: {}", d.block_id),
            ToolTier::Diamond | ToolTier::Netherite => assert!(has(&diamond_tag, d.block_id), "missing from needs_diamond_tool: {}", d.block_id),
            ToolTier::Wood => {}
        }
    }
}

#[test]
fn blocks_items_and_loot_tables_match_hardness_hp_and_no_fortune_40_yield() {
    for d in &ORE_DEFS {
        let short = super::short(d.block_id);
        let blk = read_json(&format!("data/foundry_settlements/sunrise/block/{short}.json"));
        let hardness = blk["properties"]["hardness"].as_f64().unwrap() as f32;
        assert!((hardness - d.hardness).abs() < 1e-4, "{short} hardness mismatch");
        assert_eq!(blk["properties"]["requires_tool"], serde_json::json!(true), "{short} requires_tool");

        // Loot table drops exact 40 of material with no Fortune apply_bonus.
        let loot = read_json(&format!("data/foundry_settlements/loot_table/blocks/{short}.json"));
        let entry = &loot["pools"][0]["entries"][0];
        assert_eq!(entry["name"].as_str(), Some(d.material_id));
        let funcs = entry["functions"].as_array().unwrap();
        assert!(funcs.iter().any(|f| f["function"] == "minecraft:set_count" && f["count"] == 40));
        assert!(!funcs.iter().any(|f| f["function"] == "minecraft:apply_bonus"), "fortune must not apply to {short}");

        // Assets exist.
        assert!(repo_path(&format!("assets/foundry_settlements/blockstates/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/models/block/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/items/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/textures/block/{short}.png")).exists());
    }

    // Hardness scales strictly with HP: 1500 < 4000 < 8000.
    assert!(ores::def(ores::COMPACTED_STEEL).unwrap().hardness < ores::def(ores::URANIUM_ORE).unwrap().hardness);
    assert!(ores::def(ores::URANIUM_ORE).unwrap().hardness < ores::def(ores::COMPACTED_PLASTEEL).unwrap().hardness);

    for mat in ores::ALL_MATERIALS {
        let short = super::short(mat);
        let item = read_json(&format!("data/foundry_settlements/sunrise/item/{short}.json"));
        assert_eq!(item["max_stack_size"], serde_json::json!(64), "{short} uses vanilla stack size 64 for now");
        assert!(repo_path(&format!("assets/foundry_settlements/items/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/models/item/{short}.json")).exists());
        assert!(repo_path(&format!("assets/foundry_settlements/textures/item/{short}.png")).exists());
    }
}

#[test]
fn worldgen_features_registered_veins_4_to_12_rarity_ordered_and_config_toggle() {
    let mut prev_budget = 0u32;
    for w in &WORLDGEN_DEFS {
        assert!((4..=12).contains(&w.vein_size), "vein size out of 4..=12 for {}", w.feature_id);
        let feat_short = super::short(w.feature_id);
        let feat = read_json(&format!("data/foundry_settlements/worldgen/feature/{feat_short}.json"));
        assert_eq!(feat["type"], "minecraft:ore");
        assert_eq!(feat["size"], w.vein_size);
        let targets = feat["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0]["state"], w.stone_block);
        assert_eq!(targets[1]["state"], w.deepslate_block);

        let placed = read_json(&format!("data/foundry_settlements/worldgen/placed_feature/{feat_short}.json"));
        assert_eq!(placed["feature"], w.feature_id);
        assert_eq!(placed["placement"][0]["count"], w.veins_per_chunk);

        let budget = w.vein_size * w.veins_per_chunk;
        assert!(budget > prev_budget, "rarity order broken at {}", w.feature_id);
        prev_budget = budget;
    }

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
    let en = read_json("assets/foundry_settlements/lang/en_us.json");
    let de = read_json("assets/foundry_settlements/lang/de_de.json");
    for d in &ORE_DEFS {
        let key = format!("block.foundry_settlements.{}", super::short(d.block_id));
        assert!(en.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "en_us missing {key}");
        assert!(de.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "de_de missing {key}");
    }
    for mat in ores::ALL_MATERIALS {
        let key = format!("item.foundry_settlements.{}", super::short(mat));
        assert!(en.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "en_us missing {key}");
        assert!(de.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "de_de missing {key}");
    }
}

#[test]
fn recipes_colony_miners_fire_and_trade_values_resolve() {
    // Steel and plasteel recipes resolve to our new material items.
    for (file, expected_mat) in [
        ("fabrication_bench.json", ores::STEEL),
        ("electric_furnace.json", ores::STEEL),
        ("electric_freezer.json", ores::STEEL),
        ("electric_workshop.json", ores::STEEL),
        ("combustion_generator_lv.json", ores::STEEL),
        ("steam_turbine_lv.json", ores::STEEL),
        ("combustion_generator_mv.json", ores::PLASTEEL),
        ("rf_converter.json", ores::PLASTEEL),
    ] {
        let r = read_json(&format!("data/foundry_settlements/recipe/{file}"));
        let uses_mat = r["key"].as_object().unwrap().values().any(|v| v.as_str() == Some(expected_mat));
        assert!(uses_mat, "recipe {file} should use {expected_mat}");
    }
    // Vanilla gold ore & gold_ingot are used for gold (no duplicate Foundry gold block/item).
    assert!(!repo_path("data/foundry_settlements/sunrise/block/foundry_gold_ore.json").exists());
    assert!(!repo_path("data/foundry_settlements/sunrise/item/gold.json").exists());
    assert_eq!(traders::value("minecraft:gold_ingot"), Some(30));

    // Colony wiring: dig_ticks, research DropKind::Ore, rock rubble, non-combustible, trade values.
    for d in &ORE_DEFS {
        assert_eq!(jobs::dig_ticks(d.block_id), d.dig_ticks);
        assert_eq!(research_effects::drop_kind(d.block_id), Some(DropKind::Ore));
        assert!(filth_sources::is_rock(d.block_id));
        assert_eq!(fire_materials::foundry(super::short(d.block_id)), Some(None));
    }
    for mat in ores::ALL_MATERIALS {
        assert!(traders::value(mat).is_some_and(|v| v > 0), "missing trade value for {mat}");
    }
    // Currency stays emerald until #229.
    assert_eq!(traders::EMERALD, "minecraft:emerald");
}
