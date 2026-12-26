//! #235/#229/#236: things made of a material — price, weight, repair, seats and fire.

use super::*;
use crate::core::goods::{Goods, SILVER};
use crate::core::jobs::Detail;
use crate::core::materials::MaterialData;
use crate::core::permissions::Rank;
use crate::core::smith_orders::repair_material;
use crate::core::{
    beauty, caravan, fire_materials, placement, recreation, sculpture_materials, traders, wealth,
};

const HELMET: &str = "foundry_settlements:steel_helmet";
const STEEL: &str = "foundry_settlements:steel";

#[test]
fn a_piece_is_priced_and_weighed_from_its_material() {
    let (goods, materials) = (Goods::shipped(), MaterialData::shipped());
    let value = |id: &str| goods.value(id, &materials);
    let mass = |id: &str| goods.mass(id, &materials).unwrap();
    // Four jade at market value 5, forty silver coins, eight gold ingots at 10.
    assert_eq!(value("foundry_settlements:jade_chair"), Some(20));
    assert_eq!(value("foundry_settlements:silver_chair"), Some(40));
    assert_eq!(value("minecraft:golden_chestplate"), Some(80));
    assert_eq!(mass("foundry_settlements:steel_chestplate"), 4.0);
    assert_eq!(mass("foundry_settlements:uranium_chestplate"), 8.0);
    // Gold is a small-volume material: ten units of mass to the ingot.
    assert!((mass("minecraft:golden_chestplate") - 0.64).abs() < 1e-4);
    assert_eq!(value("minecraft:iron_chestplate"), None);
    // The trader and the caravan read the same table.
    assert_eq!(traders::value("foundry_settlements:jade_chair"), Some(20));
    assert_eq!(
        caravan::item_weight("foundry_settlements:uranium_chestplate"),
        8.0
    );
    assert_eq!(traders::value("foundry_settlements:dining_table"), Some(30));
    assert!(
        wealth::value("foundry_settlements:silver_chair", None)
            > wealth::value("foundry_settlements:chair", None)
    );
}

#[test]
fn a_data_pack_row_changes_price_and_bad_rows_are_refused() {
    let (goods, problems) = Goods::load([
        (
            "pack",
            "extra",
            r#"{"pack:idol": {"material": "foundry_settlements:jade", "units": 10}}"#,
        ),
        (
            "pack",
            "zero",
            r#"{"pack:nothing": {"material": "foundry_settlements:jade", "units": 0}}"#,
        ),
        (
            "pack",
            "name",
            r#"{"Bad Id": {"material": "foundry_settlements:jade", "units": 1}}"#,
        ),
        (
            "pack",
            "field",
            r#"{"pack:x": {"material": "foundry_settlements:jade", "units": 1, "price": 9}}"#,
        ),
    ]);
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert_eq!(goods.value("pack:idol", &MaterialData::shipped()), Some(50));
    assert!(goods.get("pack:nothing").is_none());
}

#[test]
fn making_and_selling_never_pays_more_than_the_materials_cost() {
    let (goods, materials) = (Goods::shipped(), MaterialData::shipped());
    let mut checked = 0;
    for (item, good) in goods.iter() {
        // The best a trader pays (top level, full goodwill) against the least the material costs.
        let Some(sell) = traders::unit_sell_value(item, 10) else {
            continue;
        };
        let cost = if good.material == SILVER {
            f64::from(good.units)
        } else {
            let ingredient = goods
                .ingredient(item, &materials)
                .unwrap_or_else(|| panic!("{item} has no ingredient"));
            traders::unit_buy_value(ingredient, 10)
                .unwrap_or_else(|| panic!("{ingredient} has no price"))
                * f64::from(good.units)
                * 0.9
        };
        assert!(sell * 1.1 <= cost, "{item}: sells {sell}, costs {cost}");
        checked += 1;
    }
    assert!(checked > 90, "{checked}");
}

#[test]
fn worn_armour_of_a_material_slows_the_walk_by_its_weight() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let mut speed = |m: &mut Mock, slot: Slot, item: &str| {
        m.equipment.insert(id, [(slot, item.to_owned())].into());
        camp.body_speeds(m);
        m.speeds[&id]
    };
    let bare = speed(&mut m, Slot::Chest, "minecraft:iron_chestplate");
    let plasteel = speed(
        &mut m,
        Slot::Chest,
        "foundry_settlements:plasteel_chestplate",
    );
    let uranium = speed(
        &mut m,
        Slot::Chest,
        "foundry_settlements:uranium_chestplate",
    );
    assert!((plasteel - bare * 0.99).abs() < 1e-4, "{plasteel} {bare}");
    assert!((uranium - bare * 0.96).abs() < 1e-4, "{uranium} {bare}");
    assert_eq!(
        speed(
            &mut m,
            Slot::MainHand,
            "foundry_settlements:uranium_longsword"
        ),
        bare
    );
}

