//! CAR4 (#413): trading caravans buy and sell at known settlements and allied player colonies.

use super::camp::{Camp, Known, KnownState};
use super::caravan::{
    Caravan, CaravanDraft, CaravanEventKind as Event, CaravanId, CaravanState, Purpose,
    TradeOrder, TravelMode, item_weight, party_capacity, total_load,
};
use super::factions::Status;
use super::inspirations::Kind as Inspired;
use super::recreation::roll;
use super::traders::{
    DAY, Kind, Offer, SILVER, Terms, buy_price, make_offers, parse_book_move, sell_price,
};
use super::{perish, short};
use crate::line;
use serde::{Deserialize, Serialize};

pub const MAX_ORDERS: usize = 16;
const GOODWILL_PER_UNIT_PRICE: f32 = 1000.0;

/// A player colony this one is allied with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ally {
    pub colony: u32,
    pub name: String,
    pub pos: [i32; 2],
}

/// What a camp's caravans and the engine tell each other; rebuilt after load.
#[derive(Clone, Debug, Default)]
pub struct Links {
    pub allies: Vec<Ally>,
    /// Where cargo pods may go: the owner's other settlements and the allied ones.
    pub friends: Vec<Ally>,
    /// Other colonies' claims as heart and chunk radius: no party is sent into them.
    pub claims: Vec<(super::Pos, i32)>,
    /// Leaders whose trade window is to be opened.
    pub open: Vec<u128>,
    /// When goods that found no room are tried again.
    pub unload_at: Option<u64>,
}

/// Each camp's allies: the colonies whose owner it ranks as one of its own, and the other way round.
pub fn allies(camps: &[Camp]) -> Vec<Vec<Ally>> {
    links(camps, super::comms::allied)
}

pub fn friends(camps: &[Camp]) -> Vec<Vec<Ally>> {
    links(camps, super::pod_launcher::friends)
}

fn links(camps: &[Camp], friendly: impl Fn(&Camp, &Camp) -> bool) -> Vec<Vec<Ally>> {
    camps
        .iter()
        .map(|camp| {
            camps
                .iter()
                .filter(|o| o.colony_id != camp.colony_id)
                .filter(|o| friendly(camp, o))
                .map(|o| Ally {
                    colony: o.colony_id,
                    name: o.name.clone(),
                    pos: [o.center[0], o.center[2]],
                })
                .collect()
        })
        .collect()
}

/// A place a trading caravan can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Market {
    pub purpose: Purpose,
    pub name: String,
    pub pos: [i32; 2],
    /// None for an allied colony: no goodwill changes its prices.
    pub faction: Option<u8>,
}

fn settlement(camp: &Camp, known: &Known) -> Option<Market> {
    let faction = camp.factions.get(known.faction)?;
    (known.state == KnownState::Inhabited
        && faction.status != Status::Hostile
        && !faction_kinds(camp, known.faction).is_empty())
    .then(|| Market {
        purpose: Purpose::Trade {
            site: Some(known.key),
            faction: known.faction,
        },
        name: known.name.clone(),
        pos: known.pos,
        faction: Some(known.faction),
    })
}

/// The market a trading caravan of `purpose` goes to, if it will still trade.
pub fn market(camp: &Camp, purpose: Purpose) -> Option<Market> {
    match purpose {
        Purpose::Trade { site, .. } => {
            settlement(camp, camp.known.iter().find(|k| Some(k.key) == site)?)
        }
        Purpose::AllyTrade { colony } => {
            let ally = camp.rt.caravan.allies.iter().find(|a| a.colony == colony)?;
            Some(Market {
                purpose,
                name: ally.name.clone(),
                pos: ally.pos,
                faction: None,
            })
        }
        _ => None,
    }
}

/// Every place that will trade: known settlements first, then allied colonies.
pub fn markets(camp: &Camp) -> Vec<Market> {
    let settlements = camp.known.iter().filter_map(|k| settlement(camp, k));
    let colonies = camp
        .rt
        .caravan
        .allies
        .iter()
        .filter_map(|a| market(camp, Purpose::AllyTrade { colony: a.colony }));
    settlements.chain(colonies).collect()
}

