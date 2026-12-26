//! AP-player-recipes: the generated crafting-table recipes follow the Tailor's numbers.

use crate::core::garments::*;
use serde_json::Value;
use std::collections::BTreeSet;

fn load(name: &str) -> Value {
    let path = format!("{}/data/foundry_settlements/recipe/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("recipe json")
}

fn pattern(r: &Value) -> Vec<String> {
    r["pattern"].as_array().expect("pattern").iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn count_of(r: &Value, c: char) -> u32 {
    pattern(r).iter().map(|row| row.chars().filter(|&x| x == c).count() as u32).sum()
}

#[test]
fn every_garment_has_a_recipe() {
    let mut n = 0;
    for k in GarmentKind::ALL {
        for m in Material::ALL {
            let r = load(&format!("{}_{}", m.id(), k.id()));
            assert_eq!(r["type"], "minecraft:crafting_shaped");
            assert_eq!(r["result"]["id"], k.item_id(m).as_str());
            assert_eq!(r["result"]["count"], 1);
            n += 1;
        }
    }
    assert_eq!(n, 24);
}

#[test]
fn counts_follow_tailor_formula() {
    for k in GarmentKind::ALL {
        for m in Material::ALL {
            let r = load(&format!("{}_{}", m.id(), k.id()));
            let t = tailor_recipes().iter().find(|t| t.output == k.item_id(m)).expect("tailor recipe");
            let need = t.inputs[0].1;
            let expect = if m == Material::Cloth { need / 4 } else { need };
            assert_eq!(count_of(&r, 'M'), expect, "{}_{}", m.id(), k.id());
        }
    }
}

#[test]
fn patterns_unique_per_material() {
    for m in Material::ALL {
        let mut seen = BTreeSet::new();
        for k in GarmentKind::ALL {
            let r = load(&format!("{}_{}", m.id(), k.id()));
            let key: BTreeSet<String> = r["key"].as_object().unwrap().iter().map(|(a, b)| format!("{a}={}", b.as_str().unwrap())).collect();
            assert!(seen.insert((pattern(&r), key)), "{}_{} duplicates another", m.id(), k.id());
        }
    }
}

#[test]
fn markers_only_on_single_piece_kinds() {
    for k in GarmentKind::ALL {
        let single = matches!(k, GarmentKind::Trousers | GarmentKind::Hat | GarmentKind::Cap);
        for m in Material::ALL {
            let r = load(&format!("{}_{}", m.id(), k.id()));
            let markers = ['S', 'F', 'P'].iter().map(|&c| count_of(&r, c)).sum::<u32>();
            assert_eq!(markers, if single { 1 } else { 0 }, "{}_{}", m.id(), k.id());
        }
    }
}

#[test]
fn bolt_recipe_present() {
    let r = load("cloth_bolt");
    assert_eq!(pattern(&r), vec!["SSS".to_string()]);
    assert_eq!(r["key"]["S"], "minecraft:string");
    assert_eq!(r["result"]["id"], "foundry_settlements:cloth_bolt");
}

#[test]
fn power_wires_and_cables_use_expected_materials() {
    for metal in ["copper", "gold"] {
        for gauge in ["1x", "2x", "4x"] {
            let wire = format!("{metal}_wire_{gauge}");
            let r = load(&wire);
            let (input, amount, output) = match (metal, gauge) {
                ("gold", "1x") => ("minecraft:gold_ingot".to_string(), 2, 2),
                (_, "1x") => (format!("minecraft:{metal}_ingot"), 1, 1),
                (_, "2x") => (format!("foundry_settlements:{metal}_wire_1x"), 2, 1),
                (_, "4x") => (format!("foundry_settlements:{metal}_wire_2x"), 2, 1),
                _ => unreachable!(),
            };
            assert_eq!(r["type"], "minecraft:crafting_shaped");
            assert_eq!(r["key"]["W"], input);
            assert_eq!(count_of(&r, 'W'), amount);
            assert_eq!(r["result"]["id"], format!("foundry_settlements:{wire}"));
            assert_eq!(r["result"]["count"], output);
            assert!(pattern(&r).len() <= 3 && pattern(&r).iter().all(|row| row.len() <= 3));
            if metal == "gold" && gauge == "1x" {
                assert_eq!(pattern(&r), vec!["W", "W"]);
            }

            let cable = format!("{metal}_cable_{gauge}");
            let r = load(&cable);
            assert_eq!(r["type"], "minecraft:crafting_shaped");
            assert_eq!(r["key"]["W"], format!("foundry_settlements:{wire}"));
            assert_eq!(r["key"]["L"], "#minecraft:wool");
            assert_eq!(count_of(&r, 'W'), 1);
            assert_eq!(count_of(&r, 'L'), 1);
            assert_eq!(r["result"]["id"], format!("foundry_settlements:{cable}"));
            assert_eq!(r["result"]["count"], 1);
            assert!(pattern(&r).len() <= 3 && pattern(&r).iter().all(|row| row.len() <= 3));
        }
    }
}

#[test]
fn power_recipes_are_reachable_from_survival_materials() {
    let mut names = Vec::new();
    for metal in ["copper", "gold"] {
        for kind in ["wire", "cable"] {
            for gauge in ["1x", "2x", "4x"] {
                names.push(format!("{metal}_{kind}_{gauge}"));
            }
        }
    }
    for tier in ["ulv", "lv", "mv", "hv"] {
        names.push(format!("battery_{tier}"));
        for size in [1, 4, 9, 16] {
            names.push(format!("battery_buffer_{tier}_{size}"));
        }
    }
    for name in ["transformer_ulv_lv", "transformer_lv_mv", "transformer_mv_hv", "ice_box",
        "combustion_generator_lv", "combustion_generator_mv", "steam_turbine_lv", "solar_panel_ulv",
        "rf_converter", "electric_freezer", "electric_furnace", "electric_light", "electric_workshop", "radio_telegraph",
        "hydroponic_basin", "sun_lamp", "trade_beacon", "launch_tube", "cargo_pod"] {
        names.push(name.to_owned());
    }
    let recipes: Vec<(String, Value)> = names.iter().map(|name| (name.clone(), load(name))).collect();
    let mut reachable: BTreeSet<String> = [
        "minecraft:copper_ingot", "minecraft:gold_ingot", "minecraft:iron_ingot", "minecraft:iron_nugget",
        "minecraft:redstone", "minecraft:redstone_block", "minecraft:gold_block", "minecraft:piston",
        "minecraft:furnace", "minecraft:blast_furnace", "minecraft:crafting_table", "minecraft:barrel",
        "minecraft:glass", "minecraft:lapis_lazuli", "minecraft:packed_ice", "minecraft:glowstone_dust",
        "#minecraft:wool", "#minecraft:planks", "foundry_settlements:steel", "foundry_settlements:plasteel",
    ].into_iter().map(str::to_owned).collect();

    for (name, recipe) in &recipes {
        assert_eq!(recipe["type"], "minecraft:crafting_shaped", "{name}");
        let rows = pattern(recipe);
        assert!(!rows.is_empty() && rows.len() <= 3, "{name}");
        let width = rows[0].chars().count();
        assert!(width > 0 && width <= 3 && rows.iter().all(|row| row.chars().count() == width), "{name}");
        let keys = recipe["key"].as_object().expect("recipe keys");
        let used: BTreeSet<char> = rows.iter().flat_map(|row| row.chars()).filter(|&c| c != ' ').collect();
        assert!(!used.is_empty(), "{name} has no ingredients");
        assert_eq!(used.len(), keys.len(), "{name} has unused keys");
        for c in &used {
            let ingredient = keys.get(&c.to_string()).and_then(Value::as_str).expect("ingredient id");
            assert!(!ingredient.split(':').last().unwrap().starts_with("tin_"), "{name} uses tin");
        }
        assert_eq!(recipe["result"]["id"], format!("foundry_settlements:{name}"));
        assert!(recipe["result"]["count"].as_u64().is_some_and(|n| n > 0), "{name} has invalid output count");
    }

    loop {
        let before = reachable.len();
        for (_, recipe) in &recipes {
            if recipe["key"].as_object().unwrap().values().all(|v| reachable.contains(v.as_str().unwrap())) {
                reachable.insert(recipe["result"]["id"].as_str().unwrap().to_owned());
            }
        }
        if reachable.len() == before { break; }
    }
    for name in &names {
        assert!(reachable.contains(&format!("foundry_settlements:{name}")), "unreachable: {name}");
    }

    for tier in ["ulv", "lv", "mv", "hv"] {
        for (previous, size) in [(1, 4), (4, 9), (9, 16)] {
            let name = format!("battery_buffer_{tier}_{size}");
            let recipe = load(&name);
            assert_eq!(recipe["key"]["B"], format!("foundry_settlements:battery_buffer_{tier}_{previous}"));
            assert_eq!(count_of(&recipe, 'B'), 1, "{name}");
            assert!(pattern(&recipe).iter().flat_map(|row| row.chars()).any(|c| c != ' ' && c != 'B'), "{name} has a free upgrade");
            assert_eq!(recipe["result"]["count"], 1, "{name} must produce a whole buffer");
        }
    }
}

#[test]
fn power_alloys_have_worldgen_and_loot_sources() {
    let root = format!("{}/data/foundry_settlements", env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| -> Value {
        let text = std::fs::read_to_string(format!("{root}/{path}.json")).expect("source data");
        serde_json::from_str(&text).expect("source json")
    };
    for metal in ["steel", "plasteel"] {
        let feature = format!("foundry_settlements:ore_compacted_{metal}");
        let block = format!("foundry_settlements:compacted_{metal}");
        let item = format!("foundry_settlements:{metal}");
        let placed = read(&format!("worldgen/placed_feature/ore_compacted_{metal}"));
        assert_eq!(placed["feature"], feature);
        let ore = read(&format!("worldgen/feature/ore_compacted_{metal}"));
        assert!(ore["targets"].as_array().unwrap().iter().any(|target| target["state"] == block));
        let loot = read(&format!("loot_table/blocks/compacted_{metal}"));
        assert!(loot["pools"].as_array().unwrap().iter().flat_map(|pool| pool["entries"].as_array().unwrap()).any(|entry| entry["name"] == item));
        let bundle = read("foundry_ores_bundle");
        assert!(bundle.as_array().unwrap().iter().any(|entry| entry["worldgen"]["feature"] == feature && entry["drop_item"] == item));
    }
}
