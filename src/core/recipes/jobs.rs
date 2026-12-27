//! #711: a planned recipe tree carried out as colony jobs, with its materials held for it.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::fuel;
use super::gather::gatherables;
use super::plan::{self, Allocation, Gatherable, Machine, Preview, Source, Stack, stations_wanted};
use super::campfire::{self, CAMPFIRE};
use super::run::{MachineBatch, SLOT_MACHINES};
use super::{BlockId, Consumption, Ingredient, Metadata, Recipe as GraphRecipe, RecipeRegistry};
use crate::core::bills::Standing;
use crate::core::camp::{Camp, TaskKind};
use crate::core::craft_orders::hand_item;
use crate::core::craft_permission::{Answer, Station};
use crate::core::furnace_orders;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::modules::{RequestKind, RequestSource, RequestStatus, Scope, hut_needs};
use crate::core::stock::Category;
use crate::core::{
    COOKABLE, Counts, Face, Pos, Reason, Recipe, RecipeExecution, SmithRecipe, ToolKind, Work, World, garments,
    short,
};

const PLAN_BUDGET: Duration = Duration::from_millis(25);
const RETRY_TICKS: u64 = 200;
const MAX_JOBS: usize = 8;
/// The most runs one hand step or machine batch takes; a bigger plan step is split.
const MAX_BATCH_RUNS: usize = 64;
const MAX_OPEN_RUNS: usize = 16;
/// The most runs of one machine kind a job holds at once; two keeps a mold in the machine between them.
const MAX_JOB_RUNS: usize = 2;
const TABLE: &str = "minecraft:crafting_table";
const STONECUTTER: &str = "minecraft:stonecutter";
const SMITHING_TABLE: &str = crate::core::smith_orders::SMITHING_TABLE;
const BREAD: &str = "minecraft:bread";
const BREAD_BATCH: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Requester {
    /// The colony itself: build orders, tools and food.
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
    /// A recipe the colony works on its own (builder shortages, table tools), as the job `key` names.
    Direct {
        key: JobKey,
        station: Station,
        /// A fixed place that overrides the station's (a crafter's bench).
        spot: Option<Pos>,
        recipe: Recipe,
        times: u32,
        /// The product stays with the worker, as a new tool does.
        tool: bool,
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
    /// Raw materials the colony has to gather before the steps are planned (#706).
    #[serde(default)]
    pub wants: BTreeMap<String, u32>,
    /// Nothing the colony does would bring them any more.
    #[serde(default)]
    pub stuck: bool,
}

/// A planned order: its steps, the materials it holds, and those still to gather.
pub(crate) struct Planned {
    pub steps: Vec<CraftStep>,
    pub held: BTreeMap<String, u32>,
    pub wants: BTreeMap<String, u32>,
}

impl StepKind {
    fn makes(&self, item: &str) -> bool {
        match self {
            StepKind::Hand { output, .. } => output == item,
            StepKind::Machine { batch, .. } => batch.outputs.iter().any(|(i, _)| i == item),
            StepKind::Direct { recipe, .. } => recipe.output == item,
        }
    }
}

impl CraftJob {
    pub(crate) fn makes(&self, item: &str) -> bool {
        self.waiting() && self.item == item || self.steps.iter().any(|s| s.kind.makes(item))
    }

    /// Whether the order still waits for raw materials to be gathered.
    pub fn waiting(&self) -> bool {
        !self.wants.is_empty()
    }

    pub(crate) fn direct(&self) -> bool {
        self.steps.iter().any(|s| matches!(s.kind, StepKind::Direct { .. }))
    }

    fn open_runs(&self, machine: &str) -> usize {
        self.steps
            .iter()
            .filter(|s| !s.done)
            .filter(|s| matches!(&s.kind, StepKind::Machine { batch, run: Some(_) } if batch.machine == machine))
            .count()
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
    /// Raw materials, and how many, that are neither stored nor to be had.
    Missing(Vec<(String, u32)>),
    Refused(String),
    NoPlan,
    Unsupported,
    Open,
    TooMany,
}

fn item_id(i: &Ingredient) -> Option<&str> {
    match i {
        Ingredient::Item { id, .. } => Some(id),
        _ => None,
    }
}

/// Deals a plan step's consumed materials into its runs, following the recipe's inputs in order.
fn per_run(step: &plan::Step, recipe: &GraphRecipe) -> Option<Vec<Vec<(String, u64)>>> {
    let runs = usize::try_from(step.runs).ok().filter(|&r| r > 0)?;
    let mut lots = step
        .allocations
        .iter()
        .filter(|a| !a.reusable)
        .map(|a| item_id(&a.stack.ingredient).map(|i| (i.to_owned(), a.stack.amount)))
        .collect::<Option<VecDeque<_>>>()?;
    let mut out = vec![Vec::new(); runs];
    let consumed = recipe
        .inputs
        .as_ref()?
        .iter()
        .filter(|i| i.consumption == Consumption::Consumed);
    for input in consumed {
        for one in &mut out {
            let mut want = input.amount?;
            while want > 0 {
                let (item, left) = lots.front_mut()?;
                let take = want.min(*left);
                one.push((item.clone(), take));
                want -= take;
                *left -= take;
                if *left == 0 {
                    lots.pop_front();
                }
            }
        }
    }
    lots.is_empty().then_some(out)
}

/// One total per item.
fn totals<'a>(lots: impl IntoIterator<Item = &'a (String, u64)>) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::<String, u64>::new();
    for (item, n) in lots {
        *out.entry(item.clone()).or_default() += n;
    }
    out
}