#[test]
fn armour_of_a_material_is_repaired_with_it_at_an_anvil() {
    assert_eq!(
        repair_material("foundry_settlements:jade_boots").as_deref(),
        Some("foundry_settlements:jade")
    );
    assert_eq!(
        repair_material("minecraft:golden_helmet").as_deref(),
        Some("minecraft:gold_ingot")
    );
    assert_eq!(repair_material("foundry_settlements:silver_chair"), None);
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let anvil = [7, 64, 9];
    for x in 0..=20 {
        for z in 0..=20 {
            m.blocks.insert(
                [x, 63, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
    m.blocks.insert(
        anvil,
        BlockView::Block {
            id: "minecraft:anvil".into(),
            mature: false,
        },
    );
    let stock = m.containers.get_mut(&STOCK).unwrap();
    stock.insert(HELMET.to_owned(), 1);
    stock.insert(STEEL.to_owned(), 9);
    m.worn.insert((STOCK, HELMET.to_owned()), 1);
    assert_eq!(camp.order_smith(HELMET, false, 1), 1);
    let mut board = Vec::new();
    camp.plan_smith_orders(&m, &mut board);
    let Some(Detail::Prepare { recipe, .. }) = board.first().map(|job| &job.detail) else {
        panic!("expected a repair job")
    };
    assert_eq!(
        recipe.inputs,
        vec![(HELMET.to_owned(), 1), (STEEL.to_owned(), 4)]
    );
}

#[test]
fn colony_managers_order_smithy_work_and_others_do_not() {
    let mut camp = Camp::new(7, "Test", CENTER);
    for (player, rank) in [(8, Rank::Officer), (9, Rank::Friend), (10, Rank::Hostile)] {
        assert!(camp.permissions.set_rank(player, rank));
    }
    assert!(camp.may_order_smithy(7) && camp.may_order_smithy(8));
    camp.permissions.set(Rank::Officer, crate::core::permissions::Action::ManageBills, false).unwrap();
    assert!(!camp.may_order_smithy(8), "smithy orders are bills");
    assert!(!camp.may_order_smithy(9) && !camp.may_order_smithy(10) && !camp.may_order_smithy(11));
}

#[test]
fn material_furniture_seats_and_shines_like_its_material() {
    let materials = MaterialData::shipped();
    let shine = |id: &str| beauty::beauty_with(id, None, &materials);
    assert_eq!(shine("foundry_settlements:jade_fence"), 10.0);
    assert_eq!(shine("foundry_settlements:jade_chair"), 15.0);
    assert_eq!(shine("foundry_settlements:silver_chair"), 10.0);
    assert!(shine("foundry_settlements:gold_wall") > shine("foundry_settlements:steel_wall"));
    for chair in [
        "foundry_settlements:chair",
        "foundry_settlements:silver_chair",
        "foundry_settlements:steel_chair",
    ] {
        assert!(
            recreation::is_chair(chair) && placement::has_facing(chair),
            "{chair}"
        );
    }
    assert!(!recreation::is_chair(
        "foundry_settlements:jade_dining_table"
    ));
    let mut m = Mock::default();
    m.blocks.insert(
        [1, 64, 1],
        BlockView::Block {
            id: "foundry_settlements:jade_chair".into(),
            mature: false,
        },
    );
    assert_eq!(recreation::Grounds::scan(CENTER, 4, &m).chairs.len(), 1);
}

#[test]
fn metal_and_jade_blocks_never_burn_in_a_raid_fire() {
    let mut m = Mock::default();
    m.material_rows = std::sync::Arc::new(MaterialData::shipped());
    let camp = camp_with(0, &mut m);
    let at = [3, 64, 3];
    let mut flam = |id: &str| {
        m.blocks.insert(
            at,
            BlockView::Block {
                id: id.into(),
                mature: false,
            },
        );
        camp.flam_at(&m, at)
    };
    assert!(
        flam("foundry_settlements:shingles") > 0.0,
        "the control burns"
    );
    for block in [
        "minecraft:gold_block",
        "foundry_settlements:gold_wall",
        "foundry_settlements:steel_fence",
        "foundry_settlements:jade_chair",
        "foundry_settlements:silver_dining_table",
    ] {
        assert_eq!(flam(block), 0.0, "{block}");
    }
    for name in ["gold", "steel"] {
        let sculpture = sculpture_materials::resolve(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(
            fire_materials::sculpture_with_data(&sculpture, &MaterialData::shipped()),
            None,
            "{name}"
        );
    }
}
