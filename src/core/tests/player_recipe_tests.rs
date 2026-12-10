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
            assert_eq!(r["key"]["L"], "minecraft:leather");
            assert_eq!(count_of(&r, 'W'), 1);
            assert_eq!(count_of(&r, 'L'), 1);
            assert_eq!(r["result"]["id"], format!("foundry_settlements:{cable}"));
            assert_eq!(r["result"]["count"], 1);
            assert!(pattern(&r).len() <= 3 && pattern(&r).iter().all(|row| row.len() <= 3));
        }
    }
}
