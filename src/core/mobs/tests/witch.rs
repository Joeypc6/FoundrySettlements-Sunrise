//! `mobs_tests::witch`.

use std::collections::BTreeMap;

use crate::core::animals::mobrules::{Behaviour, MobRule, Reason, TAG_HOSTILE};
use crate::core::mobs::{TAG_RAID, TAG_VISITOR};
use crate::core::mobs::seller::{Held, Refusal, SLOTS, SellerData, settle};
use crate::core::mobs::witch::*;
use crate::core::traders::{EMERALD, Kind, Offer, buy_price, sell_price, value};

const EYE: &str = "minecraft:spider_eye";

fn pool() -> Vec<Offer> {
    [("minecraft:redstone", 8), (EYE, 4), ("foundry_settlements:herbal_medicine", 1)]
        .map(|(item, lot)| Offer { item: item.into(), lot, left: 4 })
        .to_vec()
}

fn witch(stock: Vec<Offer>) -> SellerData {
    SellerData { kind: KIND.into(), currency: EMERALD.into(), buys: vec![EYE.into()], stock, purse: 100, ..Default::default() }
}

fn inventory(item: &str, count: u32) -> Vec<Option<Held>> {
    let mut slots = vec![Some(Held { item: item.into(), count, plain: true })];
    slots.resize(SLOTS as usize, None);
    slots
}

#[test]
fn only_a_neutral_untagged_witch_trades() {
    let neutral = MobRule { behaviour: Some(Behaviour::Neutral), ..Default::default() };
    let vanilla = MobRule { behaviour: Some(Behaviour::Vanilla), ..Default::default() };
    assert!(trades(Some(&neutral), None, false, false));
    assert!(!trades(Some(&neutral), None, true, false), "a raid witch");
    assert!(!trades(Some(&neutral), Some(&vanilla), false, false), "switched to vanilla");
    assert!(!trades(None, None, false, false));
}

#[test]
fn event_patrol_and_reinforcement_witches_are_hostile() {
    for reason in [Reason::Event, Reason::Patrol, Reason::Reinforcement] {
        assert!(hostile_spawn(reason), "{reason:?}");
    }
    for reason in [Reason::Natural, Reason::ChunkGeneration, Reason::Spawner, Reason::Structure, Reason::MobSummoned, Reason::Other] {
        assert!(!hostile_spawn(reason), "{reason:?}");
    }
}

#[test]
fn stock_is_rolled_from_uuid_and_day_within_the_pool_and_purse() {
    assert_eq!(roll(&pool(), [60, 150], 7, 4), roll(&pool(), [60, 150], 7, 4));
    let mut seen = std::collections::BTreeSet::new();
    for day in 0..200 {
        let (stock, purse) = roll(&pool(), [60, 150], 7, day);
        assert!((60..=150).contains(&purse));
        assert_eq!(stock.len(), 3);
        for (got, row) in stock.iter().zip(pool()) {
            assert_eq!((&got.item, got.lot), (&row.item, row.lot));
            assert!((1..=row.left).contains(&got.left));
        }
        seen.insert((stock[0].left, purse));
    }
    assert!(seen.len() > 10, "the day changes the roll");
    assert_ne!(roll(&pool(), [60, 150], 7, 4), roll(&pool(), [60, 150], 8, 4));
    assert_eq!(roll(&[], [5, 5], 1, 1), (Vec::new(), 5));
}

#[test]
fn she_restocks_every_three_days_and_day_zero_is_not_never() {
    assert!(restock_due(0, 0));
    assert!(!restock_due(stamp(0), 0));
    assert!(!restock_due(stamp(10), 12));
    assert!(restock_due(stamp(10), 13));
    assert!(!restock_due(stamp(10), 2), "a clock set back keeps the stock");
}

#[test]
fn provocation_closes_her_for_one_day_and_never_shortens() {
    let mut data = witch(Vec::new());
    provoke(&mut data, 100);
    assert!(is_provoked(data.closed_until, 100 + PROVOKE_TICKS - 1));
    assert!(!is_provoked(data.closed_until, 100 + PROVOKE_TICKS));
    let until = data.closed_until;
    provoke(&mut data, 0);
    assert_eq!(data.closed_until, until);
}

#[test]
fn spider_eyes_trade_both_ways_with_rounding() {
    let data = witch(vec![Offer { item: EYE.into(), lot: 4, left: 2 }]);
    assert_eq!((data.charge(EYE, 1), data.charge(EYE, 8)), (Some(1), Some(5)));
    assert_eq!((data.pay(EYE, 4), data.pay(EYE, 5), data.pay(EYE, 20)), (Some(0), Some(1), Some(4)));
    let max = BTreeMap::from([(EYE.to_owned(), 64), (EMERALD.to_owned(), 64)]);

    let bought = settle(&data, &BTreeMap::from([(EYE.to_owned(), 8)]), &inventory(EMERALD, 10), &max).unwrap();
    assert_eq!((bought.data.purse, bought.data.stock_count(EYE)), (105, 0));

    let sold = settle(&data, &BTreeMap::from([(EYE.to_owned(), -5)]), &inventory(EYE, 5), &max).unwrap();
    assert_eq!(sold.data.purse, 99);
    let short = BTreeMap::from([(EYE.to_owned(), -4)]);
    assert_eq!(settle(&data, &short, &inventory(EYE, 4), &max), Err(Refusal::PaysNothing));
}

#[test]
fn the_new_values_price_her_goods_and_open_them_to_caravans() {
    for (item, v) in [(EYE, 4), ("minecraft:sugar", 3), ("minecraft:brown_mushroom", 3), ("minecraft:red_mushroom", 3), ("foundry_settlements:healing_herb", 4)] {
        assert_eq!(value(item), Some(v), "{item}");
    }
    assert_eq!((sell_price(EYE, 5, 1), buy_price(EYE, 4, 1)), (Some(1), Some(3)));
}

#[test]
fn the_shipped_row_is_usable_and_priced() {
    let shipped: ::serde_json::Value = ::serde_json::from_str(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap();
    let def: crate::core::mobs::seller::SellerDef = ::serde_json::from_value(shipped["values"][KIND].clone()).unwrap();
    let data = def.clone().seed(KIND, 1);
    assert!(data.usable());
    assert_eq!(def.buys, ["minecraft:brown_mushroom", "minecraft:red_mushroom", EYE, "foundry_settlements:healing_herb"]);
    for item in data.goods() {
        assert!(value(&item).is_some(), "{item}");
    }
}

#[test]
fn only_bulk_and_exotic_caravans_accept_her_goods() {
    for kind in [Kind::Bulk, Kind::Combat, Kind::Exotic, Kind::Slaver, Kind::TaxCollector] {
        for item in [EYE, "minecraft:sugar", "minecraft:brown_mushroom", "minecraft:red_mushroom", "foundry_settlements:healing_herb"] {
            assert_eq!(kind.accepts_item(item), matches!(kind, Kind::Bulk | Kind::Exotic), "{kind:?} {item}");
        }
    }
}

#[test]
fn raid_and_hostile_tags_both_mark_a_witch_hostile() {
    assert!(hostile_tagged(|t| t == TAG_HOSTILE));
    assert!(hostile_tagged(|t| t == TAG_RAID), "a raid witch saved before this update");
    assert!(!hostile_tagged(|t| t == TAG_VISITOR));
}
