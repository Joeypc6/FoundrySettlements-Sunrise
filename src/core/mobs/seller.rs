use crate::core::traders::{ENCHANTED_BOOK, EMERALD, Offer, UNITS, parse_book_move, sell_kind_mult, value};
use crate::core::Line;
use crate::core::mobs::piglins::SADDLED_STRIDER;
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Player inventory slots a trade may touch (hotbar and main).
pub const SLOTS: u32 = 36;
pub const REACH: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SellerKind {
    Caravan(u32),
    Witch(u128),
    Piglin(u128),
    Mob(u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Payer {
    ColonyStock(u32),
    Player(u128),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seller {
    pub kind: SellerKind,
    pub stock: Vec<Offer>,
    pub purse: u32,
    pub currency: String,
    pub payer: Payer,
}

/// Percent of an item's value the player pays and gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PriceRule {
    pub charge_pct: u32,
    pub pay_pct: u32,
}

impl Default for PriceRule {
    fn default() -> Self {
        PriceRule { charge_pct: 140, pay_pct: 60 }
    }
}

/// Saved on the mob.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SellerData {
    pub kind: String,
    /// Item id; empty: unusable.
    pub currency: String,
    pub buys: Vec<String>,
    pub price: PriceRule,
    pub stock: Vec<Offer>,
    pub purse: u32,
    pub rev: u32,
    pub rolled_day: u64,
    pub closed_until: u64,
}

/// A row of the `foundry_settlements:sellers` data map.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SellerDef {
    pub currency: String,
    pub buys: Vec<String>,
    pub price: PriceRule,
    pub stock: Vec<Offer>,
    /// Lowest and highest purse.
    pub purse: [u32; 2],
}

impl SellerDef {
    pub fn seed(self, kind: &str, roll: u64) -> SellerData {
        let [lo, hi] = self.purse;
        let purse = lo.saturating_add((roll % (u64::from(hi.saturating_sub(lo)) + 1)) as u32);
        SellerData { kind: kind.to_owned(), currency: self.currency, buys: self.buys, price: self.price, stock: self.stock, purse, ..Default::default() }
    }
}

/// The pending cart and the `rev` it was drawn from; + buys, - sells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub rev: u32,
    pub cart: BTreeMap<String, i32>,
}

/// One player inventory stack; `plain` means it equals a fresh stack of its item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub item: String,
    pub count: u32,
    pub plain: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settlement {
    /// Changed slots: the new plain stack, or empty.
    pub writes: Vec<(u32, Option<(String, u32)>)>,
    pub data: SellerData,
    /// Saddled striders bought, spawned by the engine.
    pub striders: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unusable,
    Empty,
    SoldOut,
    NotTraded,
    PaysNothing,
    NoMoney,
    Missing,
    PoorSeller,
    Full,
    Overflow,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::Unusable => line!("message.foundry_settlements.seller_unusable", "This trader cannot trade right now."),
            Refusal::Empty => line!("message.foundry_settlements.trade_empty", "Nothing selected to trade."),
            Refusal::SoldOut => line!("message.foundry_settlements.sold_out", "Sold out."),
            Refusal::NotTraded => line!("message.foundry_settlements.seller_not_traded", "The trader does not deal in that."),
            Refusal::PaysNothing => line!("message.foundry_settlements.seller_pays_nothing", "That is too little to be paid for."),
            Refusal::NoMoney => line!("message.foundry_settlements.seller_no_money", "You do not have enough money."),
            Refusal::Missing => line!("message.foundry_settlements.seller_missing", "You no longer have those items."),
            Refusal::PoorSeller => line!("message.foundry_settlements.seller_poor", "The trader cannot pay that much."),
            Refusal::Full => line!("message.foundry_settlements.seller_full", "Your inventory is full."),
            Refusal::Overflow => line!("message.foundry_settlements.seller_overflow", "That trade is too large."),
        }
    }
}

/// Items whose exact form an item id cannot reproduce.
pub fn needs_components(item: &str) -> bool {
    parse_book_move(item).is_some()
        || matches!(item, ENCHANTED_BOOK | "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion" | "minecraft:tipped_arrow")
}

/// Value units in one of `currency`.
fn unit(currency: &str) -> Option<u32> {
    if currency == EMERALD { Some(UNITS) } else { value(currency).filter(|v| *v > 0) }
}

/// Value units of one `item` as a mob seller prices it.
pub fn worth(item: &str) -> Option<u32> {
    value(item).or_else(|| super::piglins::worth(item))
}

