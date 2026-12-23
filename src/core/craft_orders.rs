//! #678: the camp side of crafting with permission: finds what orders are short of, asks once per item,
//! and puts the crafting jobs of an allowed item on the board.

use super::camp::Camp;
use super::craft_permission::{self as cp, Answer, Candidate, Station};
use serde::{Deserialize, Serialize};
use super::jobs::{Detail, Job, JobKey};
use super::{Counts, Pos, World};
use std::cell::RefCell;
use std::collections::HashMap;

/// Ticks a search of the blocks around the centre is remembered before they are read again.
pub const STATION_RESCAN_TICKS: u64 = 200;

#[derive(Clone, Copy, Debug)]
struct Scan {
    at: u64,
    center: Pos,
    radius: i32,
    found: Option<Pos>,
}

/// The last search per station block, so planners do not read the same blocks every time.
#[derive(Clone, Debug, Default)]
pub struct StationScans(RefCell<HashMap<String, Scan>>);

/// What a table, stockpile, sewing or furnace job is making.
pub(crate) fn hand_item(key: &JobKey) -> Option<&str> {
    match key {
        JobKey::Make { item } | JobKey::Prepare { item } | JobKey::Craft { item } | JobKey::Sew { item } => Some(item),
        _ => None,
    }
}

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

    fn is_station(&self, w: &dyn World, p: super::Pos, block: &str) -> bool {
        !self.machines.iter().any(|m| m.at == p) && w.block(p).id().map(super::blueprint::acts_as) == Some(block)
    }

    /// A real colony block of kind `block` (workstation, finished building, or one near the centre), found once per `cached`.
    pub(super) fn block_station_at(&self, w: &dyn World, block: &str, cached: &mut Option<Option<super::Pos>>) -> Option<super::Pos> {
        if let Some(found) = *cached {
            return found;
        }
        let found = self
            .workplaces
            .iter()
            .map(|wp| wp.station)
            .find(|&p| self.is_station(w, p, block))
            .or_else(|| {
                self.orders.iter().filter(|o| o.done).find_map(|o| {
                    o.blueprint.parts.iter().enumerate().find_map(|(k, part)| {
                        (super::blueprint::acts_as(&part.block) == block).then(|| o.part_pos(k)).filter(|&p| self.is_station(w, p, block))
                    })
                })
            })
            .or_else(|| self.scan_for_station(w, block));
        *cached = Some(found);
        found
    }

    /// The first such block around the centre; a remembered one is re-read, a remembered miss expires.
    fn scan_for_station(&self, w: &dyn World, block: &str) -> Option<Pos> {
        let (center, radius, now) = (self.center, self.radius.min(16), self.rt.last_tick);
        if let Some(now) = now
            && let Some(s) = self.rt.station_scans.0.borrow().get(block).copied()
            && (s.center, s.radius) == (center, radius)
            && now.checked_sub(s.at).is_some_and(|age| age < STATION_RESCAN_TICKS)
            && s.found.is_none_or(|p| self.is_station(w, p, block))
        {
            return s.found;
        }
        let found = (center[1] - 4..=center[1] + 4)
            .flat_map(|y| {
                (center[0] - radius..=center[0] + radius)
                    .flat_map(move |x| (center[2] - radius..=center[2] + radius).map(move |z| [x, y, z]))
            })
            .find(|&p| self.is_station(w, p, block));
        if let Some(at) = now {
            self.rt.station_scans.0.borrow_mut().insert(block.to_owned(), Scan { at, center, radius, found });
        }
        found
    }

    fn station_at(&self, w: &dyn World, s: Station, stonecutter: &mut Option<Option<super::Pos>>) -> Option<super::Pos> {
        match s {
            Station::Hand => self.rt.stockpiles.first().copied(),
            Station::Table => self.rt.tables.first().copied(),
            Station::Stonecutter => self.block_station_at(w, "minecraft:stonecutter", stonecutter),
            Station::Furnace => self.rt.smelters.first().copied(),
        }
    }

    /// Stock the crafts may draw on: unreserved stockpile contents, less what the player keeps.
    pub(super) fn craft_stock(&self, w: &dyn World) -> Counts {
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

    /// Whether a colonist, or a furnace one loaded, is already making `item` outside the craft jobs.
    pub(crate) fn hand_crafting(&self, w: &dyn World, item: &str) -> bool {
        self.rt.claims.keys().any(|key| hand_item(key) == Some(item)) || self.machine_owes(w, item)
    }

    /// What the orders lack that colonists may make: asks once per item, then crafts it from stock.
    pub(crate) fn plan_permitted_crafts(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.rt.craft_cache.clear();
        let mut missing = Counts::new();
        for (item, n) in self.rt.build_supply.missing_items().filter(|(i, n)| *n > 0 && super::blueprint::made(i).is_none() && !self.craft_jobs.iter().any(|j| j.item == *i)) {
            *missing.entry(item.to_owned()).or_default() += n;
        }
        if missing.is_empty() {
            return;
        }
        let mut stock = self.craft_stock(w);
        let mut stonecutter = None;
        for (item, count) in missing.into_iter().take(4) {
            let answer = self.crafting.answer(&item);
            if answer == Some(Answer::Refused) {
                continue;
            }
            let usable = cp::solve(&item, count, &stock, &mut |o| {
                let mut all = self.candidates(w, o);
                all.retain(|c| self.station_at(w, c.station, &mut stonecutter).is_some());
                all
            });
            // With no chain the colony can work, the cheapest one only names the station it lacks.
            let Some(plan) = usable.or_else(|| cp::solve(&item, count, &stock, &mut |o| self.candidates(w, o))) else {
                self.request_build_craft(w, &item, count);
                continue;
            };
            let lacks = plan.stations().into_iter().find(|s| self.station_at(w, *s, &mut stonecutter).is_none());
            if answer.is_none() {
                self.ask_craft(item, count, plan.uses.into_iter().collect(), lacks);
                continue;
            }
            if lacks.is_some() {
                continue;
            }
            if let Some((step, times)) = plan.runnable(&stock) {
                let mut recipe = step.candidate.recipe.clone();
                let Some(mut at) = self.station_at(w, step.candidate.station, &mut stonecutter) else { continue };
                if step.candidate.station == Station::Furnace {
                    if self.machine_owes(w, &recipe.output) {
                        continue;
                    }
                    if super::furnace_orders::machine_runs(&recipe)
                        && self.rt.smelters.iter().any(|&p| self.takes_handoff(w, p, &recipe))
                    {
                        let Some(machine) = self.idle_machine(w, &recipe, board) else { continue };
                        at = machine;
                    }
                }
                if let Some(super::RecipeExecution::Stonecutting(execution)) = &mut recipe.execution {
                    execution.station = Some(at);
                }
                for (i, n) in &recipe.inputs {
                    if let Some(have) = stock.get_mut(i) {
                        *have = have.saturating_sub(n * times);
                    }
                }
                let out = recipe.output.clone();
                let key = match step.candidate.station {
                    Station::Hand => JobKey::Prepare { item: out },
                    Station::Table | Station::Stonecutter => JobKey::Make { item: out },
                    Station::Furnace => JobKey::Craft { item: out },
                };
                board.push(Job { key, at, urgent: false, detail: Detail::Prepare { recipe, times } });
            }
        }
    }

    /// Raises the colony's one question about `item`.
    pub(super) fn ask_craft(&mut self, item: String, count: u32, from: Vec<(String, u32)>, lacks: Option<Station>) {
        let now = self.rt.last_tick.unwrap_or(0);
        let kind = super::colonist_requests::def::craft_kind(&item);
        let asker = self.colonists.first().map(|c| c.id);
        super::colonist_requests::run::raise_signal_for(self, &kind, asker, "", &item, now);
        if let Some(signal) = self.rt.asks.signals.iter_mut().find(|signal| signal.name == kind) {
            signal.craft = Some(CraftAsk { item, count, from, lacks });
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
        if answer != Some(Answer::Allowed) {
            self.cancel_crafts_of(item, false);
        }
        self.rt.craft_retry.clear();
        let kind = super::colonist_requests::def::craft_kind(item);
        self.rt.asks.signals.retain(|signal| signal.name != kind);
        let closed: std::collections::BTreeSet<u32> = self.asks.open.iter().filter(|request| request.kind == kind).map(|request| request.id).collect();
        self.asks.open.retain(|request| request.kind != kind);
        self.rt.asks.notices.retain(|id| !closed.contains(id));
        self.asks.never.remove(&kind);
    }
}
