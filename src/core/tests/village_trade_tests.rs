//! Colonists trading with villagers and wandering traders within the trade limits.

use super::*;
use crate::core::events::Guest;
use crate::core::traders::TradeLimit;
use crate::core::village_trade::{Deal, Merchant};

const VILLAGER: u128 = 900;
const EMERALD: &str = "minecraft:emerald";
const GLASS: &str = "minecraft:glass";
const WHEAT: &str = "minecraft:wheat";

fn deal(cost: (&str, u32), result: (&str, u32), left: u32) -> Deal {
    Deal {
        index: 0,
        cost_a: (cost.0.into(), cost.1),
        cost_b: None,
        result: (result.0.into(), result.1),
        left,
    }
}

/// A camp with one stockpile and a merchant three blocks from its middle.
fn village(deals: Vec<Deal>) -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let pos = [3.5, 64.0, 0.5];
    m.merchants.push(Merchant {
        uuid: VILLAGER,
        pos,
        deals,
    });
    m.guests.insert(VILLAGER, pos);
    (camp, m)
}

fn limit(camp: &mut Camp, item: &str, buy_to: Option<u32>, sell_to: Option<u32>) {
    camp.trade
        .limits
        .insert(item.into(), TradeLimit { buy_to, sell_to });
}

fn planned(camp: &Camp, m: &Mock) -> usize {
    let mut board = Vec::new();
    camp.plan_village_trade(m, &mut board);
    board.len()
}

#[test]
fn a_colonist_buys_needed_goods_from_a_villager_and_counts_the_use() {
    let (mut camp, mut m) = village(vec![deal((EMERALD, 1), (GLASS, 3), 2)]);
    limit(&mut camp, GLASS, Some(4), None);
    stock(&mut m, EMERALD, 2);
    assert!(
        run(&mut camp, &mut m, 2000, |_, m| in_stock(m, GLASS) > 0),
        "{:?}",
        camp.rt.backoff
    );
    assert_eq!(
        (
            in_stock(&m, GLASS),
            in_stock(&m, EMERALD),
            m.merchants[0].deals[0].left
        ),
        (3, 1, 1)
    );
    run(&mut camp, &mut m, 200, |_, _| false);
    assert_eq!(
        m.merchants[0].deals[0].left, 1,
        "another three panes would pass the target"
    );
}

#[test]
fn a_colonist_sells_only_the_surplus_over_the_reserve_for_emeralds() {
    let (mut camp, mut m) = village(vec![deal((WHEAT, 20), (EMERALD, 1), 5)]);
    limit(&mut camp, WHEAT, None, Some(10));
    stock(&mut m, WHEAT, 29);
    assert_eq!(
        planned(&camp, &m),
        0,
        "nine over the reserve is less than the lot"
    );
    stock(&mut m, WHEAT, 1);
    assert!(camp.village_exchange(&mut m, VILLAGER, WHEAT, 20, false));
    assert_eq!(
        (
            in_stock(&m, WHEAT),
            in_stock(&m, EMERALD),
            m.merchants[0].deals[0].left
        ),
        (10, 1, 4)
    );
}

#[test]
fn the_payment_reserve_an_empty_offer_and_a_lack_of_need_stop_a_trade() {
    let (mut camp, mut m) = village(vec![deal((EMERALD, 1), (GLASS, 3), 1)]);
    stock(&mut m, EMERALD, 5);
    assert_eq!(planned(&camp, &m), 0, "no limit asks for anything");
    limit(&mut camp, GLASS, Some(8), None);
    limit(&mut camp, EMERALD, None, Some(5));
    assert_eq!(planned(&camp, &m), 0, "the five emeralds are kept");
    stock(&mut m, EMERALD, 1);
    assert_eq!(planned(&camp, &m), 1);
    m.merchants[0].deals[0].left = 0;
    assert_eq!(planned(&camp, &m), 0);
    assert!(!camp.village_exchange(&mut m, VILLAGER, GLASS, 3, true));
    assert_eq!((in_stock(&m, EMERALD), in_stock(&m, GLASS)), (6, 0));
}

#[test]
fn the_colony_visitors_are_not_village_merchants() {
    let (mut camp, mut m) = village(vec![deal((EMERALD, 1), (GLASS, 3), 1)]);
    stock(&mut m, EMERALD, 2);
    limit(&mut camp, GLASS, Some(8), None);
    assert_eq!(planned(&camp, &m), 1);
    camp.trade.guests.push(Guest {
        uuid: VILLAGER,
        ..Guest::default()
    });
    assert_eq!(planned(&camp, &m), 0);
}

#[test]
fn a_farming_colony_does_not_sell_its_seed_reserve_to_a_villager() {
    let potato = "minecraft:potato";
    let (mut camp, mut m) = village(vec![deal((potato, 26), (EMERALD, 1), 5)]);
    limit(&mut camp, potato, None, Some(0));
    stock(&mut m, potato, 26);
    assert_eq!(planned(&camp, &m), 1, "no field, no reserve");
    camp.add_zone(ZoneKind::Farm, [6, 63, 6], [8, 63, 8])
        .unwrap();
    assert_eq!(planned(&camp, &m), 0, "four are kept for planting");
    stock(&mut m, potato, 30);
    assert_eq!(planned(&camp, &m), 1);
}

#[test]
fn a_limit_set_without_a_window_starts_a_villager_purchase() {
    let (mut camp, mut m) = village(vec![deal((EMERALD, 1), (GLASS, 3), 2)]);
    stock(&mut m, EMERALD, 2);
    assert_eq!(planned(&camp, &m), 0);
    camp.set_trade_limit(GLASS, true, 4);
    assert_eq!(planned(&camp, &m), 1);
    let limit = camp.set_trade_limit(GLASS, false, 9);
    assert_eq!((limit.buy_to, limit.sell_to), (Some(4), Some(9)));
}
