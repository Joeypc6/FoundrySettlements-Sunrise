//! #706: a craft order's search, split over ticks so that no tick waits for it.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use super::gather::{GATHER_CAP, amounts_line, gatherables, natural};
use super::jobs::{CraftError, Planned, Requester, counted_as_stock, job_steps};
use super::plan::{self, Machine, Producers, Searching, Slice, Stack, clock};
use super::{Ingredient, Metadata, RecipeRegistry};
use crate::core::arcana_orders::{SUPPLY, SUPPLY_RETRY};
use crate::core::camp::Camp;
use crate::core::line::Line;
use crate::core::work::is_ore;
use crate::core::{Counts, Work, World};

/// The planner's work and time in one tick, shared by all colonies.
const SLICE_STEPS: usize = 2_000;
const SLICE_TIME: Duration = Duration::from_millis(4);
/// A player has an answer within this many ticks.
pub(crate) const ANSWER_TICKS: u64 = 100;
/// The time one search, and naming what an order lacks, may take over all their ticks.
const SEARCH_BUDGET: Duration = Duration::from_millis(25);
const EXPLAIN_BUDGET: Duration = Duration::from_millis(100);
/// The most plans spent on finding which raw material an order lacks.
const MISSING_PLANS: usize = 32;
/// How often a waiting order is looked at, and how long it goes unplanned while nothing changes.
const RECHECK_TICKS: u64 = 100;
pub(crate) const IDLE_TICKS: u64 = 1200;
/// How long a count of what can be gathered is good for.
const FOUND_TICKS: u64 = 100;

#[derive(Clone, Debug, Default)]
pub struct CraftPlans {
    producers: Producers,
    /// The orders a search is under way for, by job id.
    open: BTreeMap<u32, Planner>,
    /// When the player of an order still being worked out must have an answer.
    deadlines: BTreeMap<u32, u64>,
    /// What the last plan of each waiting order was based on, and when.
    seen: BTreeMap<u32, (u64, u64)>,
    /// The last count of what can be gathered: its tick, what it depends on, and the count.
    found: Option<(u64, u64, BTreeMap<String, u32>)>,
    /// What the last refused potion supply was planned from.
    pub(crate) brew_seen: Option<u64>,
    /// Who is on the server; `None` where that is not known.
    pub online: Option<Vec<u128>>,
    /// The longest one tick has spent planning.
    pub longest: Duration,
    /// Searches started.
    pub started: u32,
    pub step_limit: Option<usize>,
    /// The colonies planning this tick, which share one tick's slice.
    pub share: u32,
}

#[derive(Clone, Debug)]
enum Stage {
    Stock,
    /// Stock was not enough; what can be gathered is still to be counted.
    Count,
    Gather,
    Explain(Explain),
}

/// One order's planning, a slice at a time.
#[derive(Clone, Debug)]
pub(crate) struct Planner {
    item: String,
    count: u32,
    gather: bool,
    explain: bool,
    generation: u64,
    counts: Counts,
    stock: Vec<Stack>,
    stations: Vec<Machine>,
    found: BTreeMap<String, u32>,
    /// A count of what can be gathered taken a moment ago, used instead of a new one.
    cached: Option<BTreeMap<String, u32>>,
    /// A count taken fresh by this search, for others to use.
    counted: Option<BTreeMap<String, u32>>,
    search: Option<Searching>,
    /// A plan found in a slice it used up; its job steps are built in the next.
    solved: Option<(plan::Plan, BTreeMap<String, u32>)>,
    stage: Stage,
    /// Why the stock alone did not do, where that says more than "cannot".
    first: Option<CraftError>,
}

/// Names the raw materials an order lacks: plans with stand-ins, then drops every stand-in it can do without.
#[derive(Clone, Debug, Default)]
struct Explain {
    ids: BTreeSet<String>,
    made: BTreeSet<String>,
    /// Natural things stand in first, so a modded dead end is only named when nothing else explains the order.
    round: usize,
    what_if: BTreeSet<String>,
    missing: Option<BTreeMap<String, u32>>,
    tried: BTreeSet<String>,
    plans: usize,
    trying: Option<(BTreeSet<String>, Option<Searching>)>,
    spent: Duration,
}

