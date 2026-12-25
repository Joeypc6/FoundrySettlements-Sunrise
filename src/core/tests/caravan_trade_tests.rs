use super::*;
use crate::core::camp::Known;
use crate::core::caravan::*;
use crate::core::caravan_trade::*;
use crate::core::caravan_travel;
use crate::core::permissions::{Action as PermAction, Rank};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::sites::SiteKey;
use crate::core::traders::SILVER;
use crate::core::ui::build;
use crate::core::ui::caravan::CaravanClick;

const SITE: SiteKey = SiteKey::Seed {
    set: 0,
    cx: 1,
    cz: 0,
};

fn colony_with_market(m: &mut Mock) -> (Camp, u8) {
    let mut camp = camp_with(2, m);
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    camp.rt.stockpiles = vec![STOCK];
    camp.factions.ensure(7, 50);
    let faction = camp
        .factions
        .pick_friendly(0, 1)
        .expect("a friendly faction");
    camp.known.push(Known {
        key: SITE,
        pos: [512, 0],
        faction,
        name: "Market".into(),
        ..Default::default()
    });
    (camp, faction)
}

fn draft(camp: &Camp, faction: u8) -> CaravanDraft {
    CaravanDraft {
        purpose: Purpose::Trade {
            site: Some(SITE),
            faction,
        },
        destination: [512, 64, 0],
        members: vec![camp.colonists[0].id, camp.colonists[1].id],
        ..Default::default()
    }
}

#[test]
fn orders_replace_and_withdraw_and_pack_what_is_sold() {
    let mut d = CaravanDraft::default();
    assert!(set_order(&mut d, "minecraft:leather", 8, false));
    assert!(set_order(&mut d, "minecraft:leather", 4, false));
    assert_eq!(d.trade_orders.len(), 1);
    assert_eq!(d.manifest["minecraft:leather"], 4);
    assert!(set_order(&mut d, "minecraft:leather", 0, false));
    assert!(d.trade_orders.is_empty() && d.manifest.is_empty());
    assert!(!set_order(&mut d, SILVER, 1, true));
}

#[test]
fn a_trade_caravan_needs_a_friendly_market() {
    let mut m = Mock::default();
    let (mut camp, faction) = colony_with_market(&mut m);
    let mut nowhere = draft(&camp, faction);
    nowhere.purpose = Purpose::Trade {
        site: None,
        faction,
    };
    assert_eq!(
        camp.form_caravan(None, nowhere, 0),
        Err(CaravanError::NoMarket)
    );
    camp.factions.arrest(faction, 0);
    let hostile = draft(&camp, faction);
    assert_eq!(
        camp.form_caravan(None, hostile, 0),
        Err(CaravanError::NoMarket)
    );
}

