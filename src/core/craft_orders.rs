//! #678: the camp side of crafting with permission: finds what orders are short of, asks once per item,
//! and puts the crafting jobs of an allowed item on the board.

use super::camp::Camp;
use super::craft_permission::{self as cp, Answer, Candidate, Station};
use serde::{Deserialize, Serialize};
use super::jobs::{Detail, Job, JobKey};
use super::{Counts, World};

/// A question waiting to be shown to the colony's managers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftAsk {
    pub item: String,
    pub count: u32,
    pub from: Vec<(String, u32)>,
    pub lacks: Option<Station>,
}

impl Camp {
    fn candidates(&mut self, w: &dyn World, item: &str) -> Vec<Candidate> {
        if !self.rt.craft_cache.contains_key(item) {
            self.rt.craft_cache.insert(item.to_owned(), w.recipes_making(item));
        }
        self.rt.craft_cache[item].clone()
    }

    fn station_at(&self, s: Station) -> Option<super::Pos> {
        match s {
            Station::Hand => self.rt.stockpiles.first().copied(),
            Station::Table => self.rt.tables.first().copied(),
            Station::Furnace => self.rt.smelters.first().copied(),
        }
    }

    /// Stock the crafts may draw on: unreserved stockpile contents, less what the player keeps.
    fn craft_stock(&self, w: &dyn World) -> Counts {
        let mut out = Counts::new();
        for p in self.supply_containers(w).into_iter().filter(|p| self.rt.stockpiles.contains(p)) {
            for item in w.container(p).unwrap_or_default().into_keys() {
                *out.entry(item.clone()).or_default() += self.available(w, p, &item);
            }
        }
        for (item, n) in out.iter_mut() {
            *n = self.crafting.spare(item, *n);
        }
        out.retain(|_, n| *n > 0);
        out
    }

    /// What the orders lack that colonists may make: asks once per item, then crafts it from stock.
    pub(crate) fn plan_permitted_crafts(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.rt.craft_cache.clear();
        let mut missing = Counts::new();
        for (item, n) in self.rt.build_supply.missing_items().filter(|(i, n)| *n > 0 && super::blueprint::made(i).is_none()) {
            *missing.entry(item.to_owned()).or_default() += n;
        }
        if missing.is_empty() {
            return;
        }
        let mut stock = self.craft_stock(w);
        for (item, count) in missing.into_iter().take(4) {
            let answer = self.crafting.answer(&item);
            if answer == Some(Answer::Refused) {
                continue;
            }
            let plan = cp::solve(&item, count, &stock, &mut |o| self.candidates(w, o));
            let Some(plan) = plan else { continue };
            let lacks = plan.stations().into_iter().find(|s| self.station_at(*s).is_none());
            if answer.is_none() {
                let now = self.rt.last_tick.unwrap_or(0);
                let kind = super::colonist_requests::def::craft_kind(&item);
                let asker = self.colonists.first().map(|c| c.id);
                super::colonist_requests::run::raise_signal_for(self, &kind, asker, "", &item, now);
                if let Some(signal) = self.rt.asks.signals.iter_mut().find(|signal| signal.name == kind) {
                    signal.craft = Some(CraftAsk { item, count, from: plan.uses.into_iter().collect(), lacks });
                }
                continue;
            }
            if lacks.is_some() {
                continue;
            }
            if let Some((step, times)) = plan.runnable(&stock) {
                let recipe = step.candidate.recipe.clone();
                let Some(at) = self.station_at(step.candidate.station) else { continue };
                for (i, n) in &recipe.inputs {
                    if let Some(have) = stock.get_mut(i) {
                        *have = have.saturating_sub(n * times);
                    }
                }
                let out = recipe.output.clone();
                let key = match step.candidate.station {
                    Station::Hand => JobKey::Prepare { item: out },
                    Station::Table => JobKey::Make { item: out },
                    Station::Furnace => JobKey::Craft { item: out },
                };
                board.push(Job { key, at, urgent: false, detail: Detail::Prepare { recipe, times } });
            }
        }
    }

    /// Saves the player's answer for `item`; a revoke makes the colony ask again.
    pub fn answer_craft(&mut self, item: &str, answer: Option<Answer>) {
        match answer {
            Some(a) => self.crafting.set(item, a),
            None => {
                self.crafting.revoke(item);
            }
        }
        let kind = super::colonist_requests::def::craft_kind(item);
        self.rt.asks.signals.retain(|signal| signal.name != kind);
        let closed: std::collections::BTreeSet<u32> = self.asks.open.iter().filter(|request| request.kind == kind).map(|request| request.id).collect();
        self.asks.open.retain(|request| request.kind != kind);
        self.rt.asks.notices.retain(|id| !closed.contains(id));
        self.asks.never.remove(&kind);
    }
}
