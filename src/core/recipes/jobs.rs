//! #711: a planned recipe tree carried out as colony jobs, with its materials held for it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::plan::{self, Machine, Preview, Source, Stack};
use super::run::{MachineBatch, SLOT_MACHINES};
use super::{BlockId, Ingredient, Metadata, RecipeRegistry};
use crate::core::camp::Camp;
use crate::core::craft_permission::Answer;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Face, Pos, Reason, Recipe, Work, World, manhattan};

const PLAN_BUDGET: Duration = Duration::from_millis(25);
const RETRY_TICKS: u64 = 200;
const MAX_JOBS: usize = 8;
const MAX_HAND_RUNS: u64 = 64;
const MAX_OPEN_RUNS: usize = 16;
const TABLE: &str = "minecraft:crafting_table";
const STONECUTTER: &str = "minecraft:stonecutter";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Requester {
    Build,
    Player(u128),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepKind {
    /// Worked by hand at a station, one craft per entry.
    Hand {
        station: String,
        runs: Vec<Vec<(String, u32)>>,
        output: String,
        count: u32,
        /// Tools the crafts need but do not use up (#710).
        #[serde(default)]
        tools: Vec<(String, u32)>,
    },
    Machine {
        batch: MachineBatch,
        run: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftStep {
    pub kind: StepKind,
    pub after: Vec<usize>,
    pub inputs: Vec<(String, u32)>,
    /// What later steps take from this one's output.
    pub feeds: Vec<(String, u32)>,
    #[serde(default)]
    pub released: bool,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftJob {
    pub id: u32,
    pub item: String,
    pub count: u32,
    pub requester: Requester,
    pub steps: Vec<CraftStep>,
    /// Stored items nobody else may take.
    pub held: BTreeMap<String, u32>,
}

impl CraftJob {
    fn makes(&self, item: &str) -> bool {
        self.steps.iter().any(|s| match &s.kind {
            StepKind::Hand { output, .. } => output == item,
            StepKind::Machine { batch, .. } => batch.outputs.iter().any(|(i, _)| i == item),
        })
    }

    fn ready(&self, step: usize) -> bool {
        let s = &self.steps[step];
        !s.done
            && s.after
                .iter()
                .all(|&k| self.steps.get(k).is_some_and(|p| p.done))
    }

    fn release(&mut self, step: usize) {
        if std::mem::replace(&mut self.steps[step].released, true) {
            return;
        }
        for (item, n) in &self.steps[step].inputs {
            if let Some(held) = self.held.get_mut(item) {
                *held = held.saturating_sub(*n);
            }
        }
        self.held.retain(|_, n| *n > 0);
    }

    fn finish(&mut self, step: usize) {
        self.release(step);
        self.steps[step].done = true;
        for (item, n) in &self.steps[step].feeds {
            *self.held.entry(item.clone()).or_default() += n;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftError {
    NoRecipes,
    /// The colony has been asked whether it may make this item.
    NeedsPermission(String),
    Refused(String),
    NoPlan,
    Unsupported,
    Open,
    TooMany,
}

/// Deals the step's inputs into `runs` equal crafts.
fn per_run(totals: &[(String, u32)], runs: u32) -> Option<Vec<Vec<(String, u32)>>> {
    let sum: u32 = totals.iter().map(|(_, n)| n).sum();
    if runs == 0 || sum % runs != 0 {
        return None;
    }
    let size = sum / runs;
    let mut rest = totals.to_vec();
    let mut out = Vec::new();
    for _ in 0..runs {
        let mut want = size;
        let mut one = Vec::new();
        for (item, n) in &mut rest {
            let take = want.min(*n);
            if take > 0 {
                *n -= take;
                want -= take;
                one.push((item.clone(), take));
            }
        }
        out.push(one);
    }
    Some(out)
}

fn item_id(i: &Ingredient) -> Option<&str> {
    match i {
        Ingredient::Item { id, .. } => Some(id),
        _ => None,
    }
}

/// The plan's steps as job steps, and the stock they start from.
fn steps_of(
    plan: &plan::Plan,
    registry: &RecipeRegistry,
) -> Result<(Vec<CraftStep>, BTreeMap<String, u32>), CraftError> {
    let bad = CraftError::Unsupported;
    let count = |n: u64| u32::try_from(n).map_err(|_| CraftError::Unsupported);
    let mut held = BTreeMap::<String, u32>::new();
    let mut feeds = vec![BTreeMap::<String, u32>::new(); plan.steps.len()];
    let mut inputs = Vec::new();
    // A tool shared by several steps keeps one allocation id and is held once.
    let mut tools = BTreeSet::new();
    for step in &plan.steps {
        let mut need = BTreeMap::<String, u32>::new();
        for a in &step.allocations {
            let item = item_id(&a.stack.ingredient).ok_or_else(|| bad.clone())?;
            let n = count(a.stack.amount)?;
            let n = if !a.reusable {
                n
            } else if tools.insert(a.id) {
                count(a.reserved_amount)?
            } else {
                continue;
            };
            match &a.source {
                Source::Stock(_) => *held.entry(item.to_owned()).or_default() += n,
                Source::Step(k) => {
                    *feeds
                        .get_mut(*k)
                        .ok_or_else(|| bad.clone())?
                        .entry(item.to_owned())
                        .or_default() += n
                }
                Source::Gather(_) => return Err(bad),
            }
            // Tools stay held until the job ends, so releasing a step must not count them.
            if !a.reusable {
                *need.entry(item.to_owned()).or_default() += n;
            }
        }
        inputs.push(need.into_iter().collect::<Vec<_>>());
    }
    let mut out = Vec::new();
    for ((step, inputs), feeds) in plan.steps.iter().zip(inputs).zip(feeds) {
        let station = step.machine.kind.0.as_str();
        let kind = if station == TABLE || station == STONECUTTER {
            let [output] = step.outputs.as_slice() else {
                return Err(bad);
            };
            if step.runs > MAX_HAND_RUNS {
                return Err(bad);
            }
            let mut needed = BTreeMap::<String, u32>::new();
            for a in step.allocations.iter().filter(|a| a.reusable) {
                let item = item_id(&a.stack.ingredient).ok_or_else(|| bad.clone())?;
                *needed.entry(item.to_owned()).or_default() += count(a.stack.amount)?;
            }
            let runs = count(step.runs)?;
            let total = count(output.amount)?;
            if runs == 0 || total % runs != 0 {
                return Err(bad);
            }
            StepKind::Hand {
                station: station.to_owned(),
                runs: per_run(&inputs, runs).ok_or_else(|| bad.clone())?,
                output: item_id(&output.ingredient)
                    .ok_or_else(|| bad.clone())?
                    .to_owned(),
                count: total / runs,
                tools: needed.into_iter().collect(),
            }
        } else {
            let recipe = registry
                .graph()
                .recipes
                .iter()
                .find(|r| r.id == step.recipe_id)
                .ok_or_else(|| bad.clone())?;
            let batch = MachineBatch::from_step(step, recipe).map_err(|_| bad.clone())?;
            StepKind::Machine { batch, run: None }
        };
        out.push(CraftStep {
            kind,
            after: step.prerequisites.clone(),
            inputs,
            feeds: feeds.into_iter().collect(),
            released: false,
            done: false,
        });
    }
    Ok((out, held))
}

impl Camp {
    fn craft_stations(&self, w: &dyn World) -> Vec<Machine> {
        let mut kinds = Vec::new();
        if !self.rt.tables.is_empty() {
            kinds.push(TABLE);
        }
        if self.block_station_at(w, STONECUTTER, &mut None).is_some() {
            kinds.push(STONECUTTER);
        }
        kinds.extend(SLOT_MACHINES.into_iter().map(|m| m.0).filter(|kind| {
            self.machines_of(w, kind)
                .into_iter()
                .any(|p| w.container(p).is_some())
        }));
        kinds
            .into_iter()
            .map(|k| Machine {
                id: k.to_owned(),
                kind: BlockId(k.to_owned()),
            })
            .collect()
    }

    /// Plans `count` more of `item`, holds its materials and puts it on the board.
    pub fn request_craft_job(
        &mut self,
        w: &dyn World,
        item: &str,
        count: u32,
        requester: Requester,
    ) -> Result<u32, CraftError> {
        if self.craft_jobs.iter().any(|j| j.item == item) {
            return Err(CraftError::Open);
        }
        if self.craft_jobs.len() >= MAX_JOBS {
            return Err(CraftError::TooMany);
        }
        let registry = w.recipe_registry().ok_or(CraftError::NoRecipes)?;
        let exact = Metadata::Exact {
            components: None,
            damage: None,
        };
        let stock: Vec<Stack> = self
            .craft_stock(w)
            .into_iter()
            .filter(|(i, _)| i != item)
            .map(|(id, n)| Stack {
                ingredient: Ingredient::Item {
                    id,
                    metadata: exact.clone(),
                },
                amount: u64::from(n),
            })
            .collect();
        let target = Ingredient::Item {
            id: item.to_owned(),
            metadata: Metadata::IdOnly,
        };
        let generation = registry.graph().generation;
        let stations = self.craft_stations(w);
        let Preview::Executable(plan) = plan::preview(
            Some(&registry),
            generation,
            target,
            u64::from(count),
            &stock,
            &[],
            &stations,
            PLAN_BUDGET,
        ) else {
            return Err(CraftError::NoPlan);
        };
        let (steps, held) = steps_of(&plan, &registry)?;
        if steps.is_empty() {
            return Err(CraftError::NoPlan);
        }
        let mut job = CraftJob {
            id: 0,
            item: item.to_owned(),
            count,
            requester,
            steps,
            held,
        };
        if !matches!(requester, Requester::Player(_)) {
            let outputs: Vec<String> = job
                .steps
                .iter()
                .flat_map(|s| match &s.kind {
                    StepKind::Hand { output, .. } => vec![output.clone()],
                    StepKind::Machine { batch, .. } => {
                        batch.outputs.iter().map(|o| o.0.clone()).collect()
                    }
                })
                .collect();
            if let Some(no) = outputs
                .iter()
                .find(|o| self.crafting.answer(o) == Some(Answer::Refused))
            {
                return Err(CraftError::Refused(no.clone()));
            }
            if let Some(unasked) = outputs.iter().find(|o| self.crafting.answer(o).is_none()) {
                let from = job.held.iter().map(|(i, n)| (i.clone(), *n)).collect();
                self.ask_craft(unasked.clone(), count, from, None);
                return Err(CraftError::NeedsPermission(unasked.clone()));
            }
        }
        job.id = self.next();
        let id = job.id;
        self.craft_jobs.push(job);
        self.hold_craft_stock(w);
        self.rt.last_plan = None;
        Ok(id)
    }

    /// Drops the job; its holds end and loaded machines are brought back.
    pub fn cancel_craft_job(&mut self, id: u32) -> bool {
        let Some(k) = self.craft_jobs.iter().position(|j| j.id == id) else {
            return false;
        };
        let job = self.craft_jobs.remove(k);
        for step in job.steps.iter().filter(|s| !s.done) {
            if let StepKind::Machine { run: Some(run), .. } = step.kind {
                self.cancel_machine_run(run);
            }
        }
        for holds in self.rt.craft_holds.values_mut() {
            holds.retain(|(job, _)| *job != id);
        }
        self.rt.last_plan = None;
        true
    }

    /// Cancels the jobs that make `item`; `players`: also those a player ordered.
    pub fn cancel_crafts_of(&mut self, item: &str, players: bool) -> usize {
        let ids: Vec<u32> = self
            .craft_jobs
            .iter()
            .filter(|j| j.makes(item) && (players || !matches!(j.requester, Requester::Player(_))))
            .map(|j| j.id)
            .collect();
        ids.iter().filter(|&&id| self.cancel_craft_job(id)).count()
    }

    pub(crate) fn craft_run_cancelled(&mut self, run: u32) {
        let owner = self.craft_job_of_run(run);
        if let Some(id) = owner {
            self.cancel_craft_job(id);
        }
    }

    pub(crate) fn craft_job_of_run(&self, run: u32) -> Option<u32> {
        self.craft_jobs
            .iter()
            .find(|j| {
                j.steps.iter().any(|s| {
                    !s.done && matches!(s.kind, StepKind::Machine { run: Some(r), .. } if r == run)
                })
            })
            .map(|j| j.id)
    }

    /// Spreads each job's held items over the stockpile containers.
    pub(crate) fn hold_craft_stock(&mut self, w: &dyn World) {
        let mut holds = HashMap::<(Pos, String), Vec<(u32, u32)>>::new();
        let mut taken = HashMap::<(Pos, String), u32>::new();
        let stores = self.rt.stockpiles.clone();
        for job in &self.craft_jobs {
            for (item, &need) in &job.held {
                let mut rest = need;
                for &p in &stores {
                    let key = (p, item.clone());
                    let there = w
                        .container(p)
                        .and_then(|c| c.get(item).copied())
                        .unwrap_or(0);
                    let n = rest.min(there.saturating_sub(taken.get(&key).copied().unwrap_or(0)));
                    if n > 0 {
                        *taken.entry(key.clone()).or_default() += n;
                        holds.entry(key).or_default().push((job.id, n));
                        rest -= n;
                    }
                }
            }
        }
        self.rt.craft_holds = holds;
    }

    pub(crate) fn craft_held_at(&self, pos: Pos, item: &str) -> u32 {
        if self.rt.craft_holds.is_empty() {
            return 0;
        }
        self.rt
            .craft_holds
            .get(&(pos, item.to_owned()))
            .map_or(0, |h| {
                h.iter()
                    .filter(|(job, _)| Some(*job) != self.rt.craft_acting)
                    .map(|(_, n)| n)
                    .sum()
            })
    }

    pub(crate) fn plan_craft_jobs(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        for j in 0..self.craft_jobs.len() {
            for k in 0..self.craft_jobs[j].steps.len() {
                if !self.craft_jobs[j].ready(k) {
                    continue;
                }
                match self.craft_jobs[j].steps[k].kind.clone() {
                    StepKind::Machine { batch, run: None } => {
                        if self.machine_runs.len() < MAX_OPEN_RUNS {
                            let id = self.start_machine_run(batch.clone());
                            self.craft_jobs[j].steps[k].kind = StepKind::Machine {
                                batch,
                                run: Some(id),
                            };
                        }
                    }
                    StepKind::Machine { run: Some(run), .. } => {
                        match self.machine_runs.iter().find(|r| r.id == run) {
                            None => self.craft_jobs[j].finish(k),
                            Some(r) if r.loaded => self.craft_jobs[j].release(k),
                            Some(_) => {}
                        }
                    }
                    StepKind::Hand {
                        station, output, ..
                    } => {
                        let at = if station == TABLE {
                            self.rt.tables.first().copied()
                        } else {
                            self.block_station_at(w, &station, &mut None)
                        };
                        let Some(at) = at else { continue };
                        let (job, step) = (self.craft_jobs[j].id, k as u32);
                        board.push(Job {
                            key: JobKey::CraftStep {
                                job,
                                step,
                                work: Work::Craft,
                            },
                            at,
                            urgent: false,
                            detail: Detail::CraftStep {
                                job,
                                step,
                                item: output,
                            },
                        });
                    }
                }
            }
        }
        self.craft_jobs.retain(|j| j.steps.iter().any(|s| !s.done));
        self.hold_craft_stock(w);
    }

    pub(crate) fn stage_craft_step(
        &mut self,
        w: &dyn World,
        (job, step): (u32, u32),
        at: Pos,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let gone = || Reason::Refused("order withdrawn".into());
        let entry = self
            .craft_jobs
            .iter()
            .find(|j| j.id == job)
            .and_then(|j| j.steps.get(step as usize))
            .filter(|s| !s.done)
            .cloned()
            .ok_or_else(gone)?;
        let StepKind::Hand {
            runs,
            output,
            count,
            tools,
            ..
        } = entry.kind
        else {
            return Err(gone());
        };
        if self.work_spot_blocked(w, at) {
            return Err(Reason::WorkSpotBlocked);
        }
        self.rt.craft_acting = Some(job);
        let fetched = entry
            .inputs
            .iter()
            .try_for_each(|(item, n)| self.fetch(w, item, *n, at, cargo, stages, reserved))
            .and_then(|()| self.fetch_tools(w, &tools, at, cargo, stages, reserved));
        self.rt.craft_acting = None;
        fetched?;
        let made = count * runs.len() as u32;
        for inputs in runs {
            let recipe = Recipe {
                inputs,
                output: output.clone(),
                count,
                execution: None,
            };
            stages.push(Stage::timed(at, Action::Craft { recipe }, 10));
        }
        let dest = self
            .rt
            .stockpiles
            .iter()
            .copied()
            .min_by_key(|p| manhattan(*p, at))
            .ok_or(Reason::NoStorageSpace)?;
        stages.push(Stage::new(
            dest,
            Action::Put {
                to: dest,
                face: Face::Up,
                item: output,
                count: made,
            },
        ));
        for (item, n) in tools {
            stages.push(Stage::new(
                dest,
                Action::Put {
                    to: dest,
                    face: Face::Up,
                    item,
                    count: n,
                },
            ));
        }
        stages.push(Stage::new(dest, Action::CraftDone { job, step }));
        Ok(())
    }

    pub(crate) fn finish_craft_step(&mut self, job: u32, step: u32) {
        if let Some(j) = self.craft_jobs.iter_mut().find(|j| j.id == job)
            && (step as usize) < j.steps.len()
            && !j.steps[step as usize].done
        {
            j.finish(step as usize);
            self.rt.last_plan = None;
        }
    }

    /// The build path's fallback when the plain craft chain cannot make `item`.
    pub(crate) fn request_build_craft(&mut self, w: &dyn World, item: &str, count: u32) {
        let now = self.rt.last_tick.unwrap_or(0);
        if self
            .rt
            .craft_retry
            .get(item)
            .is_some_and(|&until| until > now)
        {
            return;
        }
        if self
            .request_craft_job(w, item, count, Requester::Build)
            .is_err()
        {
            self.rt
                .craft_retry
                .insert(item.to_owned(), now + RETRY_TICKS);
        }
    }
}