#[test]
fn trading_caravan_executes_orders_and_raises_faction_goodwill() {
    let mut m = Mock::default();
    let (mut camp, faction) = colony_with_market(&mut m);
    let at = 24_000;
    let (item, lot) = {
        let purpose = Purpose::Trade { site: Some(SITE), faction };
        let (_, _, offers) = wares(&camp, &market(&camp, purpose).unwrap(), at).unwrap();
        offers
            .iter()
            .min_by_key(|o| price_to_buy(&camp, Some(faction), &o.item, o.lot, 1))
            .map(|o| (o.item.clone(), o.lot))
            .unwrap()
    };
    let before = camp.factions.get(faction).unwrap().goodwill;
    let mut d = draft(&camp, faction);
    assert!(set_order(&mut d, &item, lot, true));
    let id = camp.form_caravan(None, d, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    let c = camp.caravan_mut(id).unwrap();
    c.cargo.insert(SILVER.into(), 2_000);
    let mut c = c.clone();
    settle(&mut camp, &mut c, &[0, 1], at);
    assert!(c.cargo[&item] >= lot);
    assert!(c.cargo[SILVER] < 2_000);
    assert!(c.log.iter().any(|e| e.kind == CaravanEventKind::Bought));
    let after = camp.factions.get(faction).unwrap();
    assert!(after.goodwill > before || after.trade_rest > 0);
}

#[test]
fn a_caravan_that_turns_hostile_on_the_way_trades_nothing() {
    let mut m = Mock::default();
    let (mut camp, faction) = colony_with_market(&mut m);
    let d = draft(&camp, faction);
    let id = camp.form_caravan(None, d, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    camp.factions.arrest(faction, 0);
    for _ in 0..50 {
        caravan_travel::tick(&mut camp, &m, 1_000_000);
    }
    let c = camp.caravan(id).unwrap();
    assert_eq!(c.state, CaravanState::Returned);
    assert!(c.log.iter().any(|e| e.kind == CaravanEventKind::NoDeal));
}

const GOLD: &str = "minecraft:gold_ingot";

fn put_party(camp: &Camp, m: &mut Mock, at: [f64; 3]) {
    m.player = Some(at);
    for c in &camp.colonists {
        m.pos.insert(c.id, at);
    }
}

/// A party led by player 42 that has just reached the market with silver and a queued sale.
fn led_to_market(m: &mut Mock) -> (Camp, CaravanId) {
    let (mut camp, faction) = colony_with_market(m);
    camp.rt.last_tick = Some(10);
    let mut d = draft(&camp, faction);
    d.mode = TravelMode::PlayerLed { player_uuid: 42 };
    assert!(set_order(&mut d, GOLD, 2, false));
    let id = camp.form_caravan(None, d, 0).unwrap();
    assert_eq!(camp.depart_caravan(id, None, 0), Err(CaravanError::NotPacked));
    let car = camp.caravan_mut(id).unwrap();
    car.cargo.insert(SILVER.into(), 1_000);
    car.cargo.insert(GOLD.into(), 6);
    camp.depart_caravan(id, None, 0).unwrap();
    put_party(&camp, m, [512.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, m, 10);
    (camp, id)
}

fn silver(camp: &Camp, id: CaravanId) -> u32 {
    camp.caravan(id).unwrap().cargo.get(SILVER).copied().unwrap_or(0)
}

#[test]
fn a_led_party_trades_at_the_stall_until_its_leader_is_done() {
    let mut m = Mock::default();
    let (mut camp, id) = led_to_market(&mut m);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::AtSite);
    assert_eq!(car.cargo[GOLD], 4, "the queued sale ran on arrival");
    assert!(car.log.iter().any(|e| e.kind == CaravanEventKind::Sold));
    assert_eq!(camp.rt.caravan.open, vec![42]);
    assert!(camp.at_stall(42, id).is_some());
    assert!(camp.at_stall(43, id).is_none());

    let before = silver(&camp, id);
    assert!(!camp.stall_deal(43, id, &Deal::Sell { item: GOLD.into(), count: 4 }));
    assert!(camp.stall_deal(42, id, &Deal::Sell { item: GOLD.into(), count: 4 }));
    assert!(silver(&camp, id) > before);
    assert!(!camp.caravan(id).unwrap().cargo.contains_key(GOLD));

    let before = silver(&camp, id);
    let offers = camp.caravan(id).unwrap().trip.stall.as_ref().unwrap().offers.len();
    assert!((0..offers).any(|k| camp.stall_deal(42, id, &Deal::Buy(k))));
    assert!(silver(&camp, id) < before);

    assert!(!camp.close_stall(43, id));
    assert!(camp.close_stall(42, id));
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Returning);
    assert!(car.trip.stall.is_none());
    assert!(!camp.stall_deal(42, id, &Deal::Buy(0)));
}

#[test]
fn leading_the_party_away_ends_the_trade() {
    let mut m = Mock::default();
    let (mut camp, id) = led_to_market(&mut m);
    put_party(&camp, &mut m, [600.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 20);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Returning);
    assert!(car.trip.stall.is_none());
}

#[test]
fn only_mutual_friends_are_allies_and_trading_there_leaves_goodwill_alone() {
    let mut m = Mock::default();
    let (mut camp, faction) = colony_with_market(&mut m);
    camp.colony_id = 1;
    let mut other = Camp::new(9, "Ally", [800, 64, 0]);
    other.colony_id = 2;
    camp.permissions.set_rank(9, Rank::Friend);
    let one_way = allies(&[camp.clone(), other.clone()]);
    assert!(one_way.iter().all(Vec::is_empty));
    other.permissions.set_rank(camp.owner, Rank::Friend);
    let mutual = allies(&[camp.clone(), other]);
    assert_eq!(mutual[0].len(), 1);
    assert_eq!(mutual[0][0].colony, 2);
    camp.rt.caravan.allies = mutual[0].clone();

    let purpose = Purpose::AllyTrade { colony: 2 };
    let stall = market(&camp, purpose).unwrap();
    assert_eq!(stall.faction, None);
    assert!(markets(&camp).contains(&stall));
    let (_, _, offers) = wares(&camp, &stall, 24_000).unwrap();
    let cheapest = offers
        .iter()
        .min_by_key(|o| price_to_buy(&camp, None, &o.item, o.lot, 1))
        .map(|o| (o.item.clone(), o.lot))
        .unwrap();
    let mut d = draft(&camp, faction);
    d.purpose = purpose;
    d.destination = [800, 64, 0];
    assert!(set_order(&mut d, &cheapest.0, cheapest.1, true));
    let id = camp.form_caravan(None, d, 0).unwrap();
    let mut car = camp.caravan(id).unwrap().clone();
    car.cargo.insert(SILVER.into(), 2_000);
    let before = camp.factions.clone();
    settle(&mut camp, &mut car, &[0, 1], 24_000);
    assert!(car.cargo[&cheapest.0] >= cheapest.1);
    assert_eq!(camp.factions.get(faction).unwrap().goodwill, before.get(faction).unwrap().goodwill);
}

#[test]
fn the_window_picks_a_market_queues_orders_and_runs_the_stall() {
    let mut m = Mock::default();
    let (mut camp, _) = colony_with_market(&mut m);
    let owner = camp.owner;
    let press = |camp: &mut Camp, click: CaravanClick, right: bool| {
        screens::apply_by(camp, owner, Screen::Caravans, &Click::Caravan(click), right, &|_, _, _| None);
    };
    press(&mut camp, CaravanClick::CyclePurpose, false);
    let d = camp.caravan_draft.clone().unwrap();
    assert!(matches!(d.purpose, Purpose::Trade { site: Some(SITE), .. }), "{:?}", d.purpose);
    assert_eq!(d.destination, [512, 64, 0]);
    press(&mut camp, CaravanClick::SelectMarket(Purpose::AllyTrade { colony: 99 }), false);
    assert_eq!(camp.caravan_draft.as_ref().unwrap().purpose, d.purpose);

    let order = CaravanClick::Order { item: "minecraft:wheat".into(), step: 16, max: u32::MAX, buy: true };
    press(&mut camp, order.clone(), false);
    assert_eq!(camp.caravan_draft.as_ref().unwrap().trade_orders[0].count, 16);
    press(&mut camp, order, true);
    assert!(camp.caravan_draft.as_ref().unwrap().trade_orders.is_empty());
    press(&mut camp, CaravanClick::Order { item: GOLD.into(), step: 4, max: 8, buy: false }, false);
    assert_eq!(camp.caravan_draft.as_ref().unwrap().manifest[GOLD], 4);

    let mut live = Live::default();
    live.stock.insert(GOLD.to_owned(), 8);
    live.stock.insert(SILVER.to_owned(), 50);
    assert!(build::view(&camp, Screen::Caravans, owner, &live, 0).is_some());

    let mut m = Mock::default();
    let (mut camp, id) = led_to_market(&mut m);
    let leader = 42;
    camp.permissions.set_rank(leader, Rank::Officer);
    assert!(build::view(&camp, Screen::Caravans, leader, &live, 0).is_some());
    let done = Click::Caravan(CaravanClick::StallDone(id));
    assert_eq!(screens::click_needs(&done), Some(PermAction::ManageHuts));
    screens::apply_by(&mut camp, leader, Screen::Caravans, &done, false, &|_, _, _| None);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returning);
}