fn faction_kinds(camp: &Camp, faction: u8) -> Vec<Kind> {
    camp.factions
        .get(faction)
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

fn day_seed(pos: [i32; 2], at: u64) -> u64 {
    let place = (pos[0] as u32 as u64) << 32 | u64::from(pos[1] as u32);
    roll(place ^ (at / DAY).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// What the market trades on the day of `at`: its trader kind, its purse and its wares.
pub fn wares(camp: &Camp, market: &Market, at: u64) -> Option<(Kind, u32, Vec<Offer>)> {
    let kinds = match market.faction {
        Some(faction) => faction_kinds(camp, faction),
        None => vec![Kind::Bulk],
    };
    let seed = day_seed(market.pos, at);
    let kind = *kinds.get((seed % kinds.len().max(1) as u64) as usize)?;
    let mut offers = make_offers(kind, roll(seed ^ 0x0FFE));
    offers.retain(|o| parse_book_move(&o.item).is_none());
    Some((kind, kind.purse(roll(seed ^ 0x9045E)), offers))
}

fn goodwill_shift(camp: &Camp, faction: Option<u8>) -> f32 {
    faction
        .and_then(|f| camp.factions.get(f))
        .map_or(0.0, |f| f.goodwill.clamp(-100.0, 100.0))
        / GOODWILL_PER_UNIT_PRICE
}

pub fn price_to_buy(
    camp: &Camp,
    faction: Option<u8>,
    item: &str,
    n: u32,
    terms: impl Into<Terms>,
) -> Option<u32> {
    let base = buy_price(item, n, terms)?;
    Some((base as f32 * (1.0 - goodwill_shift(camp, faction))).ceil() as u32)
}

pub fn price_to_sell(
    camp: &Camp,
    faction: Option<u8>,
    item: &str,
    n: u32,
    terms: impl Into<Terms>,
) -> Option<u32> {
    let base = sell_price(item, n, terms)?;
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

/// A settlement's stall for one visit: what is left of its purse and wares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stall {
    pub kind: Kind,
    #[serde(default)]
    pub faction: Option<u8>,
    pub purse: u32,
    pub offers: Vec<Offer>,
}

/// The stall of the market of `purpose` on the day of `at`; None when nobody there will trade.
pub fn open_stall(camp: &Camp, purpose: Purpose, at: u64) -> Option<Stall> {
    let market = market(camp, purpose)?;
    let (kind, purse, offers) = wares(camp, &market, at)?;
    Some(Stall {
        kind,
        faction: market.faction,
        purse,
        offers,
    })
}

/// The level a party trades with: its most practised member's.
pub fn party_level(camp: &Camp, party: &[usize]) -> u32 {
    party
        .iter()
        .map(|&i| camp.colonists[i].level())
        .max()
        .unwrap_or(1)
}

/// The party's member whose inspired trade the next deal uses.
fn inspired_member(camp: &Camp, party: &[usize]) -> Option<usize> {
    let now = camp.rt.last_tick.unwrap_or(0);
    party
        .iter()
        .copied()
        .find(|&i| camp.colonists[i].inspired(Inspired::InspiredTrade, now))
}

pub fn party_terms(camp: &Camp, party: &[usize]) -> Terms {
    Terms {
        level: party_level(camp, party),
        inspired: inspired_member(camp, party).is_some(),
    }
}

fn party_of(camp: &Camp, c: &Caravan) -> Vec<usize> {
    c.members.iter().filter_map(|&m| camp.index(m)).collect()
}

pub fn caravan_terms(camp: &Camp, c: &Caravan) -> Terms {
    party_terms(camp, &party_of(camp, c))
}

/// The party made a deal: that was the inspired one.
fn spend_inspired(camp: &mut Camp, party: &[usize]) {
    if let Some(i) = inspired_member(camp, party) {
        camp.spend_inspiration(i);
    }
}

/// Sells up to `want` of `item` from the cargo to the stall; the silver taken (0 when nothing went).
fn sell(
    camp: &Camp,
    c: &mut Caravan,
    stall: &mut Stall,
    item: &str,
    want: u32,
    terms: Terms,
    at: u64,
) -> u32 {
    if item == SILVER || !stall.kind.accepts_item(item) {
        return 0;
    }
    let have = c.cargo.get(item).copied().unwrap_or(0).min(want);
    let deal = (1..=have).rev().find_map(|n| {
        price_to_sell(camp, stall.faction, item, n, terms)
            .filter(|&p| p > 0 && p <= stall.purse)
            .map(|p| (n, p))
    });
    let Some((n, price)) = deal else { return 0 };
    stall.purse -= price;
    super::caravan_travel::take(&mut c.cargo, item, n);
    if let Some(lots) = c.perishables.get_mut(item) {
        perish::take_oldest(lots, n);
    }
    super::caravan_travel::stow(c, SILVER, price, at);
    c.record(at, Event::Sold, format!("{n} {}", short(item)));
    price
}

/// Buys one lot of offer `k` if the party can pay for and carry it; the silver paid (0 when not).
fn buy(camp: &Camp, c: &mut Caravan, stall: &mut Stall, k: usize, terms: Terms, at: u64) -> u32 {
    let faction = stall.faction;
    let Some(offer) = stall.offers.get_mut(k).filter(|o| o.left > 0) else {
        return 0;
    };
    let Some(price) = price_to_buy(camp, faction, &offer.item, offer.lot, terms) else {
        return 0;
    };
    let silver = c.cargo.get(SILVER).copied().unwrap_or(0);
    let free = party_capacity(camp, &c.members, &c.animals, None) - total_load(&c.cargo, 0);
    let extra = item_weight(&offer.item) * offer.lot as f32 - item_weight(SILVER) * price as f32;
    if price > silver || extra > free + 0.001 {
        return 0;
    }
    offer.left -= 1;
    super::caravan_travel::take(&mut c.cargo, SILVER, price);
    super::caravan_travel::stow(c, &offer.item, offer.lot, at);
    price
}

/// Carries out the queued orders at a stall, sales first so they can pay for buys; the silver moved.
fn run_orders(
    camp: &mut Camp,
    c: &mut Caravan,
    stall: &mut Stall,
    terms: Terms,
    at: u64,
) -> u32 {
    let orders = c.trade_orders.clone();
    let mut traded = 0u32;
    for order in orders.iter().filter(|o| !o.buy) {
        let got = sell(camp, c, stall, &order.item, order.count, terms, at);
        traded = traded.saturating_add(got);
    }
    for order in orders.iter().filter(|o| o.buy) {
        let mut got = 0u32;
        for k in 0..stall.offers.len() {
            while stall.offers[k].item == order.item && got < order.count {
                let price = buy(camp, c, stall, k, terms, at);
                if price == 0 {
                    break;
                }
                got += stall.offers[k].lot;
                traded = traded.saturating_add(price);
            }
        }
        if got > 0 {
            c.record(at, Event::Bought, format!("{got} {}", short(&order.item)));
        }
    }
    earn(camp, stall.faction, traded, at);
    traded
}

fn earn(camp: &mut Camp, faction: Option<u8>, traded: u32, at: u64) {
    if let Some(faction) = faction.filter(|_| traded > 0) {
        camp.factions.add_trade(faction, traded, at);
    }
}

/// An autonomous trading caravan at its destination.
pub(crate) fn settle(camp: &mut Camp, c: &mut Caravan, party: &[usize], at: u64) {
    let Some(mut stall) = open_stall(camp, c.purpose, at) else {
        c.record(at, Event::NoDeal, String::new());
        return;
    };
    if run_orders(camp, c, &mut stall, party_terms(camp, party), at) == 0 {
        c.record(at, Event::NoDeal, String::new());
    } else {
        spend_inspired(camp, party);
    }
}

/// A led caravan reaches its market: queued orders run and the stall stays open for its leader.
pub(crate) fn arrive_led(camp: &mut Camp, c: &mut Caravan, at: u64) -> bool {
    let TravelMode::PlayerLed { player_uuid } = c.mode else {
        return false;
    };
    let Some(mut stall) = open_stall(camp, c.purpose, at) else {
        return false;
    };
    c.record(at, Event::Visited, String::new());
    let party = party_of(camp, c);
    if run_orders(camp, c, &mut stall, party_terms(camp, &party), at) > 0 {
        spend_inspired(camp, &party);
    }
    c.trip.stall = Some(stall);
    c.state = CaravanState::AtSite;
    camp.rt.caravan.open.push(player_uuid);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.caravan_at_market",
        "Caravan #%s can trade now. Trade in the caravan window, then press Done.",
        c.id
    ));
    true
}

/// One press of the leader at an open stall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deal {
    /// One lot of the offer with this index.
    Buy(usize),
    Sell { item: String, count: u32 },
}