fn tenths(item: &str) -> u64 {
    (sell_kind_mult(item) * 10.0).round() as u64
}

impl SellerData {
    /// A currency, and a charge no lower than the best pay rate.
    pub fn usable(&self) -> bool {
        let charge = u64::from(self.price.charge_pct);
        let best = self.buys.iter().map(|i| tenths(i)).max().unwrap_or(0) * u64::from(self.price.pay_pct);
        unit(&self.currency).is_some() && charge > 0 && charge * 10 >= best
    }

    pub fn stock_count(&self, item: &str) -> u32 {
        self.stock.iter().filter(|o| o.item == item).fold(0u32, |n, o| n.saturating_add(o.lot.saturating_mul(o.left)))
    }

    pub fn buys_item(&self, item: &str) -> bool {
        self.buys.iter().any(|b| b == item)
    }

    /// The window's rows: every stock offer (sold out too), then what it buys.
    pub fn goods(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for item in self.stock.iter().map(|o| &o.item).chain(&self.buys) {
            if *item != self.currency && !needs_components(item) && !out.contains(item) {
                out.push(item.clone());
            }
        }
        out
    }

    /// Currency units for `n` of `item` bought by the player (rounded up, at least one).
    pub fn charge(&self, item: &str, n: u32) -> Option<u32> {
        let (v, unit) = (worth(item)?, unit(&self.currency)?);
        let top = u64::from(v).checked_mul(u64::from(n))?.checked_mul(u64::from(self.price.charge_pct))?;
        u32::try_from(top.div_ceil(100 * u64::from(unit)).max(1)).ok()
    }

    /// Currency units for `n` of `item` sold by the player (rounded down).
    pub fn pay(&self, item: &str, n: u32) -> Option<u32> {
        let (v, unit) = (worth(item)?, unit(&self.currency)?);
        let top = u64::from(v).checked_mul(u64::from(n))?.checked_mul(u64::from(self.price.pay_pct))?.checked_mul(tenths(item))?;
        u32::try_from(top / (1000 * u64::from(unit))).ok()
    }

    /// Price of one, unrounded, for display: (charge, pay).
    pub fn unit_prices(&self, item: &str) -> Option<(f64, f64)> {
        let v = f64::from(worth(item)?);
        let unit = f64::from(unit(&self.currency)?);
        let charge = v * f64::from(self.price.charge_pct) / (100.0 * unit);
        let pay = v * f64::from(self.price.pay_pct) * sell_kind_mult(item) / (100.0 * unit);
        Some((charge, pay))
    }

    /// What the cart costs and earns.
    pub fn quote(&self, cart: &BTreeMap<String, i32>) -> Result<(u32, u32), Refusal> {
        if !self.usable() {
            return Err(Refusal::Unusable);
        }
        if cart.values().all(|&q| q == 0) {
            return Err(Refusal::Empty);
        }
        let (mut charge, mut pay) = (0u32, 0u32);
        for (item, &q) in cart.iter().filter(|(_, q)| **q != 0) {
            if *item == self.currency || needs_components(item) || worth(item).is_none() {
                return Err(Refusal::NotTraded);
            }
            let n = q.unsigned_abs();
            if q > 0 {
                if self.stock_count(item) < n {
                    return Err(Refusal::SoldOut);
                }
                charge = self.charge(item, n).and_then(|c| charge.checked_add(c)).ok_or(Refusal::Overflow)?;
            } else {
                if !self.buys_item(item) {
                    return Err(Refusal::NotTraded);
                }
                let got = self.pay(item, n).ok_or(Refusal::Overflow)?;
                if got == 0 {
                    return Err(Refusal::PaysNothing);
                }
                pay = pay.checked_add(got).ok_or(Refusal::Overflow)?;
            }
        }
        Ok((charge, pay))
    }

    fn take_stock(&mut self, item: &str, mut left: u32) {
        for o in self.stock.iter_mut().filter(|o| o.item == item && o.left > 0) {
            if left == 0 {
                break;
            }
            let total = o.lot.saturating_mul(o.left);
            let take = left.min(total);
            let rem = total - take;
            if rem == 0 {
                o.left = 0;
            } else if rem % o.lot == 0 {
                o.left = rem / o.lot;
            } else {
                o.lot = 1;
                o.left = rem;
            }
            left -= take;
        }
    }