#[test]
fn a_sell_order_never_asks_for_more_than_the_stock() {
    let mut m = Mock::default();
    let (mut camp, _) = colony_with_market(&mut m);
    let owner = camp.owner;
    let press = |camp: &mut Camp, click: &Click| {
        screens::apply_by(camp, owner, Screen::Caravans, click, false, &|_, _, _| None);
    };
    press(&mut camp, &Click::Caravan(CaravanClick::CyclePurpose));
    let mut live = Live::default();
    live.stock.insert(GOLD.to_owned(), 6);
    live.stock.insert(SILVER.to_owned(), 15);
    for _ in 0..2 {
        let (_, targets) = build::view(&camp, Screen::Caravans, owner, &live, 0).unwrap();
        let sells = targets.rows.iter().filter(|c| match c {
            Click::Caravan(CaravanClick::Order { item, buy, .. }) => item == GOLD && !*buy,
            Click::Caravan(CaravanClick::AdjustItem { item, .. }) => item == SILVER,
            _ => false,
        });
        let sells: Vec<Click> = sells.cloned().collect();
        assert_eq!(sells.len(), 2);
        for click in &sells {
            press(&mut camp, click);
        }
    }
    let draft = camp.caravan_draft.as_ref().unwrap();
    assert_eq!(draft.trade_orders.iter().find(|o| o.item == GOLD && !o.buy).map(|o| o.count), Some(6));
    assert_eq!(draft.manifest[GOLD], 6);
    assert_eq!(draft.manifest[SILVER], 15);
}

#[test]
fn an_inspired_member_betters_the_partys_next_deal() {
    use crate::core::inspirations::Kind;
    let mut m = Mock::default();
    let (mut camp, id) = led_to_market(&mut m);
    let member = camp.index(camp.caravan(id).unwrap().members[0]).unwrap();
    camp.colonists[member].xp.0 = [1_000; crate::core::WORKS];
    let plain = caravan_terms(&camp, camp.caravan(id).unwrap());
    assert!(camp.inspire(member, Kind::InspiredTrade, 10));
    let terms = caravan_terms(&camp, camp.caravan(id).unwrap());
    assert!(terms.mult() > plain.mult());
    assert!(camp.stall_deal(42, id, &Deal::Sell { item: GOLD.into(), count: 1 }));
    assert_eq!(camp.colonists[member].inspiration, None);
    assert_eq!(caravan_terms(&camp, camp.caravan(id).unwrap()), plain);
}