impl Camp {
    /// The caravan `player` leads that has an open stall.
    pub fn at_stall(&self, player: u128, id: CaravanId) -> Option<&Caravan> {
        self.caravan(id).filter(|c| {
            c.state == CaravanState::AtSite
                && c.mode == TravelMode::PlayerLed { player_uuid: player }
                && c.trip.stall.is_some()
        })
    }

    /// Trades once at the stall; false when nothing changed hands.
    pub fn stall_deal(&mut self, player: u128, id: CaravanId, deal: &Deal) -> bool {
        let Some(mut c) = self.at_stall(player, id).cloned() else {
            return false;
        };
        let Some(mut stall) = c.trip.stall.take() else {
            return false;
        };
        let at = self.rt.last_tick.unwrap_or(0);
        let party = party_of(self, &c);
        let terms = party_terms(self, &party);
        let paid = match deal {
            Deal::Buy(k) => {
                let paid = buy(self, &mut c, &mut stall, *k, terms, at);
                if paid > 0 {
                    let offer = &stall.offers[*k];
                    let detail = format!("{} {}", offer.lot, short(&offer.item));
                    c.record(at, Event::Bought, detail);
                }
                paid
            }
            Deal::Sell { item, count } => {
                sell(self, &mut c, &mut stall, item, *count, terms, at)
            }
        };
        earn(self, stall.faction, paid, at);
        if paid > 0 {
            spend_inspired(self, &party);
        }
        c.trip.stall = Some(stall);
        if let Some(slot) = self.caravan_mut(id) {
            *slot = c;
        }
        paid > 0
    }

    /// The leader is done trading: the party turns for home.
    pub fn close_stall(&mut self, player: u128, id: CaravanId) -> bool {
        if self.at_stall(player, id).is_none() {
            return false;
        }
        if let Some(c) = self.caravan_mut(id) {
            c.trip.stall = None;
            c.state = CaravanState::Returning;
        }
        true
    }
}
