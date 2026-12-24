//! MED4 (#415): medicine tooltips and the research-gated advanced medicine recipe.

use super::*;
use crate::core::body::{ADVANCED_MEDICINE, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, Medicine, medicine_tooltip_lines};
use crate::core::fabrication::{self, ADVANCED_MEDICINE_RESEARCH, Refusal};
use crate::core::research_tree as rt;
use crate::core::screens::{self, Click, Screen};

#[test]
fn tooltips_state_potency_and_quality_cap_from_the_treatment_numbers() {
    // `%%` is the format escape for one percent sign.
    let english = |id: &str| medicine_tooltip_lines(id).iter().map(|l| l.to_english()).collect::<Vec<_>>();
    assert_eq!(english(HERBAL_MEDICINE), ["Potency: 60%%", "Quality cap: 100%%"]);
    assert_eq!(english(INDUSTRIAL_MEDICINE), ["Potency: 100%%", "Quality cap: 130%%"]);
    assert_eq!(english(ADVANCED_MEDICINE), ["Potency: 160%%", "Quality cap: 150%%"]);
    assert_eq!(Medicine::of_item("minecraft:golden_apple"), Medicine::Advanced);
    assert!(english("minecraft:golden_apple").is_empty(), "stand-ins keep their own tooltip");
}

#[test]
fn the_research_is_a_child_of_bionics() {
    let node = rt::tree().node(ADVANCED_MEDICINE_RESEARCH).expect("node exists");
    assert_eq!(node.parent.as_deref(), Some("foundry/bionics"));
    let parent = rt::tree().node("foundry/bionics").expect("parent resolves");
    assert_eq!(node.depth, parent.depth + 1);
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    assert_eq!(rt::blocked(&camp, node).map(|l| l.to_english()), Some("Needs the Bionics research first".into()));
}

#[test]
fn advanced_medicine_can_only_be_ordered_after_its_research() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.research.grant("foundry/bionics");
    let index = fabrication::products().position(|p| p.id == ADVANCED_MEDICINE).expect("a bench product") as u8;
    let click = Click::Fabricate { def: index };
    assert_eq!(camp.order_part("advanced_medicine", 1), Err(Refusal::NeedsResearch(ADVANCED_MEDICINE_RESEARCH)));
    screens::apply(&mut camp, Screen::Bench, &click, false);
    assert!(camp.fabrication.is_empty(), "a click orders nothing before the research");
    camp.research.grant(ADVANCED_MEDICINE_RESEARCH);
    screens::apply(&mut camp, Screen::Bench, &click, false);
    assert_eq!(camp.fabrication.queued(ADVANCED_MEDICINE), 1);
}

#[test]
fn no_table_recipe_bypasses_the_research() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/recipe");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_ne!(json["result"]["id"], ADVANCED_MEDICINE, "{}", path.display());
    }
}

#[test]
fn a_smith_makes_it_only_while_the_research_holds() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for c in &mut camp.colonists {
        for w in Work::ALL {
            c.priorities.set(w, 0);
        }
        c.priorities.set(Work::Smith, 1);
        c.set_skill(Work::Smith, 8);
    }
    m.blocks.insert([3, 64, 3], BlockView::Block { id: crate::core::bionics::BENCH.into(), mature: false });
    for (item, n) in fabrication::product(ADVANCED_MEDICINE).unwrap().ingredients {
        stock(&mut m, item, *n);
    }
    camp.research.grant(ADVANCED_MEDICINE_RESEARCH);
    camp.order_part("advanced_medicine", 1).unwrap();
    camp.research.done.remove(ADVANCED_MEDICINE_RESEARCH);
    run(&mut camp, &mut m, 2000, |_, _| false);
    assert_eq!(total(&m, ADVANCED_MEDICINE), 0, "no research, no medicine");
    camp.research.grant(ADVANCED_MEDICINE_RESEARCH);
    let made = run(&mut camp, &mut m, 12000, |_, m| in_stock(m, ADVANCED_MEDICINE) == 1);
    assert!(made, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
}

#[test]
fn its_bench_materials_are_named_in_en_and_de() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
    for lang in ["en_us", "de_de"] {
        let l: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{lang}.json"))).unwrap()).unwrap();
        for (item, _) in fabrication::product(ADVANCED_MEDICINE).unwrap().ingredients {
            assert!(l.get(format!("ui.foundry_settlements.bench_mat_{}", crate::core::short(item))).is_some(), "{lang} {item}");
        }
    }
}

#[test]
fn deep_structure_chests_can_hold_it_and_other_chests_never_do() {
    use crate::core::medicine_pack::deep_chest_medicine;
    let mut rng = crate::core::body::Rng::new(0);
    for table in crate::core::revival::DEEP_CHEST_LOOT_TABLES {
        let found: Vec<u32> = (0..400).map(|_| deep_chest_medicine(table, &mut rng)).collect();
        assert!(found.iter().any(|&n| n > 0), "{table}");
        assert!(found.contains(&0), "not every chest: {table}");
        assert!(found.iter().all(|&n| n <= 2), "{table}");
    }
    assert!((0..400).all(|_| deep_chest_medicine("minecraft:chests/simple_dungeon", &mut rng) == 0));
}

#[test]
fn industrial_medicine_waits_for_the_medicine_research_without_blood_magic() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for c in &mut camp.colonists {
        for w in Work::ALL {
            c.priorities.set(w, 0);
        }
        c.priorities.set(Work::Smith, 1);
        c.set_skill(Work::Smith, 4);
    }
    m.blocks.insert([3, 64, 3], BlockView::Block { id: crate::core::bionics::BENCH.into(), mature: false });
    let plain = fabrication::product(INDUSTRIAL_MEDICINE).expect("a bench product");
    assert!(plain.requires.is_none(), "no optional mod needed");
    for (item, n) in plain.ingredients {
        stock(&mut m, item, *n);
    }
    assert_eq!(camp.order_part("medicine", 1), Err(Refusal::NeedsResearch("foundry/medicine")));
    camp.research.grant("foundry/medicine");
    camp.order_part("medicine", 1).unwrap();
    let made = run(&mut camp, &mut m, 8000, |_, m| in_stock(m, INDUSTRIAL_MEDICINE) == 1);
    assert!(made, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
}

#[test]
fn no_table_recipe_makes_industrial_medicine() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/recipe");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_ne!(json["result"]["id"], INDUSTRIAL_MEDICINE, "{}", path.display());
    }
}
