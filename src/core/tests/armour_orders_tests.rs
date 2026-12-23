//! #236: a smith makes ordered material armour from stock, and colonists wear the best of it.

use super::*;
use crate::core::craft_permission::{Candidate, Station};

const TABLE_AT: Pos = [3, 64, 3];
const CHEST: &str = "foundry_settlements:steel_chestplate";
const STEEL: &str = "foundry_settlements:steel";

/// One smith, a smithing table, and the recipe of a steel chestplate.
fn smithy(m: &mut Mock) -> Camp {
    let mut camp = camp_with(1, m);
    for w in Work::ALL {
        camp.colonists[0].priorities.set(w, 0);
    }
    camp.colonists[0].priorities.set(Work::Smith, 1);
    camp.research.grant("Metallurgy");
    m.blocks.insert(
        TABLE_AT,
        BlockView::Block {
            id: "minecraft:smithing_table".into(),
            mature: false,
        },
    );
    let recipe = Recipe {
        inputs: vec![(STEEL.into(), 8)],
        output: CHEST.into(),
        count: 1,
        execution: None,
    };
    m.making = vec![Candidate {
        recipe,
        station: Station::Table,
    }];
    camp
}

fn worn_chest(m: &Mock, camp: &Camp) -> Option<String> {
    m.equipment(camp.colonists[0].id).get(&Slot::Chest).cloned()
}

/// Ticks until the ordered chestplate is made.
fn ticks_to_make(rows: std::sync::Arc<materials::MaterialData>) -> u64 {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    m.material_rows = rows;
    stock(&mut m, STEEL, 8);
    assert_eq!(camp.order_make(&m, CHEST, 1), 1);
    let start = m.time;
    let made = run(&mut camp, &mut m, 3000, |c, _| c.armour_orders.is_empty());
    assert!(made, "{}", camp.colonists[0].status);
    m.time - start
}

#[test]
fn a_smith_makes_the_ordered_armour_and_the_colonist_wears_it() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    assert_eq!(camp.order_make(&m, CHEST, 1), 1);
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(total(&m, CHEST), 0, "no steel");
    stock(&mut m, STEEL, 16);
    let worn = run(&mut camp, &mut m, 4000, |c, m| {
        worn_chest(m, c).as_deref() == Some(CHEST)
    });
    assert!(
        worn,
        "{} / {:?}",
        camp.colonists[0].status, m.containers[&STOCK]
    );
    assert!(camp.armour_orders.is_empty(), "the order is counted off");
    run(&mut camp, &mut m, 1500, |_, _| false);
    assert_eq!(
        (in_stock(&m, STEEL), total(&m, CHEST)),
        (8, 0),
        "one piece and no more"
    );
}

#[test]
fn only_armour_with_a_recipe_can_be_ordered_and_orders_are_capped() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    assert_eq!(camp.order_make(&m, STEEL, 1), 0);
    assert_eq!(camp.order_make(&m, "foundry_settlements:steel_boots", 1), 0);
    assert_eq!(camp.order_make(&m, CHEST, 40), 16);
    assert_eq!(camp.cancel_make(CHEST, 10), 6);
    assert_eq!(camp.cancel_make(CHEST, 10), 0);
    assert!(camp.armour_orders.is_empty());
}

#[test]
fn a_data_only_work_factor_slows_the_smith() {
    let plain = ticks_to_make(Default::default());
    let slow = ticks_to_make(super::material_data_tests::mythril(&[STEEL], &[]));
    assert!(slow > plain, "{plain} {slow}");
}

#[test]
fn a_colonist_takes_the_best_armour_in_stock() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    let plasteel = "foundry_settlements:plasteel_chestplate";
    for item in ["minecraft:iron_chestplate", CHEST, plasteel] {
        stock(&mut m, item, 1);
    }
    let worn = run(&mut camp, &mut m, 2000, |c, m| {
        worn_chest(m, c).as_deref() == Some(plasteel)
    });
    assert!(worn, "{:?}", worn_chest(&m, &camp));
}

#[test]
fn a_data_only_armour_piece_is_made_and_worn() {
    let (ingot, chest) = ("test_pack:mythril_ingot", "test_pack:mythril_chestplate");
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    m.material_rows = super::material_data_tests::mythril(&[ingot], &[]);
    let recipe = Recipe {
        inputs: vec![(ingot.into(), 8)],
        output: chest.into(),
        count: 1,
        execution: None,
    };
    m.making = vec![Candidate {
        recipe,
        station: Station::Table,
    }];
    stock(&mut m, ingot, 8);
    assert_eq!(camp.order_make(&m, chest, 1), 1);
    let worn = run(&mut camp, &mut m, 4000, |c, m| {
        worn_chest(m, c).as_deref() == Some(chest)
    });
    assert!(worn, "{}", camp.colonists[0].status);
}

#[test]
fn every_material_armour_piece_is_named_in_en_and_de() {
    let rows: std::collections::BTreeMap<String, serde_json::Value> = serde_json::from_str(
        include_str!("../../../data/foundry_settlements/foundry_armour/materials.json"),
    )
    .unwrap();
    assert!(!rows.is_empty());
    for lang in [
        include_str!("../../../assets/foundry_settlements/lang/en_us.json"),
        include_str!("../../../assets/foundry_settlements/lang/de_de.json"),
    ] {
        let names: std::collections::BTreeMap<String, String> = serde_json::from_str(lang).unwrap();
        for id in rows.keys() {
            let key = format!("item.{}", id.replace(':', "."));
            assert!(names.contains_key(&key), "{key}");
        }
    }
}

#[test]
fn saves_from_before_armour_orders_load() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    camp.order_make(&m, CHEST, 2);
    let mut saved = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back.armour_orders, camp.armour_orders);
    saved.as_object_mut().unwrap().remove("armour_orders");
    let old: Camp = serde_json::from_value(saved).unwrap();
    assert!(old.armour_orders.is_empty());
}
