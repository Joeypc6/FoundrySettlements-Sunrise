//! CAR4 (#413): trading caravans buy and sell at known settlements.

use super::camp::{Camp, Known, KnownState};
use super::caravan::{
    Caravan, CaravanDraft, CaravanEventKind as Event, Purpose, TradeOrder, item_weight,
    party_capacity, total_load,
};
use super::factions::Status;
use super::recreation::roll;
use super::sites::SiteKey;
use super::traders::{
    DAY, Kind, Offer, SILVER, buy_price, make_offers, parse_book_move, sell_price,
};
use super::{perish, short};

pub const MAX_ORDERS: usize = 16;
const GOODWILL_PER_UNIT_PRICE: f32 = 1000.0;

/// An inhabited, non-hostile settlement with traders, and the faction that holds it.
pub fn market(camp: &Camp, site: Option<SiteKey>) -> Option<&Known> {
    let known = camp.known.iter().find(|k| Some(k.key) == site)?;
    let faction = camp.factions.get(known.faction)?;
    (known.state == KnownState::Inhabited
        && faction.status != Status::Hostile
        && !kinds(camp, known).is_empty())
    .then_some(known)
}

pub fn markets(camp: &Camp) -> Vec<&Known> {
    camp.known
        .iter()
        .filter(|k| market(camp, Some(k.key)).is_some())
        .collect()
}

fn kinds(camp: &Camp, known: &Known) -> Vec<Kind> {
    camp.factions
        .get(known.faction)
        .map(|f| {
            f.kind
                .trader_kinds()
                .iter()
                .copied()
                .filter(|&k| k != Kind::Slaver)
                .collect()
        })
        .unwrap_or_default()
}

fn day_seed(known: &Known, at: u64) -> u64 {
    let place = (known.pos[0] as u32 as u64) << 32 | u64::from(known.pos[1] as u32);
    roll(place ^ (at / DAY).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// What the settlement trades on the day of `at`: its trader kind, its purse and its wares.
pub fn wares(camp: &Camp, known: &Known, at: u64) -> Option<(Kind, u32, Vec<Offer>)> {
    let kinds = kinds(camp, known);
    let seed = day_seed(known, at);
    let kind = *kinds.get((seed % kinds.len().max(1) as u64) as usize)?;
    let mut offers = make_offers(kind, roll(seed ^ 0x0FFE));
    offers.retain(|o| parse_book_move(&o.item).is_none());
    Some((kind, kind.purse(roll(seed ^ 0x9045E)), offers))
}

fn goodwill_shift(camp: &Camp, faction: u8) -> f32 {
    camp.factions
        .get(faction)
        .map_or(0.0, |f| f.goodwill.clamp(-100.0, 100.0))
        / GOODWILL_PER_UNIT_PRICE
}

pub fn price_to_buy(camp: &Camp, faction: u8, item: &str, n: u32, level: u32) -> Option<u32> {
    let base = buy_price(item, n, level)?;
    Some((base as f32 * (1.0 - goodwill_shift(camp, faction))).ceil() as u32)
}

pub fn price_to_sell(camp: &Camp, faction: u8, item: &str, n: u32, level: u32) -> Option<u32> {
    let base = sell_price(item, n, level)?;
    Some((base as f32 * (1.0 + goodwill_shift(camp, faction))).floor() as u32)
}

/// Sets one queued order (count 0 withdraws it); goods to sell are added to what gets packed.
pub fn set_order(draft: &mut CaravanDraft, item: &str, count: u32, buy: bool) -> bool {
    if let Some(at) = draft
        .trade_orders
        .iter()
        .position(|o| o.item == item && o.buy == buy)
    {
        draft.trade_orders.remove(at);
        if !buy {
            draft.manifest.remove(item);
        }
    }
    if count == 0 {
        return true;
    }
    if draft.trade_orders.len() >= MAX_ORDERS || item == SILVER {
        return false;
    }
    draft.trade_orders.push(TradeOrder {
        item: item.to_owned(),
        count,
        buy,
    });
    if !buy {
        draft.manifest.insert(item.to_owned(), count);
    }
    true
}

/// Carries out a trading caravan's queued orders at its destination: sales first, so they can pay for buys.
pub(crate) fn settle(camp: &mut Camp, c: &mut Caravan, party: &[usize], at: u64) {
    let Purpose::Trade { site, .. } = c.purpose else {
        return;
    };
    let deal = market(camp, site).and_then(|k| Some((k.faction, wares(camp, k, at)?)));
    let Some((faction, (kind, mut purse, mut offers))) = deal else {
        c.record(at, Event::NoDeal, String::new());
        return;
    };
    let level = party
        .iter()
        .map(|&i| camp.colonists[i].level())
        .max()
        .unwrap_or(1);
    let orders = c.trade_orders.clone();
    let mut traded = 0u32;
    for order in orders
        .iter()
        .filter(|o| !o.buy && kind.accepts_item(&o.item))
    {
        let have = c
            .cargo
            .get(&order.item)
            .copied()
            .unwrap_or(0)
            .min(order.count);
        let deal = (1..=have).rev().find_map(|n| {
            price_to_sell(camp, faction, &order.item, n, level)
                .filter(|&p| p > 0 && p <= purse)
                .map(|p| (n, p))
        });
        let Some((n, price)) = deal else { continue };
        purse -= price;
        traded = traded.saturating_add(price);
        super::caravan_travel::take(&mut c.cargo, &order.item, n);
        if let Some(lots) = c.perishables.get_mut(&order.item) {
            perish::take_oldest(lots, n);
        }
        super::caravan_travel::stow(c, SILVER, price, at);
        c.record(at, Event::Sold, format!("{n} {}", short(&order.item)));
    }
    for order in orders.iter().filter(|o| o.buy) {
        let mut got = 0u32;
        for offer in offers.iter_mut().filter(|o| o.item == order.item) {
            while got < order.count && offer.left > 0 {
                let Some(price) = price_to_buy(camp, faction, &offer.item, offer.lot, level) else {
                    break;
                };
                let silver = c.cargo.get(SILVER).copied().unwrap_or(0);
                let free =
                    party_capacity(camp, &c.members, &c.animals, None) - total_load(&c.cargo, 0);
                let extra = item_weight(&offer.item) * offer.lot as f32
                    - item_weight(SILVER) * price as f32;
                if price > silver || extra > free + 0.001 {
                    break;
                }
                offer.left -= 1;
                got += offer.lot;
                traded = traded.saturating_add(price);
                super::caravan_travel::take(&mut c.cargo, SILVER, price);
                super::caravan_travel::stow(c, &offer.item, offer.lot, at);
            }
        }
        if got > 0 {
            c.record(at, Event::Bought, format!("{got} {}", short(&order.item)));
        }
    }
    if traded == 0 {
        c.record(at, Event::NoDeal, String::new());
    } else {
        camp.factions.add_trade(faction, traded, at);
    }
}
