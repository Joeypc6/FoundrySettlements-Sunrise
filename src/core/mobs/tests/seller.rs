//! `mobs_tests::seller`.

use std::collections::BTreeMap;

use crate::core::mobs::seller::*;
use crate::core::screens::{Click, Screen, click_needs};
use crate::core::traders::{Act as Deal, EMERALD, SILVER, Offer, buy_price, sell_price, value};
use crate::core::ui::build::{Targets, resolve};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::paper::Row;
use crate::core::ui::view::{Body, View};

const GOLD: &str = "minecraft:gold_ingot";
const WHEAT: &str = "minecraft:wheat";
const CHEST: &str = "minecraft:chest";
const SCULPTURE: &str = "foundry_settlements:sculpture_small";
const IRON: &str = "minecraft:iron_ingot";
const COBBLE: &str = "minecraft:cobblestone";

fn offer(item: &str, lot: u32, left: u32) -> Offer {
    Offer { item: item.to_owned(), lot, left }
}

fn seller(currency: &str, stock: Vec<Offer>, buys: &[&str]) -> SellerData {
    SellerData { kind: "minecraft:witch".into(), currency: currency.into(), buys: buys.iter().map(|b| b.to_string()).collect(), stock, purse: 100, ..Default::default() }
}

fn cart(entries: &[(&str, i32)]) -> BTreeMap<String, i32> {
    entries.iter().map(|(i, q)| (i.to_string(), *q)).collect()
}

fn plain(item: &str, count: u32) -> Option<Held> {
    Some(Held { item: item.into(), count, plain: true })
}

fn inventory(stacks: &[Option<Held>]) -> Vec<Option<Held>> {
    let mut slots = stacks.to_vec();
    slots.resize(SLOTS as usize, None);
    slots
}

fn stacks(max: &[(&str, u32)]) -> BTreeMap<String, u32> {
    max.iter().map(|(i, n)| (i.to_string(), *n)).collect()
}

fn after(slots: &[Option<Held>], deal: &Settlement) -> Vec<Option<Held>> {
    let mut out = slots.to_vec();
    for (slot, stack) in &deal.writes {
        out[*slot as usize] = stack.as_ref().map(|(item, count)| Held { item: item.clone(), count: *count, plain: true });
    }
    out
}

#[test]
fn money_and_goods_are_conserved_both_ways() {
    for currency in [SILVER, GOLD] {
        let data = seller(currency, vec![offer(IRON, 8, 2)], &[WHEAT]);
        let slots = inventory(&[plain(currency, 400), plain(WHEAT, 64)]);
        let max = stacks(&[(IRON, 64), (currency, 64)]);
        for (deal_cart, iron, wheat) in [(cart(&[(IRON, 5)]), 5i64, 0i64), (cart(&[(WHEAT, -40)]), 0, -40)] {
            let deal = settle(&data, &deal_cart, &slots, &max).unwrap();
            let now = after(&slots, &deal);
            let player = i64::from(plain_count(&now, currency));
            assert_eq!(player + i64::from(deal.data.purse), 400 + 100, "{currency}");
            assert_eq!(i64::from(plain_count(&now, IRON)), iron);
            assert_eq!(i64::from(plain_count(&now, WHEAT)), 64 + wheat);
            assert_eq!(i64::from(deal.data.stock_count(IRON)), 16 - iron);
            assert_eq!(deal.data.rev, 1);
        }
    }
}

#[test]
fn a_mixed_cart_settles_the_difference() {
    let data = seller(SILVER, vec![offer(IRON, 1, 10)], &[WHEAT]);
    let slots = inventory(&[plain(SILVER, 10), plain(WHEAT, 64)]);
    let (charge, pay) = data.quote(&cart(&[(IRON, 2), (WHEAT, -30)])).unwrap();
    let deal = settle(&data, &cart(&[(IRON, 2), (WHEAT, -30)]), &slots, &stacks(&[(IRON, 64), (SILVER, 64)])).unwrap();
    let now = after(&slots, &deal);
    assert_eq!(i64::from(plain_count(&now, SILVER)), 10 - i64::from(charge) + i64::from(pay));
    assert_eq!(i64::from(deal.data.purse), 100 + i64::from(charge) - i64::from(pay));
}