fn counted(lots: BTreeMap<String, u64>) -> Result<Vec<(String, u32)>, CraftError> {
    lots.into_iter()
        .map(|(item, n)| {
            u32::try_from(n)
                .map(|n| (item, n))
                .map_err(|_| CraftError::Unsupported)
        })
        .collect()
}

/// The plan step cut down to some of its runs, for one machine batch.
fn part_of(step: &plan::Step, runs: &[Vec<(String, u64)>]) -> plan::Step {
    let len = runs.len() as u64;
    let mut allocations: Vec<Allocation> = step
        .allocations
        .iter()
        .filter(|a| a.reusable)
        .cloned()
        .collect();
    allocations.extend(totals(runs.iter().flatten()).into_iter().map(|(id, amount)| {
        Allocation {
            id: 0,
            source: Source::Stock(0),
            stack: Stack {
                ingredient: Ingredient::Item {
                    id,
                    metadata: Metadata::IdOnly,
                },
                amount,
            },
            reusable: false,
            reserved_amount: amount,
        }
    }));
    plan::Step {
        recipe_id: step.recipe_id.clone(),
        machine: step.machine.clone(),
        runs: len,
        prerequisites: Vec::new(),
        allocations,
        outputs: step
            .outputs
            .iter()
            .map(|o| Stack {
                ingredient: o.ingredient.clone(),
                amount: o.amount / step.runs * len,
            })
            .collect(),
    }
}

/// One job step cut from a plan step, with what it takes and what it makes.
struct Part {
    kind: StepKind,
    inputs: Vec<(String, u32)>,
    made: Vec<(String, u32)>,
}

/// A smithing run is template, gear, addition; the upgrade reads the gear first.
fn gear_first(run: &[(String, u64)]) -> Result<Vec<(String, u32)>, CraftError> {
    let [template, gear, addition] = run else {
        return Err(CraftError::Unsupported);
    };
    [gear, template, addition]
        .into_iter()
        .map(|(item, n)| Ok((item.clone(), u32::try_from(*n).map_err(|_| CraftError::Unsupported)?)))
        .collect()
}

fn hand_parts(step: &plan::Step, runs: &[Vec<(String, u64)>]) -> Result<Vec<Part>, CraftError> {
    let bad = CraftError::Unsupported;
    let [output] = step.outputs.as_slice() else {
        return Err(bad);
    };
    let item = item_id(&output.ingredient).ok_or_else(|| bad.clone())?;
    if output.amount % step.runs != 0 {
        return Err(bad);
    }
    let count = u32::try_from(output.amount / step.runs).map_err(|_| bad.clone())?;
    let mut needed = BTreeMap::<String, u64>::new();
    for a in step.allocations.iter().filter(|a| a.reusable) {
        let tool = item_id(&a.stack.ingredient).ok_or_else(|| bad.clone())?;
        *needed.entry(tool.to_owned()).or_default() += a.stack.amount;
    }
    let tools = counted(needed)?;
    runs.chunks(MAX_BATCH_RUNS)
        .map(|chunk| -> Result<Part, CraftError> {
            let smithing = step.machine.kind.0 == SMITHING_TABLE;
            let kind = StepKind::Hand {
                station: step.machine.kind.0.clone(),
                runs: chunk
                    .iter()
                    .map(|one| if smithing { gear_first(one) } else { counted(totals(one)) })
                    .collect::<Result<_, _>>()?,
                output: item.to_owned(),
                count,
                tools: tools.clone(),
            };
            Ok(Part {
                kind,
                inputs: counted(totals(chunk.iter().flatten()))?,
                made: vec![(item.to_owned(), count * chunk.len() as u32)],
            })
        })
        .collect()
}