    pub fn restock(&mut self, stock: Vec<Offer>, purse: u32, day: u64) {
        self.stock = stock;
        self.purse = purse;
        self.rolled_day = day;
        self.rev = self.rev.wrapping_add(1);
    }
}

pub fn plain_count(slots: &[Option<Held>], item: &str) -> u32 {
    slots.iter().flatten().filter(|h| h.plain && h.item == item).fold(0u32, |n, h| n.saturating_add(h.count))
}

/// The pending quantity of `item` after `delta`, held within the stock and the player's plain count.
pub fn adjust(data: &SellerData, cart: &mut BTreeMap<String, i32>, slots: &[Option<Held>], item: &str, delta: i32) {
    if !data.goods().iter().any(|g| g == item) {
        return;
    }
    let buy = i64::from(data.stock_count(item)).min(i64::from(i32::MAX));
    let sell = if data.buys_item(item) { i64::from(plain_count(slots, item)).min(i64::from(i32::MAX)) } else { 0 };
    let q = (i64::from(cart.get(item).copied().unwrap_or(0)) + i64::from(delta)).clamp(-sell, buy) as i32;
    if q == 0 {
        cart.remove(item);
    } else {
        cart.insert(item.to_owned(), q);
    }
}

fn remove(slots: &mut [Option<Held>], item: &str, mut n: u32) -> bool {
    for slot in slots.iter_mut() {
        if n == 0 {
            break;
        }
        let Some(h) = slot.as_mut().filter(|h| h.plain && h.item == item) else { continue };
        let take = n.min(h.count);
        h.count -= take;
        n -= take;
        if h.count == 0 {
            *slot = None;
        }
    }
    n == 0
}

fn deliver(slots: &mut [Option<Held>], item: &str, mut n: u32, max: u32) -> bool {
    for h in slots.iter_mut().flatten().filter(|h| h.plain && h.item == item) {
        let add = n.min(max.saturating_sub(h.count));
        h.count += add;
        n -= add;
    }
    for slot in slots.iter_mut().filter(|s| s.is_none()) {
        if n == 0 {
            break;
        }
        let add = n.min(max);
        *slot = Some(Held { item: item.to_owned(), count: add, plain: true });
        n -= add;
    }
    n == 0
}

/// The whole trade, or why not; `max_stack` must list every id that may be delivered.
pub fn settle(data: &SellerData, cart: &BTreeMap<String, i32>, slots: &[Option<Held>], max_stack: &BTreeMap<String, u32>) -> Result<Settlement, Refusal> {
    let (charge, pay) = data.quote(cart)?;
    let mut after = slots.to_vec();
    let mut arriving: Vec<(&str, u32)> = Vec::new();
    for (item, &q) in cart {
        if q < 0 && !remove(&mut after, item, q.unsigned_abs()) {
            return Err(Refusal::Missing);
        }
        if q > 0 && item != SADDLED_STRIDER {
            arriving.push((item, q as u32));
        }
    }
    if charge > pay {
        if !remove(&mut after, &data.currency, charge - pay) {
            return Err(Refusal::NoMoney);
        }
    } else if pay > charge {
        if data.purse < pay - charge {
            return Err(Refusal::PoorSeller);
        }
        arriving.push((&data.currency, pay - charge));
    }
    for (item, n) in arriving {
        let max = max_stack.get(item).copied().filter(|m| *m > 0).ok_or(Refusal::Unusable)?;
        if !deliver(&mut after, item, n, max) {
            return Err(Refusal::Full);
        }
    }
    let mut next = data.clone();
    next.purse = u32::try_from(i64::from(data.purse) + i64::from(charge) - i64::from(pay)).map_err(|_| Refusal::Overflow)?;
    for (item, &q) in cart.iter().filter(|(_, q)| **q > 0) {
        next.take_stock(item, q as u32);
    }
    next.rev = next.rev.wrapping_add(1);
    let writes = slots
        .iter()
        .zip(&after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (_, b))| (i as u32, b.as_ref().map(|h| (h.item.clone(), h.count))))
        .collect();
    let striders = cart.get(SADDLED_STRIDER).map_or(0, |&q| q.max(0) as u32);
    Ok(Settlement { writes, data: next, striders })
}

/// Whether a player at `player` can still trade with a mob at `mob`.
pub fn in_reach(player: [f64; 3], mob: [f64; 3]) -> bool {
    (0..3).map(|i| (player[i] - mob[i]).powi(2)).sum::<f64>() <= REACH * REACH
}