fn target(item: &str) -> Ingredient {
    Ingredient::Item {
        id: item.to_owned(),
        metadata: Metadata::IdOnly,
    }
}

/// A search for `count` of `item`, or `None` where no amount of searching could find a plan.
fn search_for(
    registry: &RecipeRegistry,
    item: &str,
    count: u32,
    stock: &[Stack],
    found: &BTreeMap<String, u32>,
    stations: &[Machine],
) -> Option<Searching> {
    let stored = stock.iter().filter_map(|s| match &s.ingredient {
        Ingredient::Item { id, .. } => Some(id.as_str()),
        _ => None,
    });
    let have = stored.chain(
        found
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(id, _)| id.as_str()),
    );
    if !plan::reachable(registry, item, have, stations) {
        return None;
    }
    Searching::new(
        registry,
        registry.graph().generation,
        target(item),
        u64::from(count),
        stock,
        &gatherables(found),
        stations,
        Some(SEARCH_BUDGET),
    )
    .ok()
}

impl Explain {
    fn new(registry: &RecipeRegistry, item: &str) -> Self {
        let made = registry
            .graph()
            .recipes
            .iter()
            .flat_map(|r| r.outputs.iter().flatten())
            .filter_map(|o| match &o.ingredient {
                Ingredient::Item { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        Self {
            ids: plan::ids_wanted(registry, item),
            made,
            ..Self::default()
        }
    }

    /// `Some` with what is lacking, or `Some(None)` when nothing explains the order; `None` wants another slice.
    fn step(
        &mut self,
        registry: &RecipeRegistry,
        order: (&str, u32),
        (stock, found, stations): (&[Stack], &BTreeMap<String, u32>, &[Machine]),
        producers: &mut Producers,
        slice: &mut Slice,
    ) -> Option<Option<BTreeMap<String, u32>>> {
        let started = clock();
        let done = self.plans_in(registry, order, (stock, found, stations), producers, slice);
        self.spent += clock().saturating_duration_since(started);
        // Half-narrowed stand-ins would name things the order does not lack.
        match done {
            None if self.spent >= EXPLAIN_BUDGET => Some(None),
            done => done,
        }
    }

    fn plans_in(
        &mut self,
        registry: &RecipeRegistry,
        (item, count): (&str, u32),
        (stock, found, stations): (&[Stack], &BTreeMap<String, u32>, &[Machine]),
        producers: &mut Producers,
        slice: &mut Slice,
    ) -> Option<Option<BTreeMap<String, u32>>> {
        loop {
            if slice.over() {
                return None;
            }
            if self.trying.is_none() {
                let set = match &self.missing {
                    None if self.round >= 2 => return Some(None),
                    None => self
                        .ids
                        .iter()
                        .filter(|&id| {
                            id != item
                                && (natural(id)
                                    || self.round == 1 && !self.made.contains(id) && !is_ore(id))
                        })
                        .cloned()
                        .collect(),
                    Some(missing) => {
                        let next = missing.keys().find(|id| !self.tried.contains(*id)).cloned();
                        let Some(next) = next.filter(|_| self.plans < MISSING_PLANS) else {
                            return Some(self.missing.take());
                        };
                        let mut fewer = self.what_if.clone();
                        let stood_in = fewer.remove(&next);
                        self.tried.insert(next);
                        if !stood_in {
                            continue;
                        }
                        self.plans += 1;
                        fewer
                    }
                };
                let mut with = found.clone();
                for id in &set {
                    let have = with.entry(id.clone()).or_default();
                    *have = have.saturating_add(GATHER_CAP);
                }
                let mut search = search_for(registry, item, count, stock, &with, stations);
                if let Some(search) = &mut search {
                    search.first_only = true;
                }
                self.trying = Some((set, search));
            }
            let (_, search) = self.trying.as_mut()?;
            let plan = match search {
                Some(search) => search.run(registry, stations, producers, slice)?.ok(),
                None => None,
            };
            let lacking: Option<BTreeMap<String, u32>> =
                plan.and_then(counted_as_stock).map(|(_, wants)| {
                    wants
                        .into_iter()
                        .filter_map(|(id, n)| {
                            let short = n.saturating_sub(found.get(&id).copied().unwrap_or(0));
                            (short > 0).then_some((id, short))
                        })
                        .collect()
                });
            let (set, _) = self.trying.take()?;
            match lacking {
                Some(lacking) => {
                    self.what_if = set;
                    self.missing = Some(lacking);
                }
                None if self.missing.is_none() => self.round += 1,
                None => {}
            }
        }
    }
}

impl Planner {
    pub(crate) fn new(
        camp: &Camp,
        w: &dyn World,
        item: &str,
        count: u32,
        gather: bool,
        explain: bool,
    ) -> Result<Self, CraftError> {
        let registry = w.recipe_registry().ok_or(CraftError::NoRecipes)?;
        let wanted = plan::stations_wanted(&registry, item);
        if wanted.is_empty() {
            return Err(CraftError::NoPlan);
        }
        let mut counts = camp.craft_stock(w);
        counts.remove(item);
        let exact = Metadata::Exact {
            components: None,
            damage: None,
        };
        let stock = counts
            .iter()
            .map(|(id, &n)| Stack {
                ingredient: Ingredient::Item {
                    id: id.clone(),
                    metadata: exact.clone(),
                },
                amount: u64::from(n),
            })
            .collect();
        Ok(Self {
            item: item.to_owned(),
            count,
            gather,
            explain,
            generation: registry.graph().generation,
            stations: camp.craft_stations(w, wanted),
            counts,
            stock,
            found: BTreeMap::new(),
            cached: None,
            counted: None,
            search: None,
            solved: None,
            stage: Stage::Stock,
            first: None,
        })
    }

    /// Goes on until the order is planned or refused (`Some`), or the slice is over.
    pub(crate) fn step(
        &mut self,
        camp: &Camp,
        w: &dyn World,
        producers: &mut Producers,
        slice: &mut Slice,
    ) -> Option<Result<Planned, CraftError>> {
        let Some(registry) = w.recipe_registry() else {
            return Some(Err(CraftError::NoRecipes));
        };
        loop {
            if let Stage::Explain(explain) = &mut self.stage {
                let from = (&self.stock[..], &self.found, &self.stations[..]);
                let missing =
                    explain.step(&registry, (&self.item, self.count), from, producers, slice)?;
                let missing = missing.map(|m| m.into_iter().collect());
                return Some(Err(Camp::missing_error(missing)));
            }
            // A scan of the world or of the plan is not started in a slice already used up.
            if matches!(self.stage, Stage::Count) {
                if slice.over() {
                    return None;
                }
                self.found = match &self.cached {
                    Some(cached) => cached.clone(),
                    None => {
                        let fresh = camp.can_gather(w);
                        self.counted = Some(fresh.clone());
                        fresh
                    }
                };
                self.found.remove(&self.item);
                self.stage = Stage::Gather;
            }
            let solved = match self.solved.take() {
                Some(solved) => Some(solved),
                None => {
                    if self.search.is_none() {
                        self.search = search_for(
                            &registry,
                            &self.item,
                            self.count,
                            &self.stock,
                            &self.found,
                            &self.stations,
                        );
                    }
                    let plan = match &mut self.search {
                        Some(search) => search
                            .run(&registry, &self.stations, producers, slice)?
                            .ok(),
                        None => None,
                    };
                    self.search = None;
                    plan.and_then(counted_as_stock)
                }
            };
            if solved.is_some() && slice.over() {
                self.solved = solved;
                return None;
            }
            let planned = solved.map(|(plan, wants)| {
                job_steps(w, &registry, &plan, wants, &self.counts, &self.found)
            });
            match (planned, &self.stage) {
                (Some(Ok(planned)), _) => return Some(Ok(planned)),
                (planned, Stage::Stock) if self.gather => {
                    self.first = planned.and_then(Result::err);
                    self.stage = Stage::Count;
                }
                (planned, _) => {
                    if let Some(why) = planned.and_then(Result::err).or_else(|| self.first.take()) {
                        return Some(Err(why));
                    }
                    if !(self.gather && self.explain) {
                        return Some(Err(CraftError::NoPlan));
                    }
                    self.stage = Stage::Explain(Explain::new(&registry, &self.item));
                }
            }
        }
    }

    /// Whether only the name of what is missing is still being searched for.
    fn explaining(&self) -> bool {
        matches!(self.stage, Stage::Explain(_))
    }

    /// Whether what the planned order holds has meanwhile left the stores.
    fn outdated(&self, camp: &Camp, w: &dyn World, planned: &Planned) -> bool {
        let stock = camp.craft_stock(w);
        planned.held.iter().any(|(item, n)| {
            let there = n.saturating_sub(planned.wants.get(item).copied().unwrap_or(0));
            *item != self.item && there > stock.get(item).copied().unwrap_or(0)
        })
    }
}

impl Camp {
    pub(crate) fn craft_slice(&self) -> Slice {
        let share = self.rt.craft_plans.share.max(1);
        Slice {
            steps: self
                .rt
                .craft_plans
                .step_limit
                .unwrap_or(SLICE_STEPS / share as usize),
            until: clock().checked_add(SLICE_TIME / share),
        }
    }

    /// One slice of `planner`; the job it plans for does not count its own holds as taken.
    pub(crate) fn run_planner(
        &mut self,
        w: &dyn World,
        planner: &mut Planner,
        slice: &mut Slice,
    ) -> Option<Result<Planned, CraftError>> {
        let mut producers = std::mem::take(&mut self.rt.craft_plans.producers);
        let done = planner.step(self, w, &mut producers, slice);
        self.rt.craft_plans.producers = producers;
        if let Some(counted) = planner.counted.take() {
            self.rt.craft_plans.found = Some((w.time(), self.gather_signature(), counted));
        }
        done
    }

    /// Plans `count` of `item` from stock in one go, for the colony's own requests.
    pub(crate) fn plan_order(
        &mut self,
        w: &dyn World,
        item: &str,
        count: u32,
    ) -> Result<Planned, CraftError> {
        let mut planner = Planner::new(self, w, item, count, false, false)?;
        let mut unlimited = Slice::UNLIMITED;
        self.run_planner(w, &mut planner, &mut unlimited)
            .unwrap_or(Err(CraftError::NoPlan))
    }

    /// Takes over a player's order the first slice did not finish.
    pub(crate) fn work_out_later(&mut self, id: u32, planner: Planner) {
        self.rt.craft_plans.open.insert(id, planner);
    }

    /// Records how long one tick's planning took.
    pub(crate) fn planned_for(&mut self, started: Instant, item: &str) {
        let took = clock().saturating_duration_since(started);
        if took > self.rt.craft_plans.longest {
            self.rt.craft_plans.longest = took;
            log::info!(
                "foundry: {}: craft planning: longest step so far {:.1} ms ({item})",
                self.name,
                took.as_secs_f64() * 1000.0
            );
        }
    }

    /// What a waiting order's plan depends on; while it is the same, planning again changes nothing.
    pub(crate) fn craft_signature(&self, w: &dyn World) -> u64 {
        let mut hash = DefaultHasher::new();
        w.recipe_registry()
            .map(|r| r.graph().generation)
            .hash(&mut hash);
        self.craft_stock(w).hash(&mut hash);
        self.gather_signature().hash(&mut hash);
        for &p in &self.rt.smelters {
            w.container(p).unwrap_or_default().hash(&mut hash);
            w.property(p, "lit").hash(&mut hash);
        }
        (self.rt.tables.len(), self.rt.smelters.len()).hash(&mut hash);
        hash.finish()
    }

    /// What decides where the colony may gather.
    fn gather_signature(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        for z in &self.zones {
            (std::mem::discriminant(&z.kind), z.min, z.max).hash(&mut hash);
        }
        for wp in &self.workplaces {
            (wp.id, wp.building_id()).hash(&mut hash);
        }
        for work in [
            Work::Mine,
            Work::Lumber,
            Work::Farm,
            Work::Cook,
            Work::Smith,
        ] {
            self.someone_does(work).hash(&mut hash);
        }
        self.mining.skip_ores.hash(&mut hash);
        hash.finish()
    }

    /// The last count of what can be gathered, if it is still good.
    pub(crate) fn recently_found(&self, now: u64) -> Option<&BTreeMap<String, u32>> {
        let (at, signature, found) = self.rt.craft_plans.found.as_ref()?;
        (now < at + FOUND_TICKS && *signature == self.gather_signature()).then_some(found)
    }

    /// A waiting order whose plan may have changed, if one is due.
    fn due_waiting_craft(&mut self, w: &dyn World, now: u64) -> Option<u32> {
        let due: Vec<u32> = self
            .craft_jobs
            .iter()
            .filter(|j| j.waiting())
            .map(|j| j.id)
            .filter(|&id| {
                self.rt
                    .craft_retry
                    .get(&wait_key(id))
                    .is_none_or(|&t| t <= now)
            })
            .collect();
        for id in due {
            self.rt
                .craft_retry
                .insert(wait_key(id), now + RECHECK_TICKS);
            self.rt.craft_acting = Some(id);
            let signature = self.craft_signature(w);
            self.rt.craft_acting = None;
            let unchanged = self
                .rt
                .craft_plans
                .seen
                .get(&id)
                .is_some_and(|&(was, at)| was == signature && now < at + IDLE_TICKS);
            if !unchanged {
                self.rt.craft_plans.seen.insert(id, (signature, now));
                return Some(id);
            }
        }
        None
    }

    /// A waiting order just planned needs no second plan until something changes.
    pub(crate) fn note_planned(&mut self, w: &dyn World, id: u32) {
        let now = w.time();
        self.rt.craft_acting = Some(id);
        let signature = self.craft_signature(w);
        self.rt.craft_acting = None;
        self.rt.craft_plans.seen.insert(id, (signature, now));
        self.rt
            .craft_retry
            .insert(wait_key(id), now + RECHECK_TICKS);
    }

    /// One slice of planning a tick: first the orders a player waits for, then the waiting orders.
    pub(crate) fn step_craft_planning(&mut self, w: &dyn World) {
        if self.craft_jobs.is_empty() {
            self.rt.craft_plans.open.clear();
            return;
        }
        let ids: BTreeSet<u32> = self.craft_jobs.iter().map(|j| j.id).collect();
        self.rt.craft_plans.open.retain(|id, _| ids.contains(id));
        self.rt
            .craft_plans
            .deadlines
            .retain(|id, _| ids.contains(id));
        self.rt.craft_plans.seen.retain(|id, _| ids.contains(id));
        let now = w.time();
        let started = clock();
        let asked = self.craft_jobs.iter().find(|j| j.working).map(|j| j.id);
        let Some(id) = asked
            .or_else(|| self.rt.craft_plans.open.keys().next().copied())
            .or_else(|| self.due_waiting_craft(w, now))
        else {
            return;
        };
        let Some(job) = self.craft_jobs.iter().find(|j| j.id == id) else {
            return;
        };
        let (item, count, working) = (job.item.clone(), job.count, job.working);
        if working {
            let until = *self
                .rt
                .craft_plans
                .deadlines
                .entry(id)
                .or_insert(now + ANSWER_TICKS);
            if now >= until {
                // Still naming what is missing means it is already known not to be had.
                let known = self
                    .rt
                    .craft_plans
                    .open
                    .remove(&id)
                    .is_some_and(|p| p.explaining());
                self.refuse_craft(w, id, known.then_some(CraftError::NoPlan));
                return;
            }
        }
        self.rt.craft_acting = Some(id);
        let mut slice = self.craft_slice();
        let planner = match self.rt.craft_plans.open.remove(&id) {
            Some(planner) => Ok(planner),
            None => {
                self.rt.craft_plans.started += 1;
                let cached = self.recently_found(now).cloned();
                Planner::new(self, w, &item, count, true, working).map(|mut planner| {
                    planner.cached = cached;
                    planner
                })
            }
        };
        let mut planner = match planner {
            Ok(planner) => planner,
            Err(why) => {
                self.rt.craft_acting = None;
                self.apply_craft_plan(w, id, Err(why));
                return;
            }
        };
        // Recipes that reloaded since the search began make it start over.
        if w.recipe_registry()
            .is_some_and(|r| r.graph().generation != planner.generation)
        {
            self.rt.craft_acting = None;
            return;
        }
        let done = self.run_planner(w, &mut planner, &mut slice);
        let outdated = matches!(&done, Some(Ok(planned)) if planner.outdated(self, w, planned));
        self.rt.craft_acting = None;
        self.planned_for(started, &item);
        match done {
            None => {
                self.rt.craft_plans.open.insert(id, planner);
            }
            Some(_) if outdated => {}
            // A count taken a moment ago may be why: look again before calling the order stuck.
            Some(Err(_)) if planner.cached.is_some() => {
                self.rt.craft_plans.found = None;
                self.rt.craft_plans.seen.remove(&id);
                self.rt.craft_retry.remove(&wait_key(id));
            }
            Some(result) => self.apply_craft_plan(w, id, result),
        }
    }

    fn apply_craft_plan(&mut self, w: &dyn World, id: u32, result: Result<Planned, CraftError>) {
        let Some(job) = self.craft_jobs.iter_mut().find(|j| j.id == id) else {
            return;
        };
        match result {
            Ok(Planned { steps, held, wants }) => {
                let answer = std::mem::take(&mut job.working);
                job.stuck = false;
                job.held = held;
                job.wants = wants;
                if job.wants.is_empty() {
                    job.steps = steps;
                    self.rt.last_plan = None;
                }
                if let (true, Requester::Player(who)) = (answer, job.requester) {
                    let line = if job.wants.is_empty() {
                        crate::line!(
                            "message.foundry_settlements.craft_job_started",
                            "The colony will craft %s %s.",
                            job.count.to_string(),
                            job.item.clone()
                        )
                    } else {
                        crate::line!(
                            "message.foundry_settlements.craft_job_gathering",
                            "The colony will craft %s %s. First it gathers: %s.",
                            job.count.to_string(),
                            job.item.clone(),
                            amounts_line(&job.wants)
                        )
                    };
                    self.rt.craft_answers.push((who, line));
                }
            }
            Err(why) if job.working => return self.refuse_craft(w, id, Some(why)),
            Err(_) => job.stuck = true,
        }
        self.hold_craft_stock(w);
    }

    /// Tells the player why an order worked out late is not taken; `None`: it could not be worked out in time.
    fn refuse_craft(&mut self, w: &dyn World, id: u32, why: Option<CraftError>) {
        let Some(k) = self.craft_jobs.iter().position(|j| j.id == id) else {
            return;
        };
        let (item, count, requester) = {
            let job = &self.craft_jobs[k];
            (job.item.clone(), job.count, job.requester)
        };
        self.rt.craft_plans.deadlines.remove(&id);
        if requester == SUPPLY {
            self.craft_jobs.remove(k);
            self.rt
                .brew_short
                .push((item, why.unwrap_or(CraftError::NoPlan)));
            self.rt
                .craft_retry
                .insert(SUPPLY_RETRY.to_owned(), w.time() + 1200);
            self.rt.craft_plans.brew_seen = Some(self.craft_signature(w));
            return;
        }
        let line: Line = match &why {
            Some(CraftError::Missing(list)) => crate::line!(
                "message.foundry_settlements.craft_job_missing",
                "The colony cannot craft that: it lacks %s, and nobody can get it.",
                amounts_line(list.iter().map(|(item, n)| (item, n)))
            ),
            Some(_) => crate::line!(
                "message.foundry_settlements.craft_job_impossible",
                "The colony cannot craft that from its stores and stations."
            ),
            None => crate::line!(
                "message.foundry_settlements.craft_job_timeout",
                "The colony could not work out how to make %s in time: there are too many ways to try.",
                item.clone()
            ),
        };
        let Requester::Player(who) = requester else {
            return;
        };
        if self
            .rt
            .craft_plans
            .online
            .as_ref()
            .is_some_and(|on| !on.contains(&who))
        {
            // Nobody to tell: the order stays and shows what it lacks.
            let job = &mut self.craft_jobs[k];
            job.working = false;
            job.stuck = true;
            job.wants = match why {
                Some(CraftError::Missing(list)) => list.into_iter().collect(),
                _ => BTreeMap::from([(item, count)]),
            };
        } else {
            self.craft_jobs.remove(k);
            self.rt.craft_answers.push((who, line));
        }
        self.hold_craft_stock(w);
    }
}

fn wait_key(id: u32) -> String {
    format!("wait:{id}")
}