/// As few batches as the machine's slots allow (the energizing orb takes one item per slot).
fn machine_parts(
    step: &plan::Step,
    recipe: &GraphRecipe,
    runs: &[Vec<(String, u64)>],
) -> Result<Vec<Part>, CraftError> {
    let (size, batches) = (1..=runs.len().min(MAX_BATCH_RUNS))
        .rev()
        .find_map(|size| {
            runs.chunks(size)
                .map(|chunk| MachineBatch::from_step(&part_of(step, chunk), recipe).ok())
                .collect::<Option<Vec<_>>>()
                .map(|batches| (size, batches))
        })
        .ok_or(CraftError::Unsupported)?;
    batches
        .into_iter()
        .zip(runs.chunks(size))
        .map(|(batch, chunk)| -> Result<Part, CraftError> {
            Ok(Part {
                inputs: counted(totals(chunk.iter().flatten()))?,
                made: batch.outputs.clone(),
                kind: StepKind::Machine { batch, run: None },
            })
        })
        .collect()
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
    // A tool shared by several steps keeps one allocation id and is held once.
    let mut tools = BTreeSet::new();
    for step in &plan.steps {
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
        }
    }
    let mut out = Vec::<CraftStep>::new();
    let mut spans = Vec::<Range<usize>>::new();
    for (step, mut feeds) in plan.steps.iter().zip(feeds) {
        let recipe = registry
            .graph()
            .recipes
            .iter()
            .find(|r| r.id == step.recipe_id)
            .ok_or_else(|| bad.clone())?;
        let runs = per_run(step, recipe).ok_or_else(|| bad.clone())?;
        let station = step.machine.kind.0.as_str();
        let parts = if station == TABLE || station == STONECUTTER || station == SMITHING_TABLE {
            hand_parts(step, &runs)?
        } else {
            machine_parts(step, recipe, &runs)?
        };
        let mut after = Vec::new();
        for &k in &step.prerequisites {
            after.extend(spans.get(k).cloned().ok_or_else(|| bad.clone())?);
        }
        let first = out.len();
        for Part { kind, inputs, made } in parts {
            let mut after = after.clone();
            // Parts of one step that share a tool take turns with it.
            if matches!(&kind, StepKind::Hand { tools, .. } if !tools.is_empty()) && out.len() > first
            {
                after.push(out.len() - 1);
            }
            let mut fed = Vec::new();
            for (item, n) in made {
                if let Some(rest) = feeds.get_mut(&item) {
                    let take = n.min(*rest);
                    if take > 0 {
                        *rest -= take;
                        fed.push((item, take));
                    }
                }
            }
            out.push(CraftStep {
                kind,
                after,
                inputs,
                feeds: fed,
                released: false,
                done: false,
            });
        }
        spans.push(first..out.len());
    }
    Ok((out, held))
}

/// Whose work a hand-made item is: the cook's, the tailor's, the smith's or the crafter's.
fn trade_of(item: &str) -> Work {
    let path = short(item);
    let cloth = path.starts_with("leather_")
        || ["_wool", "_carpet", "_banner"].iter().any(|s| path.ends_with(s));
    let metal = path == "shears"
        || ["_ingot", "_nugget", "_pickaxe", "_axe", "_shovel", "_hoe"]
            .iter()
            .any(|s| path.ends_with(s));
    match Category::of(item) {
        Category::Food => Work::Cook,
        _ if cloth || garments::parse_item_id(item).is_some() => Work::Tailor,
        Category::Apparel | Category::Weapons => Work::Smith,
        _ if metal => Work::Smith,
        _ => Work::Craft,
    }
}

/// The items that serve as a tool of `kind`, best first.
fn tool_items(kind: ToolKind) -> Vec<String> {
    match kind {
        ToolKind::Shears | ToolKind::Rod => vec![format!("minecraft:{}", kind.suffix())],
        _ => ["iron", "stone", "wooden"]
            .iter()
            .map(|material| format!("minecraft:{material}{}", kind.suffix()))
            .collect(),
    }
}

