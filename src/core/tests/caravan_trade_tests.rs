use super::*;
use crate::core::camp::Known;
use crate::core::caravan::*;
use crate::core::caravan_trade::*;
use crate::core::caravan_travel;
use crate::core::sites::SiteKey;
use crate::core::traders::SILVER;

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
        let (_, _, offers) = wares(&camp, market(&camp, Some(SITE)).unwrap(), at).unwrap();
        offers
            .iter()
            .min_by_key(|o| price_to_buy(&camp, faction, &o.item, o.lot, 1))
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
