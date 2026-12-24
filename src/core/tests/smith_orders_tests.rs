use super::*;
use crate::core::jobs::{Detail, Job};
use crate::core::smith_orders::{NETHERITE, TEMPLATE, repair_material, upgraded};

const ANVIL: Pos = [7, 64, 9];
const TABLE: Pos = [12, 64, 9];
const PICK: &str = "minecraft:iron_pickaxe";
const IRON: &str = "minecraft:iron_ingot";
const SWORD: &str = "minecraft:diamond_sword";

fn world() -> (Mock, Camp) {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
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
    (m, camp)
}

fn block(m: &mut Mock, at: Pos, id: &str) {
    m.blocks.insert(
        at,
        BlockView::Block {
            id: id.into(),
            mature: false,
        },
    );
}

fn stock_up(m: &mut Mock, items: &[(&str, u32)]) {
    for (i, n) in items {
        *m.containers
            .get_mut(&STOCK)
            .unwrap()
            .entry((*i).to_owned())
            .or_default() += n;
    }
}

fn plan(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    camp.rt.stockpiles = vec![STOCK];
    let mut board = Vec::new();
    camp.plan_smith_orders(m, &mut board);
    board
}

#[test]
fn smith_orders_save_and_old_saves_have_none() {
    let (_, mut camp) = world();
    assert_eq!(repair_material(PICK).as_deref(), Some(IRON));
    assert_eq!(
        upgraded(SWORD).as_deref(),
        Some("minecraft:netherite_sword")
    );
    assert_eq!(camp.order_smith(PICK, false, 99), 16);
    assert_eq!(camp.order_smith(PICK, true, 1), 0);
    assert_eq!(camp.order_smith("minecraft:dirt", false, 1), 0);
    let mut v = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back.smithy, camp.smithy);
    v.as_object_mut().unwrap().remove("smithy");
    let old: Camp = serde_json::from_value(v).unwrap();
    assert!(old.smithy.is_empty());
}

#[test]
fn a_repair_needs_a_worn_piece_material_and_an_anvil() {
    let (mut m, mut camp) = world();
    stock_up(&mut m, &[(PICK, 1), (IRON, 2)]);
    camp.order_smith(PICK, false, 1);
    block(&mut m, ANVIL, "minecraft:chipped_anvil");
    assert!(plan(&mut camp, &m).is_empty(), "nothing worn");
    m.worn.insert((STOCK, PICK.to_owned()), 1);
    let board = plan(&mut camp, &m);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].at, ANVIL);
    let Detail::Prepare { recipe, .. } = &board[0].detail else {
        panic!("expected a repair step")
    };
    assert_eq!(
        recipe.inputs,
        vec![(PICK.to_owned(), 1), (IRON.to_owned(), 2)]
    );
    m.blocks.remove(&ANVIL);
    assert!(plan(&mut camp, &m).is_empty(), "no anvil");
}

#[test]
fn a_colonist_repairs_and_upgrades_until_the_orders_are_done() {
    let (mut m, mut camp) = world();
    block(&mut m, ANVIL, "minecraft:anvil");
    block(&mut m, TABLE, "minecraft:smithing_table");
    stock_up(
        &mut m,
        &[
            (PICK, 1),
            (IRON, 4),
            (SWORD, 1),
            (NETHERITE, 1),
            (TEMPLATE, 1),
        ],
    );
    m.worn.insert((STOCK, PICK.to_owned()), 1);
    camp.order_smith(PICK, false, 1);
    camp.order_smith(SWORD, true, 1);
    let done = run(&mut camp, &mut m, 12000, |c, m| {
        c.smithy.orders.is_empty()
            && in_stock(m, PICK) == 1
            && in_stock(m, "minecraft:netherite_sword") == 1
    });
    assert!(
        done,
        "{:?} {:?} {}",
        camp.smithy, m.containers[&STOCK], camp.colonists[0].status
    );
}
