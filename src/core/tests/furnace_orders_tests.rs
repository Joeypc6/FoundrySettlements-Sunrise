use super::*;
use crate::core::furnace_orders::{FurnaceSlots, Refusal};
use crate::core::jobs::{Detail, Job};

const SAND: &str = "minecraft:sand";
const GLASS: &str = "minecraft:glass";

fn recipe(kind: &str, input: &str, output: &str, m: &mut Mock) {
    m.registered_recipes.insert(
        (kind.into(), input.into()),
        Recipe {
            inputs: vec![(input.into(), 1)],
            output: output.into(),
            count: 1,
            execution: None,
        },
    );
}

fn setup(block: &str) -> (Mock, Camp, Pos) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let at = [4, 64, -4];
    m.blocks.insert(
        at,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(at, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), SAND, 10);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 4);
    recipe("smelting", SAND, GLASS, &mut m);
    match block {
        "minecraft:smoker" => camp.rt.stations = vec![at],
        "minecraft:furnace" => {
            camp.rt.stations = vec![at];
            camp.rt.smelters = vec![at];
        }
        _ => camp.rt.smelters = vec![at],
    }
    (m, camp, at)
}

fn board(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    let mut b = Vec::new();
    camp.plan_professions(m, &mut b);
    camp.plan_cooking(m, &mut b);
    b
}

#[test]
fn an_ordered_recipe_outside_food_and_ore_loads_a_furnace() {
    let (m, mut camp, _) = setup("minecraft:furnace");
    assert!(
        !board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltLoad { .. })),
        "sand is no automatic intent"
    );
    camp.order_smelt(&m, SAND, 5).unwrap();
    let b = board(&mut camp, &m);
    assert!(b.iter().any(|j| matches!(&j.detail, Detail::SmeltLoad { ore, fuel, .. } if ore == SAND && fuel == "minecraft:coal")));
}

#[test]
fn loaded_orders_count_down_and_the_ordered_input_is_not_unloaded() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    camp.note_furnace_loaded(SAND, 3);
    assert_eq!(camp.furnace_orders[0].count, 2);
    m.containers.insert(
        at,
        Counts::from([(SAND.into(), 3), ("minecraft:coal".into(), 1)]),
    );
    assert!(
        !board(&mut camp, &m).iter().any(|j| matches!(
            &j.detail,
            Detail::SmeltUnload { .. } | Detail::SmeltLoad { .. }
        )),
        "sand in the furnace is input"
    );
    camp.note_furnace_loaded(SAND, 2);
    assert!(camp.furnace_orders.is_empty());
}

#[test]
fn the_output_slot_is_emptied_whatever_it_holds() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    m.containers.insert(at, Counts::from([(GLASS.into(), 4)]));
    m.furnace_slots.insert(
        at,
        FurnaceSlots {
            output: Some((GLASS.into(), 4)),
            ..Default::default()
        },
    );
    assert!(board(&mut camp, &m)
        .iter()
        .any(|j| matches!(&j.detail, Detail::SmeltUnload { output, count: 4 } if output == GLASS)));
}

#[test]
fn a_busy_furnace_is_not_loaded_again() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    m.furnace_slots.insert(
        at,
        FurnaceSlots {
            input: Some((SAND.into(), 2)),
            ..Default::default()
        },
    );
    assert!(!board(&mut camp, &m)
        .iter()
        .any(|j| matches!(&j.detail, Detail::SmeltLoad { .. })));
}

#[test]
fn a_block_type_without_the_recipe_is_refused() {
    let (m, mut camp, _) = setup("minecraft:smoker");
    assert_eq!(
        camp.order_smelt(&m, SAND, 5),
        Err(Refusal::NoRecipe),
        "a smoker does not smelt sand"
    );
    let (m2, mut none) = {
        let mut m = Mock::default();
        let c = camp_with(1, &mut m);
        (m, c)
    };
    assert_eq!(none.order_smelt(&m2, SAND, 5), Err(Refusal::NoStation));
}

#[test]
fn smoker_and_blast_furnace_take_their_own_recipes() {
    let (mut m, mut camp, _) = setup("minecraft:smoker");
    recipe("smoking", "minecraft:kelp", "minecraft:dried_kelp", &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:kelp", 4);
    camp.order_smelt(&m, "minecraft:kelp", 4).unwrap();
    assert!(board(&mut camp, &m)
        .iter()
        .any(|j| matches!(&j.detail, Detail::CookLoad { raw, .. } if raw == "minecraft:kelp")));

    let (mut m, mut camp, _) = setup("minecraft:blast_furnace");
    recipe(
        "blasting",
        "minecraft:iron_pickaxe",
        "minecraft:iron_nugget",
        &mut m,
    );
    add(
        m.containers.get_mut(&STOCK).unwrap(),
        "minecraft:iron_pickaxe",
        1,
    );
    assert_eq!(camp.order_smelt(&m, SAND, 1), Err(Refusal::NoRecipe));
    camp.order_smelt(&m, "minecraft:iron_pickaxe", 1).unwrap();
    assert!(board(&mut camp, &m)
        .iter()
        .any(|j| matches!(&j.detail, Detail::SmeltLoad { blast: true, .. })));
}

#[test]
fn zero_withdraws_and_old_saves_load() {
    let (m, mut camp, _) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    camp.order_smelt(&m, SAND, 0).unwrap();
    assert!(camp.furnace_orders.is_empty());
    let mut v = serde_json::to_value(&camp).unwrap();
    v.as_object_mut().unwrap().remove("furnace_orders");
    let back: Camp = serde_json::from_value(v).unwrap();
    assert!(back.furnace_orders.is_empty());
}