impl Camp {
    /// The station kinds of `wanted` the camp has.
    fn craft_stations(&self, w: &dyn World, wanted: BTreeSet<String>) -> Vec<Machine> {
        wanted
            .into_iter()
            .filter(|kind| match kind.as_str() {
                TABLE => !self.rt.tables.is_empty(),
                STONECUTTER | SMITHING_TABLE => self.block_station_at(w, kind, &mut None).is_some(),
                CAMPFIRE => self.machines_of(w, CAMPFIRE).into_iter().any(|p| campfire::lit(w, p)),
                other => {
                    SLOT_MACHINES.iter().any(|m| m.0 == other)
                        && self
                            .machines_of(w, other)
                            .into_iter()
                            .any(|p| w.container(p).is_some())
                }
            })
            .map(|k| Machine {
                id: k.clone(),
                kind: BlockId(k),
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
        // A player's order takes over what the colony only meant to do.
        if matches!(requester, Requester::Player(_)) && self.drop_idle_direct(|_| true) {
            self.hold_craft_stock(w);
        }
        if self.craft_jobs.iter().any(|j| j.item == item) || self.hand_crafting(w, item) {
            return Err(CraftError::Open);
        }
        if self.craft_jobs.iter().filter(|j| !j.direct()).count() >= MAX_JOBS {
            return Err(CraftError::TooMany);
        }
        // Only a player's order sends the colony gathering; its own wants wait for what is stored.
        let gather = matches!(requester, Requester::Player(_));
        let Planned { mut steps, held, wants } = self.plan_order(w, item, count, gather, true)?;
        if !wants.is_empty() {
            steps.clear();
        }
        let mut job = CraftJob {
            id: 0,
            item: item.to_owned(),
            count,
            requester,
            steps,
            held,
            wants,
            stuck: false,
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
                    StepKind::Direct { recipe, .. } => vec![recipe.output.clone()],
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

    /// Plans `count` of `item` from stock; with `gather`, what is not stored may be fetched from the world.
    pub(crate) fn plan_order(
        &self,
        w: &dyn World,
        item: &str,
        count: u32,
        gather: bool,
        explain: bool,
    ) -> Result<Planned, CraftError> {
        let registry = w.recipe_registry().ok_or(CraftError::NoRecipes)?;
        let wanted = stations_wanted(&registry, item);
        if wanted.is_empty() {
            return Err(CraftError::NoPlan);
        }
        let exact = Metadata::Exact {
            components: None,
            damage: None,
        };
        let mut counts = self.craft_stock(w);
        counts.remove(item);
        let stock: Vec<Stack> = counts
            .iter()
            .map(|(id, &n)| Stack {
                ingredient: Ingredient::Item {
                    id: id.clone(),
                    metadata: exact.clone(),
                },
                amount: u64::from(n),
            })
            .collect();
        let stations = self.craft_stations(w, wanted);
        let attempt = |found: &BTreeMap<String, u32>| {
            let (plan, mut wants) =
                Self::preview_order(&registry, item, count, &stock, &gatherables(found), &stations)?;
            Some(steps_of(&plan, &registry).and_then(|(mut steps, mut held)| {
                if steps.is_empty() {
                    return Err(CraftError::NoPlan);
                }
                fuel::plan_fuel(w, &mut steps, &mut held, &mut wants, &counts, found)?;
                Ok(Planned { steps, held, wants })
            }))
        };
        let mut found = BTreeMap::new();
        let mut planned = attempt(&found);
        if !matches!(planned, Some(Ok(_))) && gather {
            found = self.can_gather(w);
            found.remove(item);
            planned = attempt(&found).or(planned);
        }
        planned.unwrap_or_else(|| {
            let missing = (gather && explain)
                .then(|| Self::missing_raw(&registry, item, count, &stock, &found, &stations))
                .flatten();
            Err(Self::missing_error(missing))
        })
    }

    /// The planner's tree with what is gathered counted as stock, and how many of each that is.
    pub(crate) fn preview_order(
        registry: &RecipeRegistry,
        item: &str,
        count: u32,
        stock: &[Stack],
        gatherables: &[Gatherable],
        stations: &[Machine],
    ) -> Option<(plan::Plan, BTreeMap<String, u32>)> {
        let target = Ingredient::Item {
            id: item.to_owned(),
            metadata: Metadata::IdOnly,
        };
        let generation = registry.graph().generation;
        let Preview::Executable(mut plan) = plan::preview(
            Some(registry),
            generation,
            target,
            u64::from(count),
            stock,
            gatherables,
            stations,
            PLAN_BUDGET,
        ) else {
            return None;
        };
        let mut wants = BTreeMap::<String, u32>::new();
        let mut tools = BTreeSet::new();
        for a in plan.steps.iter_mut().flat_map(|s| s.allocations.iter_mut()) {
            if !matches!(a.source, Source::Gather(_)) {
                continue;
            }
            a.source = Source::Stock(0);
            if a.reusable && !tools.insert(a.id) {
                continue;
            }
            let n = if a.reusable { a.reserved_amount } else { a.stack.amount };
            let want = wants.entry(item_id(&a.stack.ingredient)?.to_owned()).or_default();
            *want = want.saturating_add(u32::try_from(n).ok()?);
        }
        Some((plan, wants))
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
        // Whoever was on it stops; what they carry goes back to storage with the rest of their load.
        for i in 0..self.colonists.len() {
            let on_it = self.colonists[i].task.as_ref().is_some_and(|t| {
                t.stages.iter().any(
                    |s| matches!(s.action, Action::CraftDone { job, .. } if job == id),
                )
            });
            if on_it {
                self.abort(i);
            }
        }
        self.rt.last_plan = None;
        true
    }

    /// Whether a colonist is on step `step` of craft job `id`, or on any step of it for `None`.
    pub(crate) fn craft_worked(&self, id: u32, step: Option<u32>) -> bool {
        self.colonists
            .iter()
            .filter_map(|c| c.task.as_ref())
            .flat_map(|t| t.stages.iter())
            .any(|s| {
                matches!(s.action, Action::CraftDone { job, step: k }
                    if job == id && step.is_none_or(|want| want == k))
            })
    }

    fn forget_crafts(&mut self, ids: &[u32]) {
        self.craft_jobs.retain(|j| !ids.contains(&j.id));
        for holds in self.rt.craft_holds.values_mut() {
            holds.retain(|(job, _)| !ids.contains(job));
        }
    }

    /// A direct job nobody is on and that made nothing yet.
    pub(crate) fn idle_direct(&self, job: &CraftJob) -> bool {
        job.direct() && !job.steps.iter().any(|s| s.done) && !self.craft_worked(job.id, None)
    }

    /// Drops idle direct jobs: the planners start them afresh from the stock, stations and orders
    /// of this pass.
    pub(crate) fn drop_idle_direct(&mut self, which: impl Fn(&CraftJob) -> bool) -> bool {
        let ids: Vec<u32> = self
            .craft_jobs
            .iter()
            .filter(|j| which(j) && self.idle_direct(j))
            .map(|j| j.id)
            .collect();
        self.forget_crafts(&ids);
        !ids.is_empty()
    }

    /// Lets go of the materials of every direct job nobody is on, begun or not.
    pub(crate) fn drop_unworked_direct(&mut self) -> bool {
        let ids: Vec<u32> = self
            .craft_jobs
            .iter()
            .filter(|j| j.direct() && !self.craft_worked(j.id, None))
            .map(|j| j.id)
            .collect();
        self.forget_crafts(&ids);
        !ids.is_empty()
    }

    /// Whether some colonist could ever take the direct job `key`.
    fn can_take(&self, key: &JobKey) -> bool {
        let work = key.work();
        (!matches!(key, JobKey::Craft { .. }) || self.research.has("Metallurgy"))
            && self.colonists.iter().any(|c| {
                c.prisoner.is_none()
                    && c.child_until.is_none()
                    && (c.priorities.get(work).is_some() || c.hired == Some(work))
            })
    }

    /// One job of direct steps, producers first, holding what they draw from stock.
    pub(crate) fn start_direct_craft(&mut self, w: &dyn World, kinds: Vec<StepKind>) -> bool {
        let mut steps = Vec::<CraftStep>::new();
        let mut held = BTreeMap::<String, u32>::new();
        // What each step makes that no later step has taken yet.
        let mut spare = Vec::<(String, u32)>::new();
        for kind in kinds {
            let StepKind::Direct { key, recipe, times, .. } = &kind else {
                return false;
            };
            if !self.can_take(key) {
                return false;
            }
            let mut after = Vec::new();
            let mut inputs = Vec::new();
            for (item, n) in &recipe.inputs {
                let total = n.saturating_mul(*times);
                let mut rest = total;
                for (k, (made, left)) in spare.iter_mut().enumerate() {
                    let take = if made == item { rest.min(*left) } else { 0 };
                    if take == 0 {
                        continue;
                    }
                    *left -= take;
                    rest -= take;
                    steps[k].feeds.push((item.clone(), take));
                    if !after.contains(&k) {
                        after.push(k);
                    }
                }
                if rest > 0 {
                    *held.entry(item.clone()).or_default() += rest;
                }
                inputs.push((item.clone(), total));
            }
            spare.push((recipe.output.clone(), recipe.count.saturating_mul(*times)));
            steps.push(CraftStep {
                kind,
                after,
                inputs,
                feeds: Vec::new(),
                released: false,
                done: false,
            });
        }
        let Some((item, _)) = spare.last().cloned() else {
            return false;
        };
        let count: u32 = steps
            .iter()
            .filter_map(|s| match &s.kind {
                StepKind::Direct { recipe, times, .. } if recipe.output == item => {
                    Some(recipe.count.saturating_mul(*times))
                }
                _ => None,
            })
            .sum();
        let id = self.next();
        self.craft_jobs.push(CraftJob {
            id,
            item,
            count,
            requester: Requester::Build,
            steps,
            held,
            wants: BTreeMap::new(),
            stuck: false,
        });
        self.hold_craft_stock(w);
        true
    }

    fn stored_or_carried(&self, w: &dyn World, item: &str) -> u32 {
        let stored: u32 = self.stock_places().map(|p| self.held(w, p, item)).sum();
        let carried: u32 = self.colonists.iter().filter_map(|c| w.cargo(c.id).get(item).copied()).sum();
        stored + carried
    }

    /// Puts the ready steps of the direct jobs on the board under their own job keys.
    pub(crate) fn plan_direct_crafts(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let mut stonecutter = None;
        let mut stuck = Vec::new();
        for j in 0..self.craft_jobs.len() {
            let id = self.craft_jobs[j].id;
            for k in 0..self.craft_jobs[j].steps.len() {
                if !self.craft_jobs[j].ready(k) {
                    continue;
                }
                let StepKind::Direct { key, station, spot, recipe, .. } =
                    self.craft_jobs[j].steps[k].kind.clone()
                else {
                    continue;
                };
                if board.iter().any(|job| job.key == key) {
                    continue;
                }
                let short: Vec<&String> = self.craft_jobs[j].steps[k]
                    .inputs
                    .iter()
                    .filter(|(item, n)| self.stored_or_carried(w, item) < *n)
                    .map(|(item, _)| item)
                    .collect();
                // An electric furnace is still at work on an earlier step.
                if short.iter().any(|item| self.machine_owes(w, item)) {
                    continue;
                }
                // A begun chain whose materials went missing is planned anew.
                if !short.is_empty()
                    && self.craft_jobs[j].steps.iter().any(|s| s.done)
                    && !self.craft_worked(id, None)
                {
                    stuck.push(id);
                    break;
                }
                let at = spot.or_else(|| match station {
                    Station::Hand => self.rt.stockpiles.first().copied(),
                    Station::Table => self.rt.tables.first().copied(),
                    Station::Stonecutter => self.block_station_at(w, STONECUTTER, &mut stonecutter),
                    Station::Furnace => self.rt.smelters.first().copied(),
                });
                let Some(mut at) = at else {
                    // A station that is gone must not keep the materials.
                    if !self.craft_worked(id, None) {
                        stuck.push(id);
                    }
                    break;
                };
                if station == Station::Furnace {
                    if self.machine_owes(w, &recipe.output) {
                        continue;
                    }
                    if furnace_orders::machine_runs(&recipe)
                        && self.rt.smelters.iter().any(|&p| self.takes_handoff(w, p, &recipe))
                    {
                        let Some(machine) = self.idle_machine(w, &recipe, board) else {
                            continue;
                        };
                        at = machine;
                    }
                }
                if station == Station::Stonecutter
                    && let StepKind::Direct { recipe, .. } = &mut self.craft_jobs[j].steps[k].kind
                    && let Some(RecipeExecution::Stonecutting(execution)) = &mut recipe.execution
                {
                    execution.station = Some(at);
                }
                board.push(Job {
                    key,
                    at,
                    urgent: false,
                    detail: Detail::CraftStep {
                        job: id,
                        step: k as u32,
                        item: recipe.output,
                    },
                });
            }
        }
        self.forget_crafts(&stuck);
        self.hold_craft_stock(w);
    }

    /// Cancels a player's order; the colony's own jobs end by forbidding the item.
    pub fn cancel_player_craft(&mut self, id: u32) -> bool {
        self.craft_jobs
            .iter()
            .any(|j| j.id == id && matches!(j.requester, Requester::Player(_)))
            && self.cancel_craft_job(id)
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
            let mut out = self.tools_out(w, job);
            for (k, step) in job.steps.iter().enumerate().filter(|(_, s)| !s.done && !s.released) {
                if !matches!(step.kind, StepKind::Machine { .. })
                    && self.craft_worked(job.id, Some(k as u32))
                {
                    for (item, n) in &step.inputs {
                        *out.entry(item.clone()).or_default() += n;
                    }
                }
            }
            for (item, &need) in &job.held {
                let mut rest = need.saturating_sub(out.get(item).copied().unwrap_or(0));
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
                let n = rest.min(self.rt.net.items.get(item).copied().unwrap_or(0).saturating_sub(taken.get(&(crate::core::net_stock::POOL, item.clone())).copied().unwrap_or(0)));
                if n > 0 {
                    let key = (crate::core::net_stock::POOL, item.clone());
                    *taken.entry(key.clone()).or_default() += n;
                    holds.entry(key).or_default().push((job.id, n));
                }
            }
        }
        self.rt.craft_holds = holds;
    }

    /// Tools of `job` inside its machines or in its workers' hands, which need no second one held.
    fn tools_out(&self, w: &dyn World, job: &CraftJob) -> BTreeMap<String, u32> {
        let mut out = BTreeMap::<String, u32>::new();
        for (k, step) in job.steps.iter().enumerate().filter(|(_, s)| !s.done) {
            let (tools, run) = match &step.kind {
                StepKind::Hand { tools, .. } => (tools, None),
                StepKind::Machine {
                    batch,
                    run: Some(run),
                } => (&batch.reusable, Some(*run)),
                StepKind::Machine { .. } | StepKind::Direct { .. } => continue,
            };
            if let Some(r) = run.and_then(|id| self.machine_runs.iter().find(|r| r.id == id)) {
                for (item, n) in r.tools_inside() {
                    *out.entry(item.clone()).or_default() += n;
                }
            }
            let working = self.colonists.iter().filter(|c| {
                match c.task.as_ref().map(|t| &t.kind) {
                    Some(TaskKind::Job(JobKey::CraftStep { job: j, step, .. })) => {
                        *j == job.id && *step as usize == k
                    }
                    Some(TaskKind::Job(JobKey::MachineRun { run: r })) => run == Some(*r),
                    _ => false,
                }
            });
            for c in working {
                let cargo = w.cargo(c.id);
                for (item, n) in tools {
                    *out.entry(item.clone()).or_default() +=
                        cargo.get(item).copied().unwrap_or(0).min(*n);
                }
            }
        }
        out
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

    /// Whether step `step` of craft job `job` makes `item`.
    pub(crate) fn craft_step_makes(&self, job: u32, step: u32, item: &str) -> bool {
        self.craft_jobs
            .iter()
            .find(|j| j.id == job)
            .and_then(|j| j.steps.get(step as usize))
            .is_some_and(|s| s.kind.makes(item))
    }

    /// Whether a machine of kind `station` stayed silent with a batch in it.
    pub(crate) fn station_unpowered(&self, station: &str) -> bool {
        self.machine_runs
            .iter()
            .any(|r| r.no_power && r.batch.machine == station)
    }

    pub(crate) fn craft_job_unpowered(&self, job: &CraftJob) -> bool {
        job.steps.iter().filter(|s| !s.done).any(|s| {
            matches!(s.kind, StepKind::Machine { run: Some(run), .. }
                if self.machine_runs.iter().any(|r| r.id == run && r.no_power))
        })
    }

    /// The trade that makes `item` by hand, or the crafter when nobody takes that trade.
    fn craft_work(&self, item: &str) -> Work {
        let trade = trade_of(item);
        let staffed = self.colonists.iter().any(|c| {
            c.prisoner.is_none() && c.child_until.is_none() && c.priorities.get(trade).is_some()
        });
        if staffed { trade } else { Work::Craft }
    }

    /// Meals the cooks have in stock.
    pub(crate) fn cooked_meals(&self, w: &dyn World) -> u32 {
        COOKABLE
            .iter()
            .map(|(_, cooked)| *cooked)
            .chain([BREAD])
            .filter(|meal| !self.diet.forbids(meal))
            .map(|meal| self.stock(w, meal))
            .sum()
    }

    fn request_need(&mut self, w: &dyn World, item: &str, count: u32, board: &[Job]) {
        if !self.craft_jobs.iter().any(|j| j.makes(item))
            && !board.iter().any(|j| hand_item(&j.key) == Some(item))
        {
            self.request_build_craft(w, item, count);
        }
    }

    /// Tools and food the colony lacks, put on the same path as a build's missing items.
    fn request_needed_crafts(&mut self, w: &dyn World, board: &[Job]) {
        if self.colonists.is_empty()
            || (self.rt.stockpiles.is_empty() && self.rt.net.ready.is_empty())
            || w.recipe_registry().is_none()
        {
            return;
        }
        let mut have = Counts::new();
        for &p in &self.rt.stockpiles {
            for (item, n) in w.container(p).unwrap_or_default() {
                *have.entry(item).or_default() += n;
            }
        }
        self.add_network(&mut have);
        let asked: Vec<(RequestKind, String, u32)> = self
            .modules
            .board
            .list(Scope::Open)
            .into_iter()
            .filter(|r| r.status == RequestStatus::Open)
            .filter(|r| matches!(r.kind, RequestKind::Tool | RequestKind::Food))
            .filter_map(|r| {
                let RequestSource::Hut(hut) = r.from else {
                    return None;
                };
                // The shortfall now: the board's count may be from before the last delivery.
                hut_needs(self, hut, &have)
                    .into_iter()
                    .find(|need| need.0 == r.item)
                    .map(|need| (r.kind, r.item.clone(), need.2))
            })
            .collect();
        let mut tools: BTreeSet<ToolKind> = self
            .rt
            .tool_demand
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(kind, _)| *kind)
            .collect();
        for (kind, item, short_by) in asked {
            match ToolKind::ALL.into_iter().find(|k| k.matches(&item)) {
                Some(tool) if kind == RequestKind::Tool => {
                    tools.insert(tool);
                }
                _ => self.request_need(w, &item, short_by, board),
            }
        }
        self.request_tool_crafts(w, tools, board);
        let meals = self.cooked_meals(w);
        let cooking = !self.rt.stations.is_empty()
            && COOKABLE.iter().any(|(raw, cooked)| self.bill_standing(cooked) != Some(Standing::Satisfied) && self.stock(w, raw) > 0);
        if meals < self.meal_target && !cooking && !self.diet.forbids(BREAD) && self.bill_standing(BREAD).is_none() {
            let short_by = (self.meal_target - meals).min(BREAD_BATCH);
            self.request_need(w, BREAD, short_by, board);
        }
    }

    /// Wanted tools the table planner can't make from direct ingredients, gated by its research.
    fn request_tool_crafts(&mut self, w: &dyn World, wanted: BTreeSet<ToolKind>, board: &[Job]) {
        if !self.research.has("Metallurgy") {
            return;
        }
        let now = self.rt.last_tick.unwrap_or(0);
        for kind in wanted {
            let stored = self.stock_places().any(|p| {
                self.contents(w, p)
                    .is_some_and(|c| c.keys().any(|item| kind.matches(item)))
            });
            let tabled = !self.rt.tables.is_empty() && self.tool_recipe(w, kind).is_some();
            let ordered = self.craft_jobs.iter().any(|j| kind.matches(&j.item));
            let in_hand = board
                .iter()
                .map(|j| &j.key)
                .chain(self.rt.claims.keys())
                .filter_map(hand_item)
                .any(|item| kind.matches(item));
            let key = format!("tool:{}", kind.name());
            let waiting = self.rt.craft_retry.get(&key).is_some_and(|&t| t > now);
            if stored || tabled || ordered || in_hand || waiting {
                continue;
            }
            for item in tool_items(kind) {
                match self.request_craft_job(w, &item, 1, Requester::Build) {
                    Err(CraftError::NoPlan | CraftError::Unsupported | CraftError::Refused(_)) => {}
                    _ => break,
                }
            }
            self.rt.craft_retry.insert(key, now + RETRY_TICKS);
        }
    }

    pub(crate) fn plan_craft_jobs(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.request_needed_crafts(w, board);
        self.plan_waiting_crafts(w);
        for j in 0..self.craft_jobs.len() {
            for k in 0..self.craft_jobs[j].steps.len() {
                if !self.craft_jobs[j].ready(k) {
                    continue;
                }
                match self.craft_jobs[j].steps[k].kind.clone() {
                    StepKind::Machine { batch, run: None } => {
                        if self.machine_runs.len() < MAX_OPEN_RUNS
                            && self.craft_jobs[j].open_runs(&batch.machine) < MAX_JOB_RUNS
                        {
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
                            Some(r) if r.loaded && r.all_in() => self.craft_jobs[j].release(k),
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
                        // A claimed step keeps its key, or a second worker would take it.
                        let claimed = self.rt.claims.keys().find_map(|key| match key {
                            JobKey::CraftStep {
                                job: j,
                                step: s,
                                work,
                            } if (*j, *s) == (job, step) => Some(*work),
                            _ => None,
                        });
                        let work = claimed.unwrap_or_else(|| self.craft_work(&output));
                        board.push(Job {
                            key: JobKey::CraftStep { job, step, work },
                            at,
                            urgent: false,
                            detail: Detail::CraftStep {
                                job,
                                step,
                                item: output,
                            },
                        });
                    }
                    // `plan_direct_crafts` boards these.
                    StepKind::Direct { .. } => {}
                }
            }
        }
        self.craft_jobs.retain(|j| j.waiting() || j.steps.iter().any(|s| !s.done));
        self.hold_craft_stock(w);
    }

    pub(crate) fn stage_craft_step(
        &mut self,
        i: usize,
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
        let (station, runs, output, count, tools) = match entry.kind {
            StepKind::Hand {
                station,
                runs,
                output,
                count,
                tools,
            } => (station, runs, output, count, tools),
            StepKind::Direct {
                key,
                recipe,
                times,
                tool,
                ..
            } => {
                self.rt.craft_acting = Some(job);
                let staged = if tool {
                    self.stage_table_craft(w, &recipe, at, cargo, stages, reserved)
                        .map(|()| at)
                } else {
                    self.stage_prepare(w, i, &key, at, (&recipe, times), cargo, stages, reserved)
                };
                self.rt.craft_acting = None;
                stages.push(Stage::new(staged?, Action::CraftDone { job, step }));
                return Ok(());
            }
            StepKind::Machine { .. } => return Err(gone()),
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
        // Upgrading through the engine keeps the gear's enchantments and wear.
        let execution = (station == SMITHING_TABLE)
            .then(|| RecipeExecution::Smithing(SmithRecipe { upgrade: true, station: Some(at) }));
        for inputs in runs {
            let recipe = Recipe {
                inputs,
                output: output.clone(),
                count,
                execution: execution.clone(),
            };
            let ticks = w.material_data().work_ticks(&recipe.inputs, 10);
            stages.push(Stage::timed(at, Action::Craft { recipe }, ticks));
        }
        let dest = self
            .product_store(w, self.colonists[i].id, &output, at)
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
