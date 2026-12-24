//! Colonists trade with villagers and wandering traders near the colony, within the trade limits.

use super::camp::Camp;
use super::jobs::{Detail, Job, JobKey};
use super::silver::{EMERALD, SILVER};
use super::traders::TradeLimit;
use super::{Pos, Vec3, World, dist2};

/// How far beyond the colony's radius merchants are sought.
const REACH_BEYOND: i32 = 16;

/// One offer of a merchant, at its current price.
#[derive(Clone, Debug, PartialEq)]
pub struct Deal {
    /// Its place in the merchant's offer list.
    pub index: u32,
    pub cost_a: (String, u32),
    pub cost_b: Option<(String, u32)>,
    pub result: (String, u32),
    /// Uses left before it is out of stock.
    pub left: u32,
}

impl Deal {
    /// The payment, one entry per item.
    fn costs(&self) -> Vec<(&str, u32)> {
        let mut out = vec![(self.cost_a.0.as_str(), self.cost_a.1)];
        if let Some((item, n)) = &self.cost_b {
            if *item == self.cost_a.0 {
                out[0].1 = out[0].1.saturating_add(*n);
            } else {
                out.push((item.as_str(), *n));
            }
        }
        out
    }
}

/// A villager or wandering trader and what it offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Merchant {
    pub uuid: u128,
    pub pos: Vec3,
    pub deals: Vec<Deal>,
}

/// A deal the colony wants now: `item` and `count` are the goods bought, or the goods paid in a sale.
struct Wanted {
    merchant: u128,
    pos: Vec3,
    deal: Deal,
    item: String,
    count: u32,
    buy: bool,
}

impl Camp {
    /// Sets one trade limit without a trader's window (`/foundry debug trade`).
    pub fn set_trade_limit(&mut self, item: &str, buy: bool, target: u32) -> TradeLimit {
        let limit = self.trade.limits.entry(item.to_owned()).or_default();
        if buy {
            limit.buy_to = Some(target);
        } else {
            limit.sell_to = Some(target);
        }
        limit.clone()
    }

    /// The nearest merchant deal the limits ask for that `pick` accepts; purchases before sales.
    fn village_deal(
        &self,
        w: &dyn World,
        containers: &[Pos],
        pick: impl Fn(u128, &str, u32, bool) -> bool,
    ) -> Option<Wanted> {
        let limits = &self.trade.limits;
        if !self.rt.trade.moves.is_empty()
            || limits
                .values()
                .all(|l| l.buy_to.is_none() && l.sell_to.is_none())
        {
            return None;
        }
        let stock = |item: &str| {
            containers
                .iter()
                .map(|p| self.available(w, *p, item))
                .fold(0u32, u32::saturating_add)
        };
        let conflicting = |item: &str| {
            limits.get(item).is_some_and(|l| {
                l.buy_to
                    .zip(l.sell_to)
                    .is_some_and(|(buy, sell)| buy > sell)
            })
        };
        let reserve = |item: &str| {
            limits
                .get(item)
                .map_or(0, |l| l.buy_to.max(l.sell_to).unwrap_or(0))
        };
        let affordable = |deal: &Deal| {
            deal.costs().into_iter().all(|(item, n)| {
                item != SILVER
                    && stock(item) >= n.saturating_add(reserve(item))
                    && self.seed_spare(w, item) >= n
            })
        };
        let buys = |deal: &Deal| {
            let (item, n) = (deal.result.0.as_str(), deal.result.1);
            item != SILVER
                && item != EMERALD
                && !conflicting(item)
                && limits
                    .get(item)
                    .and_then(|l| l.buy_to)
                    .is_some_and(|target| stock(item).saturating_add(n) <= target)
        };
        let sells = |deal: &Deal| {
            let item = deal.cost_a.0.as_str();
            deal.result.0 == EMERALD
                && deal.cost_b.is_none()
                && item != EMERALD
                && !conflicting(item)
                && limits.get(item).is_some_and(|l| l.sell_to.is_some())
        };
        let mut merchants = w.merchants(self.center, self.radius + REACH_BEYOND);
        merchants.retain(|m| {
            self.trade.caravan.as_ref().is_none_or(|c| c.uuid != m.uuid)
                && self.trade.guests.iter().all(|g| g.uuid != m.uuid)
        });
        merchants.sort_by(|a, b| dist2(a.pos, self.center).total_cmp(&dist2(b.pos, self.center)));
        for buy in [true, false] {
            for merchant in &merchants {
                for deal in merchant.deals.iter().filter(|d| d.left > 0) {
                    let fits = if buy { buys(deal) } else { sells(deal) };
                    if !fits || !affordable(deal) {
                        continue;
                    }
                    let (item, count) = if buy { &deal.result } else { &deal.cost_a };
                    if pick(merchant.uuid, item, *count, buy) {
                        return Some(Wanted {
                            merchant: merchant.uuid,
                            pos: merchant.pos,
                            deal: deal.clone(),
                            item: item.clone(),
                            count: *count,
                            buy,
                        });
                    }
                }
            }
        }
        None
    }

    pub(crate) fn plan_village_trade(&self, w: &dyn World, board: &mut Vec<Job>) {
        let containers = self.colonist_trade_containers(w);
        let Some(found) = self.village_deal(w, &containers, |_, _, _, _| true) else {
            return;
        };
        board.push(Job {
            key: JobKey::Trade {
                trader: found.merchant,
            },
            at: super::camp::block_of(found.pos),
            urgent: false,
            detail: Detail::Trade {
                trader: found.merchant,
                item: found.item,
                count: found.count,
                buy: found.buy,
            },
        });
    }

    /// Pays from storage and stores the goods, if the merchant still offers this deal and the limits still ask for it.
    pub(crate) fn village_exchange(
        &mut self,
        w: &mut dyn World,
        trader: u128,
        item: &str,
        count: u32,
        buy: bool,
    ) -> bool {
        let containers = self.colonist_trade_containers(w);
        let Some(found) = self.village_deal(w, &containers, |m, i, c, b| {
            m == trader && i == item && c == count && b == buy
        }) else {
            return false;
        };
        let mut take = Vec::new();
        for (cost, n) in found.deal.costs() {
            let mut left = n;
            for &pos in &containers {
                let got = self.available(w, pos, cost).min(left);
                if got > 0 {
                    take.push((pos, cost.to_owned(), got));
                    left -= got;
                }
            }
            if left != 0 {
                return false;
            }
        }
        w.merchant_trade(trader, &found.deal, &take, &containers)
    }
}