#[test]
fn silver_prices_equal_the_caravans_at_level_one() {
    let data = seller(SILVER, Vec::new(), &[]);
    for item in [WHEAT, IRON, CHEST, "minecraft:red_bed", SCULPTURE, "minecraft:iron_sword", GOLD, "minecraft:diamond", "minecraft:cobblestone"] {
        for n in 1..=500 {
            assert_eq!(data.charge(item, n), buy_price(item, n, 1), "buy {n} {item}");
            assert_eq!(data.pay(item, n), sell_price(item, n, 1), "sell {n} {item}");
        }
    }
}

#[test]
fn gold_carries_the_margins_and_nothing_turns_a_profit() {
    let silver = seller(SILVER, Vec::new(), &[]);
    let gold = seller(GOLD, Vec::new(), &[]);
    assert_eq!(gold.charge(IRON, 100), Some(70));
    assert_eq!(gold.pay(IRON, 100), Some(30));
    let units = |data: &SellerData, money: u32| u64::from(money) * u64::from(if data.currency == SILVER { 1 } else { value(GOLD).unwrap() });
    for item in [WHEAT, IRON, CHEST, SCULPTURE, "minecraft:diamond", "minecraft:cobblestone"] {
        for n in 1..=200 {
            for from in [&silver, &gold] {
                for to in [&silver, &gold] {
                    assert!(units(to, to.pay(item, n).unwrap()) <= units(from, from.charge(item, n).unwrap()), "{n} {item} {} -> {}", from.currency, to.currency);
                }
            }
        }
    }
}

