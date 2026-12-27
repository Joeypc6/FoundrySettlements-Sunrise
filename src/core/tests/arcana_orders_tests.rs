use super::*;
use crate::core::arcana_orders::{BOTTLE, LAPIS, POTION, POWDER, WART, enchants_for};
use crate::core::jobs::{Detail, Job};

const STAND: Pos = [7, 64, 9];
const TABLE: Pos = [12, 64, 9];
const MELON: &str = "minecraft:glistering_melon_slice";
const SWORD: &str = "minecraft:iron_sword";

fn block(m: &mut Mock, at: Pos, id: &str) {
    m.blocks.insert(
        at,
        BlockView::Block {
            id: id.into(),
            mature: false,
        },
    );
}

fn world() -> (Mock, Camp) {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    for x in 0..=20 {
        for z in 0..=20 {
            block(&mut m, [x, 63, z], "minecraft:stone");
        }
    }
    (m, camp)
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
    camp.plan_arcana_orders(m, &mut board);
    board
}

#[test]
fn arcana_orders_save_and_old_saves_have_none() {
    let (_, mut camp) = world();
    assert_eq!(camp.order_brew("healing", 99), 16);
    assert_eq!(camp.order_brew("dirt", 1), 0);
    assert_eq!(camp.order_enchant(SWORD, 2, 1), 1);
    assert_eq!(camp.order_enchant("minecraft:dirt", 1, 1), 0);
    let mut v = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back.arcana, camp.arcana);
    v.as_object_mut().unwrap().remove("arcana");
    let old: Camp = serde_json::from_value(v).unwrap();
    assert!(old.arcana.is_empty());
}

#[test]
fn brewing_needs_a_real_stand_and_water() {
    let (mut m, mut camp) = world();
    stock_up(&mut m, &[(BOTTLE, 3), (WART, 1), (MELON, 1), (POWDER, 1)]);
    camp.order_brew("healing", 1);
    assert!(plan(&mut camp, &m).is_empty(), "no stand");
    block(&mut m, STAND, "minecraft:brewing_stand");
    assert!(plan(&mut camp, &m).is_empty(), "no water");
    block(&mut m, [8, 63, 9], "minecraft:water");
    let board = plan(&mut camp, &m);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].at, STAND);
    let Detail::Prepare { recipe, .. } = &board[0].detail else {
        panic!("expected a brew step")
    };
    assert_eq!((recipe.output.as_str(), recipe.count), (POTION, 3));
}

#[test]
fn brewing_sees_water_that_reads_as_air() {
    let (mut m, mut camp) = world();
    stock_up(&mut m, &[(BOTTLE, 3), (WART, 1), (MELON, 1), (POWDER, 1)]);
    camp.order_brew("healing", 1);
    block(&mut m, STAND, "minecraft:brewing_stand");
    m.wet.insert([8, 63, 9]);
    assert_eq!(plan(&mut camp, &m).len(), 1);
}

#[test]
fn enchanting_higher_tiers_need_bookshelves() {
    let (mut m, mut camp) = world();
    stock_up(&mut m, &[(SWORD, 1), (LAPIS, 3)]);
    camp.order_enchant(SWORD, 2, 1);
    block(&mut m, TABLE, "minecraft:enchanting_table");
    assert!(plan(&mut camp, &m).is_empty(), "no bookshelves");
    for x in -2..=2 {
        block(
            &mut m,
            [TABLE[0] + x, TABLE[1], TABLE[2] + 2],
            "minecraft:bookshelf",
        );
    }
    assert_eq!(plan(&mut camp, &m).len(), 1);
}

#[test]
fn changed_gear_is_never_planned_for_the_table() {
    let (mut m, mut camp) = world();
    block(&mut m, TABLE, "minecraft:enchanting_table");
    stock_up(&mut m, &[(SWORD, 1), (LAPIS, 1)]);
    m.patterned_stored.insert((STOCK, SWORD.to_owned()), 1);
    camp.order_enchant(SWORD, 1, 1);
    assert!(plan(&mut camp, &m).is_empty(), "the only sword is already changed");
    stock_up(&mut m, &[(SWORD, 1)]);
    assert_eq!(plan(&mut camp, &m).len(), 1);
}

#[test]
fn a_mace_can_be_ordered_for_the_table() {
    let (_, mut camp) = world();
    assert_eq!(camp.order_enchant("minecraft:mace", 3, 1), 1);
    assert_eq!(enchants_for("minecraft:mace", 3), vec![("minecraft:density", 4), ("minecraft:unbreaking", 3)]);
}

#[test]
fn a_colonist_brews_and_enchants_until_the_orders_are_done() {
    let (mut m, mut camp) = world();
    block(&mut m, STAND, "minecraft:brewing_stand");
    block(&mut m, [8, 63, 9], "minecraft:water");
    block(&mut m, TABLE, "minecraft:enchanting_table");
    stock_up(
        &mut m,
        &[
            (BOTTLE, 6),
            (WART, 2),
            (MELON, 2),
            (POWDER, 1),
            (SWORD, 1),
            (LAPIS, 1),
        ],
    );
    camp.order_brew("healing", 2);
    camp.order_enchant(SWORD, 1, 1);
    let done = run(&mut camp, &mut m, 12000, |c, m| {
        c.arcana.brews.is_empty()
            && c.arcana.enchants.is_empty()
            && in_stock(m, POTION) == 6
            && in_stock(m, SWORD) == 1
    });
    assert!(
        done,
        "{:?} {:?} {}",
        camp.arcana, m.containers[&STOCK], camp.colonists[0].status
    );
    assert_eq!(camp.arcana.fuel, 18, "one powder fuels twenty brews");
    assert_eq!(enchants_for(SWORD, 1), vec![("minecraft:sharpness", 1)]);
}
