//! Offline planning over a single immutable recipe and tag generation.

use super::machines::Machines;
use super::{BlockId, Consumption, Ingredient, Metadata, Recipe, RecipeRegistry, TagMembership};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub ingredient: Ingredient,
    pub amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gatherable {
    pub id: String,
    pub stack: Stack,
    pub eligible: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub id: String,
    pub kind: BlockId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    PendingGeneration,
    StaleGeneration { expected: u64, actual: u64 },
    UnknownSemantics,
    EmptyCandidates,
    MissingStation(BlockId),
    InsufficientStock(Ingredient),
    Cycle(Ingredient),
    NoKnownProducer(Ingredient),
    Overflow,
    SearchLimit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Stock(usize),
    Gather(String),
    Step(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allocation {
    pub id: u64,
    pub source: Source,
    pub stack: Stack,
    pub reusable: bool,
    /// Total reserved from this source; `stack.amount` is this step's use.
    pub reserved_amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub recipe_id: String,
    pub machine: Machine,
    pub runs: u64,
    pub prerequisites: Vec<usize>,
    pub allocations: Vec<Allocation>,
    pub outputs: Vec<Stack>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub requirement: Ingredient,
    pub amount: u64,
    pub allocations: Vec<Allocation>,
    pub children: Vec<TreeNode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub generation: u64,
    pub steps: Vec<Step>,
    pub tree: TreeNode,
    /// False when a feasible plan was found before the search reached a bound.
    pub search_complete: bool,
}

/// Diagnostic-only tree. It contains no allocations or executable operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialNode {
    requirement: Ingredient,
    amount: u64,
    recipe_id: Option<String>,
    blocker: Option<Blocker>,
    children: Vec<PartialNode>,
}

impl PartialNode {
    pub fn requirement(&self) -> &Ingredient {
        &self.requirement
    }
    pub fn amount(&self) -> u64 {
        self.amount
    }
    pub fn recipe_id(&self) -> Option<&str> {
        self.recipe_id.as_deref()
    }
    pub fn blocker(&self) -> Option<&Blocker> {
        self.blocker.as_ref()
    }
    pub fn children(&self) -> &[PartialNode] {
        &self.children
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialTree {
    generation: u64,
    root: PartialNode,
}

impl PartialTree {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn root(&self) -> &PartialNode {
        &self.root
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Executable(Plan),
    Blocked(PartialTree),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OperationKind {
    FetchStock(Allocation),
    Gather(Allocation),
    FetchProduced(Allocation),
    Craft { step: usize },
    MachineRun { step: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operation {
    pub kind: OperationKind,
    pub prerequisites: Vec<usize>,
}

impl Plan {
    pub fn validate_generation(&self, current: Option<u64>) -> Result<(), Blocker> {
        match current {
            None => Err(Blocker::PendingGeneration),
            Some(actual) if actual != self.generation => Err(Blocker::StaleGeneration {
                expected: self.generation,
                actual,
            }),
            Some(_) => Ok(()),
        }
    }

    pub fn operations(&self, registry: Option<&RecipeRegistry>) -> Result<Vec<Operation>, Blocker> {
        let registry = registry.ok_or(Blocker::PendingGeneration)?;
        self.validate_generation(Some(registry.graph().generation))?;
        let mut operations = Vec::new();
        let mut fetched = std::collections::HashMap::new();
        let mut step_operations = Vec::new();
        for (step_index, step) in self.steps.iter().enumerate() {
            let mut dependencies = Vec::new();
            for allocation in &step.allocations {
                dependencies.push(fetch(
                    &mut operations,
                    &mut fetched,
                    &step_operations,
                    allocation,
                )?);
            }
            for index in &step.prerequisites {
                dependencies.push(
                    *step_operations
                        .get(*index)
                        .ok_or(Blocker::UnknownSemantics)?,
                );
            }
            dependencies.sort_unstable();
            dependencies.dedup();
            let mut recipes = registry
                .graph()
                .recipes
                .iter()
                .filter(|r| r.id == step.recipe_id);
            let recipe = recipes.next().ok_or(Blocker::UnknownSemantics)?;
            if recipes.next().is_some() || recipe.station.as_ref() != Some(&step.machine.kind) {
                return Err(Blocker::UnknownSemantics);
            }
            let kind = operation_kind(registry.machines(), &recipe.kind, &step.machine.kind, step_index)
                .ok_or(Blocker::UnknownSemantics)?;
            step_operations.push(operations.len());
            operations.push(Operation {
                kind,
                prerequisites: dependencies,
            });
        }
        for allocation in &self.tree.allocations {
            fetch(&mut operations, &mut fetched, &step_operations, allocation)?;
        }
        Ok(operations)
    }
}

fn operation_kind(machines: &Machines, kind: &str, station: &BlockId, step: usize) -> Option<OperationKind> {
    match (kind, station.0.as_str()) {
        ("minecraft:crafting", "minecraft:crafting_table") => Some(OperationKind::Craft { step }),
        ("minecraft:stonecutting", "minecraft:stonecutter")
        | ("minecraft:smithing", "minecraft:smithing_table") => Some(OperationKind::MachineRun { step }),
        (kind, station) => machines.row(station).filter(|r| r.recipe == kind).map(|_| OperationKind::MachineRun { step }),
    }
}

fn fetch(
    operations: &mut Vec<Operation>,
    fetched: &mut std::collections::HashMap<u64, usize>,
    step_operations: &[usize],
    allocation: &Allocation,
) -> Result<usize, Blocker> {
    let mut reservation = allocation.clone();
    reservation.stack.amount = allocation.reserved_amount;
    let (kind, prerequisites) = match &allocation.source {
        Source::Stock(_) => (OperationKind::FetchStock(reservation.clone()), Vec::new()),
        Source::Gather(_) => (OperationKind::Gather(reservation.clone()), Vec::new()),
        Source::Step(index) => (
            OperationKind::FetchProduced(reservation),
            vec![
                *step_operations
                    .get(*index)
                    .ok_or(Blocker::UnknownSemantics)?,
            ],
        ),
    };
    if let Some(index) = fetched.get(&allocation.id) {
        if operations[*index].kind != kind || operations[*index].prerequisites != prerequisites {
            return Err(Blocker::UnknownSemantics);
        }
        return Ok(*index);
    }
    let index = operations.len();
    fetched.insert(allocation.id, index);
    operations.push(Operation {
        kind,
        prerequisites,
    });
    Ok(index)
}

fn reusable_use(reservations: &[Allocation], mut amount: u64) -> Vec<Allocation> {
    let mut uses = Vec::new();
    for reservation in reservations {
        if amount == 0 {
            break;
        }
        let mut usage = reservation.clone();
        usage.stack.amount = amount.min(reservation.reserved_amount);
        amount -= usage.stack.amount;
        uses.push(usage);
    }
    uses
}

#[derive(Clone, Debug)]
struct Lot {
    stack: Stack,
    source: Source,
}

#[derive(Clone, Debug)]
struct State {
    lots: Vec<Lot>,
    steps: Vec<Step>,
    reusable: Vec<(String, Ingredient, usize, u64, Vec<Allocation>)>,
    known_ticks: u64,
    untimed_runs: BTreeMap<String, u64>,
    next_allocation: u64,
    used_gather: bool,
}

#[derive(Clone, Debug)]
struct Search {
    path: Vec<usize>,
    widths: Vec<usize>,
    trace: Vec<PartialNode>,
    partial: Option<PartialNode>,
    capture_partial: bool,
    frames: usize,
    work: usize,
    deadline: Option<Instant>,
    exhausted: bool,
    producers: Producers,
}

/// The recipes that make each requirement, found once and kept until the recipes reload.
#[derive(Clone, Debug, Default)]
pub struct Producers {
    generation: u64,
    found: Vec<(Ingredient, Arc<[usize]>)>,
}

/// What a search may still do before it hands the tick back.
pub struct Slice {
    pub steps: usize,
    pub until: Option<Instant>,
}

impl Slice {
    pub const UNLIMITED: Slice = Slice { steps: usize::MAX, until: None };

    pub fn over(&self) -> bool {
        self.steps == 0 || self.until.is_some_and(|t| clock() >= t)
    }
}

/// The planner's clock; tests move it by hand, so no budget depends on the machine.
#[cfg(not(test))]
pub(crate) fn clock() -> Instant {
    Instant::now()
}

#[cfg(test)]
pub(crate) use test_clock::clock;

#[cfg(test)]
pub(crate) mod test_clock {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    thread_local! {
        static NOW: Cell<Option<Instant>> = const { Cell::new(None) };
        static STEP: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    }

    /// Every reading moves the clock on by `step`; it stands still unless a test sets one.
    pub(crate) fn set_step(step: Duration) {
        STEP.set(step);
    }

    pub(crate) fn clock() -> Instant {
        let now = NOW.get().unwrap_or_else(Instant::now) + STEP.get();
        NOW.set(Some(now));
        now
    }
}

/// A search that stops at the end of a slice and goes on later.
#[derive(Clone, Debug)]
pub struct Searching {
    initial: State,
    search: Search,
    generation: u64,
    target: Ingredient,
    amount: u64,
    best: Option<(Plan, bool, BTreeMap<String, u64>, u64)>,
    failure: Blocker,
    inconclusive: bool,
    passes: usize,
    /// The time all slices may take together.
    budget: Option<Duration>,
    spent: Duration,
    /// Ends at the first plan found, where only whether one exists matters.
    pub first_only: bool,
}

// Windows test threads have a small native stack; count dependencies and split
// continuations together so neither can overflow it before returning a blocker.
const MAX_SEARCH_FRAMES: usize = 24;
const MAX_SEARCH_WORK: usize = 16_384;

impl Search {
    fn producers(&mut self, registry: &RecipeRegistry, requirement: &Ingredient) -> Arc<[usize]> {
        if let Some((_, found)) = self.producers.found.iter().find(|(wanted, _)| wanted == requirement) {
            return found.clone();
        }
        let found: Arc<[usize]> = registry
            .graph()
            .recipes
            .iter()
            .enumerate()
            .filter(|(_, recipe)| {
                recipe.outputs.as_ref().is_some_and(|outputs| {
                    outputs.iter().any(|output| {
                        output.chance == Some(1.0)
                            && identified_output(&output.ingredient)
                            && matches(registry, requirement, &output.ingredient).unwrap_or(false)
                    })
                })
            })
            .map(|(i, _)| i)
            .collect();
        self.producers.found.push((requirement.clone(), found.clone()));
        found
    }

    fn choose(&mut self, width: usize) -> usize {
        let index = self.widths.len();
        self.widths.push(width);
        self.path.get(index).copied().unwrap_or(0).min(width - 1)
    }

    fn advance(&mut self) -> bool {
        self.path.resize(self.widths.len(), 0);
        for i in (0..self.widths.len()).rev() {
            if self.path[i] + 1 < self.widths[i] {
                self.path[i] += 1;
                self.path.truncate(i + 1);
                self.widths.clear();
                return true;
            }
        }
        false
    }
}

fn concrete(item: &Ingredient) -> bool {
    matches!(item, Ingredient::Item { id, metadata: Metadata::Exact { .. } } | Ingredient::Fluid { id, metadata: Metadata::Exact { .. } } if !id.is_empty())
}

fn identified_output(item: &Ingredient) -> bool {
    matches!(item, Ingredient::Item { id, metadata: Metadata::IdOnly } | Ingredient::Fluid { id, metadata: Metadata::IdOnly } if !id.is_empty())
        || concrete(item)
}

fn matches(
    registry: &RecipeRegistry,
    requirement: &Ingredient,
    stack: &Ingredient,
) -> Result<bool, Blocker> {
    Ok(matches_requirement(registry, requirement, stack, true)? == Some(true))
}

fn matches_requirement(
    registry: &RecipeRegistry,
    requirement: &Ingredient,
    stack: &Ingredient,
    standalone: bool,
) -> Result<Option<bool>, Blocker> {
    let tag = |id: &str, fluid: bool| -> Result<Option<bool>, Blocker> {
        let members = if fluid {
            registry.resolve_fluid_tag(registry.graph().generation, id)
        } else {
            registry.resolve_item_tag(registry.graph().generation, id)
        }
        .map_err(|_| Blocker::UnknownSemantics)?;
        match members {
            TagMembership::Members(members) if standalone && members.is_empty() => {
                Err(Blocker::EmptyCandidates)
            }
            TagMembership::Members(members) => Ok(Some(match (fluid, stack) {
                (false, Ingredient::Item { id, .. }) | (true, Ingredient::Fluid { id, .. }) => {
                    members.contains(id)
                }
                _ => false,
            })),
            _ => Err(Blocker::UnknownSemantics),
        }
    };
    let identity = |id: &str, metadata: &Metadata, other: &str, actual: &Metadata| {
        if id == other && *metadata != Metadata::IdOnly && *actual == Metadata::IdOnly {
            None
        } else {
            Some(id == other && (*metadata == Metadata::IdOnly || metadata == actual))
        }
    };
    match requirement {
        Ingredient::Item { id, metadata } | Ingredient::Fluid { id, metadata }
            if id.is_empty() || *metadata == Metadata::Unknown =>
        {
            Err(Blocker::UnknownSemantics)
        }
        Ingredient::Item { id, metadata } => Ok(match stack {
            Ingredient::Item {
                id: other,
                metadata: actual,
            } => identity(id, metadata, other, actual),
            _ => Some(false),
        }),
        Ingredient::Fluid { id, metadata } => Ok(match stack {
            Ingredient::Fluid {
                id: other,
                metadata: actual,
            } => identity(id, metadata, other, actual),
            _ => Some(false),
        }),
        Ingredient::ItemTag(id) => tag(id, false),
        Ingredient::FluidTag(id) => tag(id, true),
        Ingredient::AnyOf(parts) if parts.is_empty() && standalone => Err(Blocker::EmptyCandidates),
        Ingredient::AllOf(parts) if parts.is_empty() && standalone => Err(Blocker::EmptyCandidates),
        Ingredient::AnyOf(parts) | Ingredient::AllOf(parts) => {
            let any = matches!(requirement, Ingredient::AnyOf(_));
            let mut found = Some(!any && !parts.is_empty());
            for part in parts {
                found = match (found, matches_requirement(registry, part, stack, false)?) {
                    (Some(a), _) if a == any => Some(any),
                    (_, Some(b)) if b == any => Some(any),
                    (Some(_), Some(_)) => Some(!any),
                    _ => None,
                };
            }
            Ok(found)
        }
        Ingredient::Difference { base, excluded } => {
            let include = matches_requirement(registry, base, stack, false)?;
            let exclude = matches_requirement(registry, excluded, stack, false)?;
            Ok(match (include, exclude) {
                (Some(false), _) | (_, Some(true)) => Some(false),
                (Some(true), Some(false)) => Some(true),
                _ => None,
            })
        }
        Ingredient::Unknown => Err(Blocker::UnknownSemantics),
    }
}

/// How deep the station search follows recipe inputs.
const STATION_DEPTH: usize = 8;
const STATION_IDS: usize = 500;

fn ingredient_ids(registry: &RecipeRegistry, ingredient: &Ingredient, out: &mut BTreeSet<String>) {
    let generation = registry.graph().generation;
    let members = match ingredient {
        Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } => {
            out.insert(id.clone());
            return;
        }
        Ingredient::ItemTag(tag) => registry.resolve_item_tag(generation, tag),
        Ingredient::FluidTag(tag) => registry.resolve_fluid_tag(generation, tag),
        Ingredient::AnyOf(parts) | Ingredient::AllOf(parts) => {
            parts.iter().for_each(|p| ingredient_ids(registry, p, out));
            return;
        }
        Ingredient::Difference { base, .. } => return ingredient_ids(registry, base, out),
        Ingredient::Unknown => return,
    };
    if let Ok(TagMembership::Members(members)) = members {
        out.extend(members.iter().cloned());
    }
}

/// The station kinds of every recipe that can feed `item`, so only those are searched for.
pub fn stations_wanted(registry: &RecipeRegistry, item: &str) -> BTreeSet<String> {
    feeding(registry, item).0
}

/// `item` and everything its recipes take, as far down as the station search goes.
pub fn ids_wanted(registry: &RecipeRegistry, item: &str) -> BTreeSet<String> {
    feeding(registry, item).1
}

fn feeding(registry: &RecipeRegistry, item: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut seen: BTreeSet<String> = [item.to_owned()].into();
    let mut frontier = seen.clone();
    let mut stations = BTreeSet::new();
    for _ in 0..STATION_DEPTH {
        let mut next = BTreeSet::new();
        let feeding: BTreeSet<usize> = frontier.iter().flat_map(|id| registry.makers(id)).copied().collect();
        for recipe in feeding.iter().map(|&i| &registry.graph().recipes[i]) {
            stations.extend(recipe.station.iter().map(|s| s.0.clone()));
            for input in recipe.inputs.iter().flatten() {
                ingredient_ids(registry, &input.ingredient, &mut next);
            }
        }
        next.retain(|id| !seen.contains(id));
        if next.is_empty() || seen.len() >= STATION_IDS {
            break;
        }
        seen.extend(next.iter().cloned());
        frontier = next;
    }
    (stations, seen)
}

pub fn plan(
    registry: Option<&RecipeRegistry>,
    generation: u64,
    target: Ingredient,
    amount: u64,
    stock: &[Stack],
    stations: &[Machine],
) -> Result<Plan, Blocker> {
    plan_with_gatherables(registry, generation, target, amount, stock, &[], stations)
}

pub fn plan_with_gatherables(
    registry: Option<&RecipeRegistry>,
    generation: u64,
    target: Ingredient,
    amount: u64,
    stock: &[Stack],
    gatherables: &[Gatherable],
    stations: &[Machine],
) -> Result<Plan, Blocker> {
    plan_internal(
        registry,
        generation,
        target,
        amount,
        stock,
        gatherables,
        stations,
        &mut None,
        false,
        None,
    )
}

/// Whether `item` could be made at all from `have` at `stations`, amounts aside: `false` means no search succeeds.
pub fn reachable<'a>(
    registry: &'a RecipeRegistry,
    item: &str,
    have: impl Iterator<Item = &'a str>,
    stations: &[Machine],
) -> bool {
    let mut have: BTreeSet<&str> = have.collect();
    let runs = |r: &Recipe| {
        r.station.as_ref().is_some_and(|station| {
            operation_kind(registry.machines(), &r.kind, station, 0).is_some() && stations.iter().any(|m| &m.kind == station)
        })
    };
    // Only the recipes on the way down from `item` can bring it.
    let mut needed: BTreeSet<String> = [item.to_owned()].into();
    let mut todo = vec![item.to_owned()];
    let mut picked = BTreeSet::new();
    while let Some(id) = todo.pop() {
        for &i in registry.makers(&id) {
            let recipe = &registry.graph().recipes[i];
            if !runs(recipe) || !picked.insert(i) {
                continue;
            }
            let mut inputs = BTreeSet::new();
            for input in recipe.inputs.iter().flatten() {
                ingredient_ids(registry, &input.ingredient, &mut inputs);
            }
            todo.extend(inputs.into_iter().filter(|input| needed.insert(input.clone())));
        }
    }
    let mut waiting: Vec<&Recipe> = picked.iter().map(|&i| &registry.graph().recipes[i]).collect();
    loop {
        if have.contains(item) {
            return true;
        }
        let before = waiting.len();
        waiting.retain(|r| {
            let fed = r.inputs.iter().flatten().all(|input| may_be_had(registry, &input.ingredient, &have));
            if fed {
                for output in r.outputs.iter().flatten() {
                    if let Ingredient::Item { id, .. } = &output.ingredient {
                        have.insert(id.as_str());
                    }
                }
            }
            !fed
        });
        if waiting.len() == before {
            return have.contains(item);
        }
    }
}

/// Errs towards `true`: what cannot be judged here is left to the search.
fn may_be_had(registry: &RecipeRegistry, ingredient: &Ingredient, have: &BTreeSet<&str>) -> bool {
    let generation = registry.graph().generation;
    let members = match ingredient {
        Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } => return have.contains(id.as_str()),
        Ingredient::ItemTag(tag) => registry.resolve_item_tag(generation, tag),
        Ingredient::FluidTag(tag) => registry.resolve_fluid_tag(generation, tag),
        Ingredient::AnyOf(parts) => return parts.iter().any(|p| may_be_had(registry, p, have)),
        Ingredient::AllOf(parts) => return parts.iter().all(|p| may_be_had(registry, p, have)),
        Ingredient::Difference { base, .. } => return may_be_had(registry, base, have),
        Ingredient::Unknown => return true,
    };
    match members {
        Ok(TagMembership::Members(members)) => members.iter().any(|id| have.contains(id.as_str())),
        _ => true,
    }
}

/// Preview only. A server handling a later click must revalidate the graph
/// generation, each source and the player's permissions against current state.
pub fn preview(
    registry: Option<&RecipeRegistry>,
    generation: u64,
    target: Ingredient,
    amount: u64,
    stock: &[Stack],
    gatherables: &[Gatherable],
    stations: &[Machine],
    budget: Duration,
) -> Preview {
    let mut partial = None;
    match plan_internal(
        registry,
        generation,
        target.clone(),
        amount,
        stock,
        gatherables,
        stations,
        &mut partial,
        true,
        Some(budget),
    ) {
        Ok(plan) => Preview::Executable(plan),
        Err(error) => {
            let mut root = partial.unwrap_or(PartialNode {
                requirement: target,
                amount,
                recipe_id: None,
                blocker: Some(error.clone()),
                children: Vec::new(),
            });
            if matches!(error, Blocker::SearchLimit | Blocker::UnknownSemantics) {
                root.blocker = Some(error);
            }
            Preview::Blocked(PartialTree { generation, root })
        }
    }
}

fn plan_internal(
    registry: Option<&RecipeRegistry>,
    generation: u64,
    target: Ingredient,
    amount: u64,
    stock: &[Stack],
    gatherables: &[Gatherable],
    stations: &[Machine],
    partial: &mut Option<PartialNode>,
    capture_partial: bool,
    budget: Option<Duration>,
) -> Result<Plan, Blocker> {
    let registry = registry.ok_or(Blocker::PendingGeneration)?;
    let mut searching = Searching::new(registry, generation, target, amount, stock, gatherables, stations, budget)?;
    searching.search.capture_partial = capture_partial;
    let mut unlimited = Slice::UNLIMITED;
    let done = searching.run(registry, stations, &mut Producers::default(), &mut unlimited);
    *partial = searching.search.partial.take();
    done.unwrap_or(Err(Blocker::SearchLimit))
}

impl Searching {
    pub fn new(
        registry: &RecipeRegistry,
        generation: u64,
        target: Ingredient,
        amount: u64,
        stock: &[Stack],
        gatherables: &[Gatherable],
        stations: &[Machine],
        budget: Option<Duration>,
    ) -> Result<Self, Blocker> {
        if registry.graph().generation != generation {
            return Err(Blocker::StaleGeneration {
                expected: generation,
                actual: registry.graph().generation,
            });
        }
        if amount == 0
            || stock
                .iter()
                .any(|s| s.amount == 0 || !concrete(&s.ingredient))
            || stations.iter().any(|s| s.id.is_empty())
            || gatherables.iter().any(|g| {
                g.id.is_empty()
                    || g.stack.amount == 0
                    || !concrete(&g.stack.ingredient)
                    || g.eligible.is_none()
            })
        {
            return Err(Blocker::UnknownSemantics);
        }
        if gatherables
            .iter()
            .enumerate()
            .any(|(i, g)| gatherables[..i].iter().any(|other| other.id == g.id))
        {
            return Err(Blocker::UnknownSemantics);
        }
        let mut gather_lots = gatherables
            .iter()
            .filter(|g| g.eligible == Some(true))
            .collect::<Vec<_>>();
        gather_lots.sort_by(|a, b| a.id.cmp(&b.id));
        if stations
            .iter()
            .enumerate()
            .any(|(i, s)| stations[..i].iter().any(|other| other.id == s.id))
        {
            return Err(Blocker::UnknownSemantics);
        }
        let initial = State {
            lots: stock
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, stack)| Lot {
                    stack,
                    source: Source::Stock(i),
                })
                .chain(gather_lots.into_iter().map(|g| Lot {
                    stack: g.stack.clone(),
                    source: Source::Gather(g.id.clone()),
                }))
                .collect(),
            steps: Vec::new(),
            reusable: Vec::new(),
            known_ticks: 0,
            untimed_runs: BTreeMap::new(),
            next_allocation: 0,
            used_gather: false,
        };
        Ok(Self {
            initial,
            search: Search {
                path: Vec::new(),
                widths: Vec::new(),
                trace: Vec::new(),
                partial: None,
                capture_partial: false,
                frames: 0,
                work: 0,
                deadline: None,
                exhausted: false,
                producers: Producers::default(),
            },
            generation,
            failure: Blocker::NoKnownProducer(target.clone()),
            target,
            amount,
            best: None,
            inconclusive: false,
            passes: 0,
            budget,
            spent: Duration::ZERO,
            first_only: false,
        })
    }

    /// Goes on until the search ends (`Some`) or the slice does; a plan already found ends it with the slice.
    pub fn run(
        &mut self,
        registry: &RecipeRegistry,
        stations: &[Machine],
        producers: &mut Producers,
        slice: &mut Slice,
    ) -> Option<Result<Plan, Blocker>> {
        if producers.generation != registry.graph().generation {
            *producers = Producers { generation: registry.graph().generation, found: Vec::new() };
        }
        std::mem::swap(&mut self.search.producers, producers);
        let started = clock();
        self.search.deadline = self.budget.and_then(|b| started.checked_add(b.saturating_sub(self.spent)));
        let done = self.passes_in(registry, stations, slice);
        self.spent += clock().saturating_duration_since(started);
        std::mem::swap(&mut self.search.producers, producers);
        done
    }

    fn passes_in(
        &mut self,
        registry: &RecipeRegistry,
        stations: &[Machine],
        slice: &mut Slice,
    ) -> Option<Result<Plan, Blocker>> {
        while self.passes < 4096 {
            if slice.over() {
                return self.best.take().map(|(mut plan, ..)| {
                    plan.search_complete = false;
                    Ok(plan)
                });
            }
            self.passes += 1;
            let before = self.search.work;
            let mut state = self.initial.clone();
            let tried = satisfy(
                registry,
                &mut state,
                stations,
                &self.target,
                self.amount,
                &mut Vec::new(),
                &mut self.search,
            );
            slice.steps = slice.steps.saturating_sub(self.search.work - before);
            match tried {
                Ok(tree) => {
                    if state.steps.is_empty() && !state.used_gather {
                        return Some(Ok(Plan {
                            generation: self.generation,
                            steps: state.steps,
                            tree,
                            search_complete: true,
                        }));
                    }
                    if self.best.as_ref().is_none_or(|(old, gathered, untimed, ticks)| {
                        let rank = (
                            state.used_gather,
                            state.steps.len(),
                            !state.untimed_runs.is_empty(),
                        );
                        let old_rank = (*gathered, old.steps.len(), !untimed.is_empty());
                        rank < old_rank
                            || (rank == old_rank
                                && state.untimed_runs == *untimed
                                && state.known_ticks < *ticks)
                    }) {
                        self.best = Some((
                            Plan {
                                generation: self.generation,
                                steps: state.steps,
                                tree,
                                search_complete: true,
                            },
                            state.used_gather,
                            state.untimed_runs,
                            state.known_ticks,
                        ));
                    }
                }
                Err(error) => {
                    self.inconclusive |= error == Blocker::SearchLimit;
                    self.failure = error;
                }
            }
            if self.search.exhausted || self.first_only && self.best.is_some() {
                break;
            }
            if !self.search.advance() {
                if !self.inconclusive {
                    return Some(self.best.take().map(|(plan, ..)| plan).ok_or(self.failure.clone()));
                }
                break;
            }
        }
        Some(match self.best.take() {
            Some((mut plan, ..)) => {
                plan.search_complete = false;
                Ok(plan)
            }
            None => Err(Blocker::SearchLimit),
        })
    }
}

fn satisfy(
    registry: &RecipeRegistry,
    state: &mut State,
    stations: &[Machine],
    requirement: &Ingredient,
    amount: u64,
    active: &mut Vec<Ingredient>,
    search: &mut Search,
) -> Result<TreeNode, Blocker> {
    if search.work >= MAX_SEARCH_WORK || search.deadline.is_some_and(|d| clock() >= d) {
        search.exhausted = true;
        return Err(Blocker::SearchLimit);
    }
    if search.frames >= MAX_SEARCH_FRAMES {
        return Err(Blocker::SearchLimit);
    }
    search.frames += 1;
    search.work += 1;
    if !search.capture_partial {
        let result = satisfy_inner(
            registry,
            state,
            stations,
            requirement,
            amount,
            active,
            search,
        );
        search.frames -= 1;
        return result;
    }
    search.trace.push(PartialNode {
        requirement: requirement.clone(),
        amount,
        recipe_id: None,
        blocker: None,
        children: Vec::new(),
    });
    let result = satisfy_inner(
        registry,
        state,
        stations,
        requirement,
        amount,
        active,
        search,
    );
    let mut node = search.trace.pop().expect("balanced diagnostic trace");
    if let Err(error) = &result {
        if !node.children.iter().any(partial_has_blocker) {
            node.blocker = Some(error.clone());
        }
    }
    if let Some(parent) = search.trace.last_mut() {
        parent.children.push(node);
    } else if result.is_err() {
        fn depth(n: &PartialNode) -> usize {
            1 + n.children.iter().map(depth).max().unwrap_or(0)
        }
        if search
            .partial
            .as_ref()
            .is_none_or(|old| depth(&node) > depth(old))
        {
            search.partial = Some(node);
        }
    }
    search.frames -= 1;
    result
}

fn partial_has_blocker(node: &PartialNode) -> bool {
    node.blocker.is_some() || node.children.iter().any(partial_has_blocker)
}

fn dominates_producer(machines: &Machines, preferred: &Recipe, other: &Recipe, stations: &[Machine]) -> bool {
    matches!((preferred.time_ticks, other.time_ticks), (Some(a), Some(b))
        if (a, &preferred.id) < (b, &other.id))
        && preferred.inputs == other.inputs
        && preferred.outputs == other.outputs
        && preferred.energy == other.energy
        && preferred.inputs.as_ref().is_some_and(|inputs| {
            inputs
                .iter()
                .all(|input| input.consumption == Consumption::Consumed)
        })
        && preferred.station.as_ref().is_some_and(|station| {
            operation_kind(machines, &preferred.kind, station, 0).is_some()
                && stations.iter().any(|machine| &machine.kind == station)
        })
}

/// How many of a recipe's inputs nothing left in the lots can feed.
fn unstocked(registry: &RecipeRegistry, state: &State, recipe: &Recipe) -> usize {
    recipe
        .inputs
        .iter()
        .flatten()
        .filter(|input| {
            !state.lots.iter().any(|lot| {
                lot.stack.amount > 0
                    && matches(registry, &input.ingredient, &lot.stack.ingredient).unwrap_or(false)
            })
        })
        .count()
}

fn satisfy_inner(
    registry: &RecipeRegistry,
    state: &mut State,
    stations: &[Machine],
    requirement: &Ingredient,
    amount: u64,
    active: &mut Vec<Ingredient>,
    search: &mut Search,
) -> Result<TreeNode, Blocker> {
    let probe = Ingredient::Item {
        id: "planner:probe".into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    };
    matches(registry, requirement, &probe)?;
    let mut node = TreeNode {
        requirement: requirement.clone(),
        amount,
        allocations: Vec::new(),
        children: Vec::new(),
    };
    let mut remaining = amount;
    let producing = search.producers(registry, requirement);
    let possible_producer = !producing.is_empty();
    for lot_index in 0..state.lots.len() {
        if remaining == 0 {
            break;
        }
        // If neither a later lot nor a recipe can supply this requirement,
        // taking less from the last matching lot can only leave it unsatisfied.
        // Avoid spending the global search budget on those dominated choices.
        let later_supply = state.lots[lot_index + 1..].iter().any(|lot| {
            lot.stack.amount > 0
                && matches(registry, requirement, &lot.stack.ingredient).unwrap_or(true)
        });
        let lot = &mut state.lots[lot_index];
        if lot.stack.amount > 0 && matches(registry, requirement, &lot.stack.ingredient)? {
            let maximum = remaining.min(lot.stack.amount);
            let width = if !later_supply && !possible_producer {
                1
            } else {
                usize::try_from(maximum)
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .ok_or(Blocker::SearchLimit)?
            };
            let take = maximum - search.choose(width) as u64;
            if take == 0 {
                continue;
            }
            lot.stack.amount -= take;
            remaining -= take;
            if matches!(&lot.source, Source::Gather(_)) {
                state.used_gather = true;
            }
            let id = state.next_allocation;
            state.next_allocation = id.checked_add(1).ok_or(Blocker::Overflow)?;
            node.allocations.push(Allocation {
                id,
                source: lot.source.clone(),
                stack: Stack {
                    ingredient: lot.stack.ingredient.clone(),
                    amount: take,
                },
                reusable: false,
                reserved_amount: take,
            });
        }
    }
    if remaining == 0 {
        return Ok(node);
    }
    if active.contains(requirement) {
        return Err(Blocker::Cycle(requirement.clone()));
    }
    if active.len() >= 128 {
        return Err(Blocker::SearchLimit);
    }
    active.push(requirement.clone());
    let mut candidates = producing
        .iter()
        .map(|&i| &registry.graph().recipes[i])
        .collect::<Vec<_>>();
    // Stocked recipes first: a storage block's uncrafting tree can eat the whole search budget (#713).
    candidates.sort_by_cached_key(|recipe| (unstocked(registry, state, recipe), recipe.id.clone()));
    if candidates.is_empty() {
        active.pop();
        return if registry.graph().recipes.iter().any(|r| {
            r.outputs.as_ref().is_none_or(|outputs| {
                outputs.iter().any(|o| {
                    !identified_output(&o.ingredient)
                        || !o.chance.is_some_and(|p| (0.0..=1.0).contains(&p))
                })
            })
        }) {
            Err(Blocker::UnknownSemantics)
        } else if state.lots.iter().any(|lot| {
            matches!(lot.source, Source::Stock(_))
                && matches(registry, requirement, &lot.stack.ingredient).unwrap_or(false)
        }) {
            Err(Blocker::InsufficientStock(requirement.clone()))
        } else {
            Err(Blocker::NoKnownProducer(requirement.clone()))
        };
    }
    let candidates = candidates
        .iter()
        .copied()
        .filter(|candidate| {
            !candidates
                .iter()
                .any(|other| dominates_producer(registry.machines(), other, candidate, stations))
        })
        .collect::<Vec<_>>();
    let candidate_count = candidates.len();
    let selected = search.choose(candidate_count);
    let mut best = None;
    let mut failure = Blocker::NoKnownProducer(requirement.clone());
    for recipe in candidates.into_iter().skip(selected).take(1) {
        if let Some(node) = search.trace.last_mut() {
            node.recipe_id = Some(recipe.id.clone());
        }
        let Some(outputs) = recipe.outputs.as_ref() else {
            failure = Blocker::UnknownSemantics;
            continue;
        };
        let mut matching = Vec::new();
        for output in outputs {
            if !identified_output(&output.ingredient) {
                failure = Blocker::UnknownSemantics;
                continue;
            }
            if output.chance == Some(1.0) && matches(registry, requirement, &output.ingredient)? {
                matching.push(output);
            }
        }
        if matching.is_empty() {
            continue;
        }
        let Some(station) = recipe.station.as_ref() else {
            failure = Blocker::UnknownSemantics;
            continue;
        };
        if operation_kind(registry.machines(), &recipe.kind, station, 0).is_none() {
            failure = Blocker::UnknownSemantics;
            continue;
        }
        let mut machines = stations
            .iter()
            .filter(|machine| &machine.kind == station)
            .collect::<Vec<_>>();
        machines.sort_by(|a, b| a.id.cmp(&b.id));
        if machines.is_empty() {
            failure = Blocker::MissingStation(station.clone());
            continue;
        }
        let Some(inputs) = recipe.inputs.as_ref() else {
            failure = Blocker::UnknownSemantics;
            continue;
        };
        // A consumed-only run has no machine-local reservation to distinguish these machines.
        let machine = if inputs
            .iter()
            .any(|input| input.consumption == Consumption::Reusable)
        {
            machines[search.choose(machines.len())]
        } else {
            machines[0]
        };
        if outputs.iter().any(|o| {
            !identified_output(&o.ingredient)
                || o.amount.is_none()
                || o.amount == Some(0)
                || !o.chance.is_some_and(|p| (0.0..=1.0).contains(&p))
        }) {
            failure = Blocker::UnknownSemantics;
            continue;
        }
        let per_run = matching
            .iter()
            .try_fold(0u64, |sum, o| sum.checked_add(o.amount?));
        let Some(per_run) = per_run.filter(|n| *n > 0) else {
            failure = Blocker::Overflow;
            continue;
        };
        let max_runs = remaining / per_run + u64::from(remaining % per_run != 0);
        let runs = if candidate_count > 1 {
            let width = usize::try_from(max_runs).map_err(|_| Blocker::SearchLimit)?;
            max_runs - search.choose(width) as u64
        } else {
            max_runs
        };
        let mut branch = state.clone();
        let mut children = Vec::new();
        let mut allocations = Vec::new();
        let mut failed = None;
        for (input_index, input) in inputs.iter().enumerate() {
            let compatible = |other: &&super::Input| {
                other.consumption == Consumption::Consumed && other.ingredient == input.ingredient
            };
            if input.consumption == Consumption::Consumed
                && inputs[..input_index]
                    .last()
                    .is_some_and(|prior| compatible(&prior))
            {
                continue;
            }
            let Some(mut quantity) = input.amount.filter(|n| *n > 0) else {
                failed = Some(Blocker::UnknownSemantics);
                break;
            };
            if input.consumption == Consumption::Consumed {
                let sum = inputs[input_index + 1..]
                    .iter()
                    // Keep intervening requirements in order: their producers can supply
                    // by-products used by the next group.
                    .take_while(compatible)
                    .try_fold(quantity, |sum, other| {
                        let amount = other
                            .amount
                            .filter(|n| *n > 0)
                            .ok_or(Blocker::UnknownSemantics)?;
                        sum.checked_add(amount).ok_or(Blocker::Overflow)
                    });
                match sum {
                    Ok(amount) => quantity = amount,
                    Err(error) => {
                        failed = Some(error);
                        break;
                    }
                }
            }
            let quantity = match input.consumption {
                Consumption::Consumed => match quantity.checked_mul(runs) {
                    Some(n) => n,
                    None => {
                        failed = Some(Blocker::Overflow);
                        break;
                    }
                },
                Consumption::Reusable => quantity,
                Consumption::Unknown => {
                    failed = Some(Blocker::UnknownSemantics);
                    break;
                }
            };
            let slot = inputs[..input_index]
                .iter()
                .filter(|other| {
                    other.consumption == Consumption::Reusable
                        && other.ingredient == input.ingredient
                })
                .count();
            let existing = branch.reusable.iter().position(|(s, i, k, _, _)| {
                s == &machine.id && i == &input.ingredient && *k == slot
            });
            let already = existing.map(|i| branch.reusable[i].3).unwrap_or(0);
            if input.consumption == Consumption::Reusable {
                if let Some((_, _, _, _, prior)) = existing
                    .map(|i| &branch.reusable[i])
                    .filter(|(_, _, _, n, _)| *n >= quantity)
                {
                    allocations.extend(reusable_use(prior, quantity));
                    continue;
                }
            }
            let missing = if input.consumption == Consumption::Reusable {
                quantity - already
            } else {
                quantity
            };
            match satisfy(
                registry,
                &mut branch,
                stations,
                &input.ingredient,
                missing,
                active,
                search,
            ) {
                Ok(mut child) => {
                    if input.consumption == Consumption::Reusable {
                        for allocation in &mut child.allocations {
                            allocation.reusable = true;
                        }
                        if let Some(i) = existing {
                            let mut all = branch.reusable[i].4.clone();
                            all.extend(child.allocations.clone());
                            branch.reusable[i].3 = quantity;
                            branch.reusable[i].4 = all.clone();
                            allocations.extend(reusable_use(&all, quantity));
                        } else {
                            branch.reusable.push((
                                machine.id.clone(),
                                input.ingredient.clone(),
                                slot,
                                quantity,
                                child.allocations.clone(),
                            ));
                            allocations.extend(reusable_use(&child.allocations, quantity));
                        }
                    } else {
                        allocations.extend(child.allocations.clone());
                    }
                    children.push(child);
                }
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        if let Some(error) = failed {
            failure = error;
            continue;
        }
        let mut produced = Vec::new();
        for output in outputs.iter().filter(|output| output.chance == Some(1.0)) {
            let Some(amount) = output.amount.unwrap().checked_mul(runs) else {
                failed = Some(Blocker::Overflow);
                break;
            };
            produced.push(Stack {
                ingredient: output.ingredient.clone(),
                amount,
            });
        }
        if let Some(error) = failed {
            failure = error;
            continue;
        }
        if let Some(time) = recipe.time_ticks {
            let Some(total) = time
                .checked_mul(runs)
                .and_then(|ticks| branch.known_ticks.checked_add(ticks))
            else {
                failure = Blocker::Overflow;
                continue;
            };
            branch.known_ticks = total;
        } else {
            let untimed = branch.untimed_runs.entry(recipe.id.clone()).or_default();
            let Some(total) = untimed.checked_add(runs) else {
                failure = Blocker::Overflow;
                continue;
            };
            *untimed = total;
        }
        let mut prerequisites = allocations
            .iter()
            .filter_map(|a| match &a.source {
                Source::Step(i) => Some(*i),
                _ => None,
            })
            .collect::<Vec<_>>();
        for (index, step) in branch.steps.iter().enumerate() {
            if step.allocations.iter().any(|previous| {
                previous.reusable
                    && allocations
                        .iter()
                        .any(|current| current.reusable && current.id == previous.id)
            }) {
                prerequisites.push(index);
            }
        }
        prerequisites.sort_unstable();
        prerequisites.dedup();
        let index = branch.steps.len();
        branch.steps.push(Step {
            recipe_id: recipe.id.clone(),
            machine: machine.clone(),
            runs,
            prerequisites,
            allocations,
            outputs: produced.clone(),
        });
        branch.lots.extend(produced.into_iter().map(|stack| Lot {
            stack,
            source: Source::Step(index),
        }));
        let mut final_node = node.clone();
        final_node.children = children;
        for lot in &mut branch.lots {
            if remaining == 0 {
                break;
            }
            if lot.source == Source::Step(index)
                && matches(registry, requirement, &lot.stack.ingredient)?
            {
                let take = remaining.min(lot.stack.amount);
                lot.stack.amount -= take;
                remaining -= take;
                let id = branch.next_allocation;
                branch.next_allocation = id.checked_add(1).ok_or(Blocker::Overflow)?;
                final_node.allocations.push(Allocation {
                    id,
                    source: lot.source.clone(),
                    stack: Stack {
                        ingredient: lot.stack.ingredient.clone(),
                        amount: take,
                    },
                    reusable: false,
                    reserved_amount: take,
                });
            }
        }
        if remaining > 0 {
            // The remainder may be supplied by a different producer. It is a
            // continuation of this requirement, not a dependency cycle.
            active.pop();
            let continuation = satisfy(
                registry,
                &mut branch,
                stations,
                requirement,
                remaining,
                active,
                search,
            );
            active.push(requirement.clone());
            match continuation {
                Ok(rest) => {
                    final_node.allocations.extend(rest.allocations);
                    final_node.children.extend(rest.children);
                }
                Err(error) => {
                    failure = error;
                    continue;
                }
            }
        }
        best = Some((branch, final_node));
    }
    active.pop();
    match best {
        Some((branch, result)) => {
            *state = branch;
            Ok(result)
        }
        None => Err(failure),
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