#[test]
fn a_missing_price_rule_is_140_and_60_and_a_low_charge_is_unusable() {
    let data: SellerData = serde_json::from_str(r#"{"currency":"foundry_settlements:silver","buys":["foundry_settlements:sculpture_small"]}"#).unwrap();
    assert_eq!(data.price, PriceRule { charge_pct: 140, pay_pct: 60 });
    assert!(data.usable());
    for (charge_pct, usable) in [(0, false), (65, false), (66, true)] {
        let mut d = data.clone();
        d.price.charge_pct = charge_pct;
        assert_eq!(d.usable(), usable, "{charge_pct}");
    }
    let mut free = data;
    free.price.charge_pct = 0;
    free.stock = vec![offer(IRON, 1, 1)];
    assert_eq!(free.quote(&cart(&[(IRON, 1)])), Err(Refusal::Unusable));
    let empty: SellerData = serde_json::from_str("{}").unwrap();
    assert!(!empty.usable());
    assert_eq!(empty.quote(&cart(&[(IRON, 1)])), Err(Refusal::Unusable));
}

#[test]
fn every_shipped_seller_is_usable_and_lists_only_priced_items() {
    let file: serde_json::Value = serde_json::from_str(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap();
    let rows = file["values"].as_object().unwrap();
    assert!(rows.contains_key("minecraft:witch") && rows.contains_key("minecraft:piglin"));
    for (kind, row) in rows {
        let def: SellerDef = serde_json::from_value(row.clone()).unwrap();
        assert!(def.purse[0] <= def.purse[1]);
        let [lo, hi] = def.purse;
        for roll in [0, 1, u64::MAX] {
            let data = def.clone().seed(kind, roll);
            assert!(data.usable(), "{kind}");
            assert!((lo..=hi).contains(&data.purse));
            assert!(data.stock.iter().map(|o| &o.item).chain(&data.buys).all(|i| worth(i).is_some()), "{kind}");
        }
    }
}

#[test]
fn zero_pay_books_and_the_currency_are_refused() {
    let book = "minecraft:enchanted_book";
    let potion = "minecraft:potion";
    let data = seller(SILVER, vec![offer(book, 1, 1), offer("minecraft:enchanted_book#minecraft:mending=1", 1, 1), offer(potion, 1, 1)], &["minecraft:cobblestone", book, SILVER]);
    let slots = inventory(&[plain("minecraft:cobblestone", 64), plain(SILVER, 64), plain(book, 1)]);
    let max = stacks(&[(SILVER, 64), (book, 1), (potion, 1)]);
    let sell = |c| settle(&data, &c, &slots, &max).map(|_| ());
    assert_eq!(sell(cart(&[("minecraft:cobblestone", -1)])), Err(Refusal::PaysNothing));
    for item in [book, "minecraft:enchanted_book#minecraft:mending=1", potion] {
        assert_eq!(sell(cart(&[(item, 1)])), Err(Refusal::NotTraded), "{item}");
    }
    assert_eq!(sell(cart(&[(book, -1)])), Err(Refusal::NotTraded));
    assert_eq!(sell(cart(&[(SILVER, -1)])), Err(Refusal::NotTraded));
    assert!(data.goods().iter().all(|g| !needs_components(g) && g != SILVER));
}

#[test]
fn only_plain_stacks_count() {
    let data = seller(SILVER, Vec::new(), &[WHEAT]);
    let named = Some(Held { item: WHEAT.into(), count: 64, plain: false });
    let slots = inventory(&[named.clone(), plain(WHEAT, 10)]);
    assert_eq!(settle(&data, &cart(&[(WHEAT, -20)]), &slots, &stacks(&[(SILVER, 64)])), Err(Refusal::Missing));
    let deal = settle(&data, &cart(&[(WHEAT, -10)]), &slots, &stacks(&[(SILVER, 64)])).unwrap();
    assert!(deal.writes.iter().all(|(slot, _)| *slot != 0));
}

#[test]
fn delivery_keeps_to_every_max_stack_size() {
    for max in [1u32, 16, 64] {
        let data = seller(SILVER, vec![offer(IRON, 1, 200)], &[]);
        let n = max + max / 2 + 1;
        let money = vec![plain(SILVER, 1024); 4];
        let empty_handed = inventory(&money);
        let deal = settle(&data, &cart(&[(IRON, n as i32)]), &empty_handed, &stacks(&[(IRON, max)])).unwrap();
        let now = after(&empty_handed, &deal);
        assert_eq!(plain_count(&now, IRON), n);
        assert!(now.iter().flatten().filter(|h| h.item == IRON).all(|h| h.count <= max), "{max}");

        let mut part = money;
        part.push(plain(IRON, max.div_ceil(2)));
        let part = inventory(&part);
        let deal = settle(&data, &cart(&[(IRON, n as i32)]), &part, &stacks(&[(IRON, max)])).unwrap();
        let now = after(&part, &deal);
        assert_eq!(plain_count(&now, IRON), n + max.div_ceil(2));
        assert_eq!(now[4].as_ref().unwrap().count, max, "the part stack fills first");
        assert!(now.iter().flatten().filter(|h| h.item == IRON).all(|h| h.count <= max), "{max}");
    }
    let data = seller(SILVER, vec![offer(IRON, 1, 1)], &[]);
    assert_eq!(settle(&data, &cart(&[(IRON, 1)]), &inventory(&[plain(SILVER, 64)]), &BTreeMap::new()), Err(Refusal::Unusable));
}

#[test]
fn a_full_inventory_changes_nothing_unless_the_payment_frees_a_slot() {
    let data = seller(SILVER, vec![offer(COBBLE, 1, 64)], &[]);
    let max = stacks(&[(COBBLE, 64)]);
    let mut full = vec![plain("minecraft:dirt", 64); SLOTS as usize];
    full[0] = plain(SILVER, 64);
    assert_eq!(settle(&data, &cart(&[(COBBLE, 2)]), &full, &max), Err(Refusal::Full));
    full[0] = plain(SILVER, 2);
    let deal = settle(&data, &cart(&[(COBBLE, 1)]), &full, &max).unwrap();
    assert_eq!(deal.writes, vec![(0, Some((COBBLE.to_owned(), 1)))]);
}

#[test]
fn money_stock_and_overflow_refusals() {
    let data = seller(SILVER, vec![offer(IRON, 4, 1)], &[IRON]);
    let max = stacks(&[(IRON, 64), (SILVER, 64)]);
    let settle_with = |c, slots: &[Option<Held>]| settle(&data, &c, slots, &max).map(|_| ());
    assert_eq!(settle_with(cart(&[]), &inventory(&[])), Err(Refusal::Empty));
    assert_eq!(settle_with(cart(&[(IRON, 1)]), &inventory(&[])), Err(Refusal::NoMoney));
    assert_eq!(settle_with(cart(&[(IRON, 5)]), &inventory(&[plain(SILVER, 64)])), Err(Refusal::SoldOut));
    assert_eq!(settle_with(cart(&[(IRON, -64)]), &inventory(&[plain(IRON, 8)])), Err(Refusal::Missing));
    let mut poor = data.clone();
    poor.purse = 0;
    assert_eq!(settle(&poor, &cart(&[(IRON, -8)]), &inventory(&[plain(IRON, 8)]), &max), Err(Refusal::PoorSeller));
    let apple = "minecraft:enchanted_golden_apple";
    assert_eq!(seller(SILVER, Vec::new(), &[apple]).quote(&cart(&[(apple, -i32::MAX)])), Err(Refusal::Overflow));
    let mut rich = data.clone();
    rich.purse = u32::MAX;
    assert_eq!(settle(&rich, &cart(&[(IRON, 4)]), &inventory(&[plain(SILVER, 100)]), &max), Err(Refusal::Overflow));
}

#[test]
fn adjust_stays_within_stock_and_plain_items() {
    let data = seller(SILVER, vec![offer(IRON, 4, 2)], &[WHEAT]);
    let slots = inventory(&[plain(WHEAT, 12), plain(IRON, 5)]);
    let mut c = BTreeMap::new();
    adjust(&data, &mut c, &slots, IRON, 1_000_000);
    assert_eq!(c.get(IRON), Some(&8));
    adjust(&data, &mut c, &slots, IRON, -1_000_000);
    assert_eq!(c.get(IRON), None, "it does not buy iron back");
    adjust(&data, &mut c, &slots, WHEAT, -1_000_000);
    assert_eq!(c.get(WHEAT), Some(&-12));
    adjust(&data, &mut c, &slots, WHEAT, 1_000_000);
    assert_eq!(c.get(WHEAT), None);
    adjust(&data, &mut c, &slots, "minecraft:diamond", 1);
    assert!(c.is_empty());
}

#[test]
fn restock_bumps_rev() {
    let mut data = seller(SILVER, Vec::new(), &[]);
    data.restock(vec![offer(IRON, 1, 1)], 7, 3);
    assert_eq!((data.rev, data.purse, data.rolled_day, data.stock_count(IRON)), (1, 7, 3, 1));
}

fn window(data: &SellerData, c: &BTreeMap<String, i32>, slots: &[Option<Held>]) -> (View, Targets) {
    crate::core::ui::sheet::seller_view(Screen::Seller { mob: 5 }, data, c, slots, 9, 0)
}

fn trade_rows(view: &View) -> Vec<(String, u32)> {
    let Body::Trade(paper) = &view.body else { panic!("not a trade body") };
    paper.rows.iter().filter_map(|r| match r { Row::Trade { icon, trader, .. } => Some((icon.clone(), *trader)), _ => None }).collect()
}

#[test]
fn rows_keep_their_place_when_sold_out() {
    let slots = inventory(&[]);
    let full = seller(SILVER, vec![offer(IRON, 4, 1), offer(CHEST, 1, 1)], &[WHEAT, IRON]);
    let sold = seller(SILVER, vec![offer(IRON, 4, 0), offer(CHEST, 1, 1)], &[WHEAT, IRON]);
    let names = |d| trade_rows(&window(d, &BTreeMap::new(), &slots).0).into_iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(names(&full), vec![IRON.to_owned(), CHEST.to_owned(), WHEAT.to_owned()]);
    assert_eq!(names(&full), names(&sold));
    assert_eq!(trade_rows(&window(&sold, &BTreeMap::new(), &slots).0)[0].1, 0);
}

#[test]
fn a_press_resolves_only_to_drawn_rows_and_needs_no_colony_rank() {
    let data = seller(SILVER, vec![offer(IRON, 4, 1)], &[]);
    let (view, targets) = window(&data, &BTreeMap::new(), &inventory(&[plain(SILVER, 9)]));
    assert_eq!(view.hidden_tabs, u32::MAX);
    let row = targets.rows.iter().position(|c| matches!(c, Click::Seller(Deal::AdjustItem { .. }))).unwrap() as u16;
    let step = |r: u16, op: u16| resolve(&targets, Id::new(Act::TradeStep, r * 8 + op));
    assert_eq!(step(row, 3), Some(Click::Seller(Deal::AdjustItem { item: IRON.into(), delta: 1 })));
    assert_eq!(step(row, 6), None);
    assert_eq!(step(400, 3), None);
    assert_eq!(resolve(&targets, Id::new(Act::SheetRow, 500)), None);
    assert_eq!(resolve(&targets, Id::new(Act::SheetTab, 0)), None);
    assert_eq!(resolve(&targets, Id::new(Act::Close, 0)), Some(Click::Close));
    assert_eq!(resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));
    assert!(targets.rows.iter().all(|c| click_needs(c).is_none()));
}

#[test]
fn the_caravan_window_and_accept_keep_the_colony_settlement() {
    use crate::core::screens::apply;
    use crate::core::ui::registry::{Window, shown};
    use crate::core::ui::sheet_tests::fixture;
    let mut f = fixture();
    f.camp.rt.trade.stock.insert(SILVER.into(), 1_000);
    let (view, targets) = crate::core::ui::build::view(&f.camp, Screen::Trade, f.camp.owner, &f.live, 0).unwrap();
    let hidden: Vec<_> = shown(Window::Colony, 0).filter(|(slot, _)| view.hidden_tabs & (1 << slot) != 0).map(|(_, tab)| tab.id).collect();
    assert_eq!(hidden, ["foundry:colony/infestation", "foundry:colony/power", "foundry:colony/comms", "foundry:colony/ark"]);
    assert!(targets.rows.iter().all(|c| !matches!(c, Click::Seller(_))));
    let row = targets.rows.iter().position(|c| matches!(c, Click::Trade(Deal::AdjustItem { item, .. }) if item == "minecraft:bread")).unwrap() as u16;
    for (op, delta) in [(0, -1_000_000), (1, -10), (2, -1), (3, 1), (4, 10), (5, 1_000_000)] {
        assert_eq!(resolve(&targets, Id::new(Act::TradeStep, row * 8 + op)), Some(Click::Trade(Deal::AdjustItem { item: "minecraft:bread".into(), delta })));
    }
    let purse = f.camp.trade.caravan.as_ref().unwrap().purse;
    let bread = f.camp.rt.trade.stock.get("minecraft:bread").copied().unwrap_or(0);
    apply(&mut f.camp, Screen::Trade, &Click::Trade(Deal::AdjustItem { item: "minecraft:bread".into(), delta: 8 }), false);
    apply(&mut f.camp, Screen::Trade, &Click::Trade(Deal::Accept), false);
    assert!(f.camp.trade.caravan.as_ref().unwrap().purse > purse);
    assert_eq!(f.camp.rt.trade.stock.get("minecraft:bread").copied().unwrap_or(0), bread + 8);
    assert!(f.camp.rt.trade.moves.contains(&("minecraft:bread".to_owned(), 8)));
}

#[test]
fn reach_ends_just_past_8_blocks() {
    let player = [1.0, 64.0, -3.0];
    let mob = |d: f64| [1.0, 64.0, -3.0 + d];
    assert!(in_reach(player, mob(7.999)));
    assert!(in_reach(player, mob(8.0)));
    assert!(!in_reach(player, mob(8.001)));
}

#[test]
fn the_shipped_witch_and_piglin_are_usable_with_every_item_priced() {
    let file: serde_json::Value = serde_json::from_str(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap();
    for (kind, currency) in [("minecraft:witch", SILVER), ("minecraft:piglin", "minecraft:gold_ingot")] {
        let def: SellerDef = serde_json::from_value(file["values"][kind].clone()).unwrap();
        let data = def.seed(kind, 7);
        assert!(data.usable() && data.currency == currency && !data.stock.is_empty(), "{kind}");
        for item in data.stock.iter().map(|o| &o.item).chain(&data.buys) {
            assert!(worth(item).is_some() && data.unit_prices(item).is_some(), "{kind} {item}");
        }
    }
    for item in ["minecraft:spider_eye", "minecraft:sugar", "minecraft:brown_mushroom", "minecraft:red_mushroom", "foundry_settlements:healing_herb"] {
        assert!(value(item).is_some() && worth(item) == value(item), "{item}");
    }
}

#[test]
fn an_emerald_is_a_trade_good_worth_ten_silver() {
    let data = seller(SILVER, Vec::new(), &[EMERALD]);
    assert_eq!((value(EMERALD), data.charge(EMERALD, 1), data.pay(EMERALD, 1)), (Some(10), Some(14), Some(6)));
    let slots = inventory(&[plain(EMERALD, 2)]);
    let deal = settle(&data, &cart(&[(EMERALD, -2)]), &slots, &stacks(&[(SILVER, 64)])).unwrap();
    let now = after(&slots, &deal);
    assert_eq!((plain_count(&now, EMERALD), plain_count(&now, SILVER), deal.data.purse), (0, 12, 88));
}
