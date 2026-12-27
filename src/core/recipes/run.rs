//! #709: a planned machine step carried out by colonists: fetch, load, wait, collect, store.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::plan::{Source, Step};
use super::{Consumption, Ingredient, Metadata, Recipe, RecipeRegistry, TagMembership};
use super::campfire::{self, CAMPFIRE};
use super::fuel::{self, EMPTY_BUCKET, LAVA_BUCKET};
use crate::core::camp::{Camp, TaskKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{ColonistId, Counts, FUELS, Face, Pos, Reason, World, manhattan};

const POLL_TICKS: u32 = 20;
const SLOT_MAX: u64 = 64;
const MAX_RUNS_OPEN: usize = 16;
const ENERGIZING_ORB: &str = "powah:energizing_orb";
const ORB_INPUT_SLOTS: u64 = 6;
/// Stations whose recipes go through container slots; `true` where they need power their recipes may not name.
pub(crate) const SLOT_MACHINES: [(&str, bool); 7] = [
    ("minecraft:furnace", false),
    ("minecraft:blast_furnace", false),
    ("minecraft:smoker", false),
    (CAMPFIRE, false),
    (ENERGIZING_ORB, true),
    ("ae2:inscriber", true),
    ("ae2:charger", true),
];

fn needs_power(machine: &str, recipe: &Recipe) -> bool {
    recipe.energy.is_some_and(|e| e > 0) || SLOT_MACHINES.contains(&(machine, true))
}

/// The orb takes one craft, one item to a slot; the charger's one slot holds one item.
fn fits_machine(
    machine: &str,
    runs: u64,
    inputs: &BTreeMap<String, u64>,
    outputs: &[(String, u32)],
) -> Result<(), BatchError> {
    let items = inputs.values().sum::<u64>();
    // A campfire is collected food by food.
    if machine == CAMPFIRE && outputs.iter().map(|o| u64::from(o.1)).sum::<u64>() != items {
        return Err(BatchError::Unsupported);
    }
    match machine {
        ENERGIZING_ORB if runs != 1 || items > ORB_INPUT_SLOTS => Err(BatchError::Unsupported),
        "ae2:charger" if items > 1 => Err(BatchError::TooLarge),
        CAMPFIRE if items > campfire::SLOTS => Err(BatchError::TooLarge),
        _ => Ok(()),
    }
}

/// Every food on a campfire cooks at once; other machines take their recipes in turn.
fn batch_ticks(machine: &str, recipe: &Recipe, runs: u64) -> u64 {
    let turns = if machine == CAMPFIRE { 1 } else { runs };
    recipe.time_ticks.unwrap_or(200).saturating_mul(turns)
}

/// One batch for one machine: what goes in, what must come out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineBatch {
    /// The machine's block id.
    pub machine: String,
    pub inputs: Vec<(String, u32)>,
    pub outputs: Vec<(String, u32)>,
    /// Expected processing time of the whole batch.
    pub ticks: u64,
    pub powered: bool,
    /// Molds, dies and tools: in with the inputs, out again afterwards.
    #[serde(default)]
    pub reusable: Vec<(String, u32)>,
    /// The fuel a craft order holds for this batch.
    #[serde(default)]
    pub fuel: Option<(String, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchError {
    /// Fluids, unresolved tags or unknown consumption.
    Unsupported,
    /// More than one stack in a slot.
    TooLarge,
    /// The step is done by hand, not in machine slots.
    NotAMachine,
    UnknownRecipe,
    /// The stores lack an ingredient.
    Missing,
    /// The camp has no such machine.
    NoMachine,
    TooMany,
}

impl MachineBatch {
    /// The batch of one planner step and the graph recipe it runs.
    pub fn from_step(step: &Step, recipe: &Recipe) -> Result<Self, BatchError> {
        let machine = step.machine.kind.0.clone();
        if machine == "minecraft:crafting_table" {
            return Err(BatchError::NotAMachine);
        }
        let mut inputs = BTreeMap::<String, u64>::new();
        let mut reusable = BTreeMap::<String, u64>::new();
        for a in &step.allocations {
            let Ingredient::Item { id, .. } = &a.stack.ingredient else {
                return Err(BatchError::Unsupported);
            };
            if matches!(a.source, Source::Gather(_)) {
                return Err(BatchError::Unsupported);
            }
            let into = if a.reusable { &mut reusable } else { &mut inputs };
            *into.entry(id.clone()).or_default() += a.stack.amount;
        }
        let mut outputs = Vec::new();
        for s in &step.outputs {
            let Ingredient::Item { id, .. } = &s.ingredient else {
                return Err(BatchError::Unsupported);
            };
            outputs.push((id.clone(), slot(s.amount)?));
        }
        if inputs.is_empty() || outputs.is_empty() {
            return Err(BatchError::Unsupported);
        }
        fits_machine(&machine, step.runs, &inputs, &outputs)?;
        Ok(Self {
            powered: needs_power(&machine, recipe),
            ticks: batch_ticks(&machine, recipe, step.runs),
            machine,
            inputs: slots(inputs)?,
            reusable: slots(reusable)?,
            outputs,
            fuel: None,
        })
    }

    /// `runs` of the server recipe `id`, with tag inputs chosen from `stock`.
    pub fn from_recipe(
        registry: &RecipeRegistry,
        id: &str,
        runs: u64,
        stock: &Counts,
    ) -> Result<Self, BatchError> {
        let graph = registry.graph();
        let recipe = graph
            .recipes
            .iter()
            .find(|r| r.id == id)
            .ok_or(BatchError::UnknownRecipe)?;
        let machine = recipe
            .station
            .as_ref()
            .map(|s| s.0.as_str())
            .ok_or(BatchError::NotAMachine)?;
        if !SLOT_MACHINES.iter().any(|m| m.0 == machine) {
            return Err(BatchError::NotAMachine);
        }
        let total = |amount: Option<u64>| {
            amount
                .and_then(|a| a.checked_mul(runs))
                .ok_or(BatchError::Unsupported)
        };
        let mut inputs = BTreeMap::<String, u64>::new();
        let mut reusable = BTreeMap::<String, u64>::new();
        for input in recipe.inputs.as_ref().ok_or(BatchError::Unsupported)? {
            let need = match input.consumption {
                Consumption::Consumed => total(input.amount)?,
                Consumption::Reusable => input.amount.ok_or(BatchError::Unsupported)?,
                Consumption::Unknown => return Err(BatchError::Unsupported),
            };
            let mut choices = Vec::new();
            item_choices(registry, &input.ingredient, &mut choices)?;
            let item = choices
                .into_iter()
                .find(|i| {
                    let taken = inputs.get(i).copied().unwrap_or(0)
                        + reusable.get(i).copied().unwrap_or(0);
                    u64::from(stock.get(i).copied().unwrap_or(0)) >= taken.saturating_add(need)
                })
                .ok_or(BatchError::Missing)?;
            let into = if input.consumption == Consumption::Reusable {
                &mut reusable
            } else {
                &mut inputs
            };
            *into.entry(item).or_default() += need;
        }
        let mut outputs = Vec::new();
        for output in recipe.outputs.as_ref().ok_or(BatchError::Unsupported)? {
            let Ingredient::Item { id, .. } = &output.ingredient else {
                return Err(BatchError::Unsupported);
            };
            if output.chance != Some(1.0) {
                return Err(BatchError::Unsupported);
            }
            outputs.push((id.clone(), slot(total(output.amount)?)?));
        }
        if inputs.is_empty() || outputs.is_empty() {
            return Err(BatchError::Unsupported);
        }
        fits_machine(machine, runs, &inputs, &outputs)?;
        Ok(Self {
            machine: machine.to_owned(),
            inputs: slots(inputs)?,
            reusable: slots(reusable)?,
            outputs,
            ticks: batch_ticks(machine, recipe, runs),
            powered: needs_power(machine, recipe),
            fuel: None,
        })
    }

    pub(crate) fn burns_fuel(&self) -> bool {
        matches!(
            self.machine.as_str(),
            "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker"
        )
    }

    /// The fuel burn time the whole batch takes; blast furnaces and smokers burn twice as fast as timed.
    fn burn_needed(&self) -> u64 {
        let speed = if self.machine == "minecraft:furnace" { 1 } else { 2 };
        self.ticks.saturating_mul(speed)
    }

    /// How many of a fuel that burns `burn` ticks fire the batch.
    pub(crate) fn fuel_needed(&self, burn: u32) -> u64 {
        self.burn_needed().div_ceil(u64::from(burn.max(1))).max(1)
    }

    /// How long a loaded machine may stay silent before the colonist gives up for now.
    pub(super) fn patience(&self) -> u64 {
        self.ticks.saturating_mul(2).saturating_add(200)
    }
}

fn slot(n: u64) -> Result<u32, BatchError> {
    if n == 0 || n > SLOT_MAX {
        Err(BatchError::TooLarge)
    } else {
        Ok(n as u32)
    }
}

fn slots(items: BTreeMap<String, u64>) -> Result<Vec<(String, u32)>, BatchError> {
    items.into_iter().map(|(i, n)| Ok((i, slot(n)?))).collect()
}

/// The plain item ids that satisfy `ingredient`.
fn item_choices(
    registry: &RecipeRegistry,
    ingredient: &Ingredient,
    out: &mut Vec<String>,
) -> Result<(), BatchError> {
    match ingredient {
        Ingredient::Item {
            id,
            metadata:
                Metadata::IdOnly
                | Metadata::Exact {
                    components: None,
                    damage: None,
                },
        } => out.push(id.clone()),
        Ingredient::ItemTag(tag) => {
            match registry.resolve_item_tag(registry.graph().generation, tag) {
                Ok(TagMembership::Members(members)) => out.extend(members.iter().cloned()),
                _ => return Err(BatchError::Unsupported),
            }
        }
        Ingredient::AnyOf(parts) => {
            for part in parts {
                item_choices(registry, part, out)?;
            }
        }
        _ => return Err(BatchError::Unsupported),
    }
    Ok(())
}

/// A batch the camp still owes; saved so a loaded machine is never forgotten.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineRun {
    pub id: u32,
    pub batch: MachineBatch,
    /// The machine chosen; fixed once loaded.
    pub at: Option<Pos>,
    pub loaded: bool,
    pub cancelled: bool,
    #[serde(default)]
    pub fuel: Option<(String, u32)>,
    /// When the current wait for output began.
    #[serde(default)]
    pub since: u64,
    /// Tools a previous batch left in the machine for this one.
    #[serde(default)]
    pub held: Vec<(String, u32)>,
    /// The loaded machine stayed silent; not saved, the next visit finds it again.
    #[serde(skip)]
    pub no_power: bool,
    /// Food now on a campfire, which has no container to show it.
    #[serde(default)]
    pub laid: u32,
}

impl Camp {
    pub fn start_machine_run(&mut self, batch: MachineBatch) -> u32 {
        let id = self.next();
        self.machine_runs.push(MachineRun {
            id,
            batch,
            at: None,
            loaded: false,
            cancelled: false,
            fuel: None,
            since: 0,
            held: Vec::new(),
            no_power: false,
            laid: 0,
        });
        self.rt.last_plan = None;
        id
    }

    /// Queues a server recipe after checking that the camp has its machine and its inputs.
    pub fn start_recipe_run(
        &mut self,
        w: &dyn World,
        registry: &RecipeRegistry,
        recipe: &str,
        runs: u64,
    ) -> Result<u32, BatchError> {
        if self.machine_runs.len() >= MAX_RUNS_OPEN {
            return Err(BatchError::TooMany);
        }
        let mut stock = self.craft_stock(w);
        self.add_tools_in_machines(&mut stock);
        let batch = MachineBatch::from_recipe(registry, recipe, runs, &stock)?;
        if !self
            .machines_of(w, &batch.machine)
            .into_iter()
            .any(|p| w.container(p).is_some() || campfire::lit(w, p))
        {
            return Err(BatchError::NoMachine);
        }
        Ok(self.start_machine_run(batch))
    }

    /// Withdraws a batch; what is already in the machine is brought back to storage. `false`: no such batch.
    pub fn cancel_machine_run(&mut self, id: u32) -> bool {
        let claimed = self.rt.claims.contains_key(&JobKey::MachineRun { run: id });
        if let Some(run) = self.machine_runs.iter_mut().find(|r| r.id == id) {
            run.cancelled = true;
        } else {
            return false;
        }
        self.machine_runs
            .retain(|r| r.id != id || r.occupies() || claimed);
        self.craft_run_cancelled(id);
        self.rt.last_plan = None;
        true
    }

    pub(super) fn machines_of(&self, w: &dyn World, kind: &str) -> Vec<Pos> {
        let is = |p: Pos| w.block(p).id() == Some(kind) && !self.machines.iter().any(|m| m.at == p);
        let mut found: Vec<Pos> = self
            .rt
            .smelters
            .iter()
            .chain(self.rt.stations.iter())
            .copied()
            .chain(self.workplaces.iter().map(|wp| wp.station))
            .chain(
                self.orders
                    .iter()
                    .filter(|o| o.done)
                    .flat_map(|o| (0..o.blueprint.parts.len()).map(|k| o.part_pos(k))),
            )
            .filter(|&p| is(p))
            .collect();
        let seen = self.rt.slot_machines.iter().filter(|m| m.1 == kind);
        found.extend(seen.map(|m| m.0).filter(|&p| is(p)));
        let c = self.center;
        found.sort_by_key(|&p| (manhattan(p, c), p));
        found.dedup();
        found
    }

    /// Empty but for fuel, and nobody else is using or heading to it.
    fn machine_free(&self, w: &dyn World, at: Pos, run: u32, batch: &MachineBatch) -> bool {
        if batch.machine == CAMPFIRE {
            return campfire::lit(w, at) && !self.machine_runs.iter().any(|r| r.id != run && r.at == Some(at));
        }
        let own = self.machine_runs.iter().find(|r| r.id == run);
        w.container(at).is_some_and(|c| {
            c.keys().all(|i| {
                batch.burns_fuel()
                    && (FUELS.contains(&i.as_str())
                        || batch.fuel.as_ref().is_some_and(|(own, _)| own == i)
                        || i == EMPTY_BUCKET)
                    || own.is_some_and(|r| r.holds(i) > 0)
            })
        }) && !self
            .machine_runs
            .iter()
            .any(|r| r.id != run && r.at == Some(at))
            && !self
                .colonists
                .iter()
                .filter_map(|c| c.task.as_ref())
                .filter(|t| t.kind != TaskKind::Job(JobKey::MachineRun { run }))
                .flat_map(|t| t.stages.iter())
                .any(|s| matches!(&s.action, Action::Put { to, .. } if *to == at))
    }

    pub(crate) fn plan_machine_runs(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.prune_held_tools(w);
        // The furnace planners must not empty or refill a machine that holds a batch.
        board.retain(|j| {
            !matches!(
                j.key,
                JobKey::CookLoad { .. }
                    | JobKey::CookUnload { .. }
                    | JobKey::SmeltLoad { .. }
                    | JobKey::SmeltUnload { .. }
            ) || !self
                .machine_runs
                .iter()
                .any(|r| r.occupies() && r.at == Some(j.at))
        });
        let claims = &self.rt.claims;
        self.machine_runs.retain(|r| {
            !r.cancelled || r.occupies() || claims.contains_key(&JobKey::MachineRun { run: r.id })
        });
        for k in 0..self.machine_runs.len() {
            let run = self.machine_runs[k].clone();
            let key = JobKey::MachineRun { run: run.id };
            let at = if run.occupies() || self.rt.claims.contains_key(&key) {
                run.at
            } else {
                let free = self
                    .machines_of(w, &run.batch.machine)
                    .into_iter()
                    .find(|&p| {
                        !board.iter().any(|j| j.at == p)
                            && self.machine_free(w, p, run.id, &run.batch)
                    });
                self.machine_runs[k].at = free;
                free
            };
            let Some(at) = at else { continue };
            board.push(Job {
                key,
                at,
                urgent: false,
                detail: Detail::MachineRun { run: run.id },
            });
        }
    }

    pub(crate) fn stage_machine_run(
        &mut self,
        w: &dyn World,
        (i, run): (usize, u32),
        at: Pos,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let Some(k) = self.machine_runs.iter().position(|r| r.id == run) else {
            return Err(Reason::Refused("order withdrawn".into()));
        };
        let dest = self
            .rt
            .stockpiles
            .iter()
            .copied()
            .filter(|p| !self.hive_hides(*p))
            .min_by_key(|p| manhattan(*p, at))
            .ok_or(Reason::NoStorageSpace)?;
        if self.machine_runs[k].batch.machine == CAMPFIRE {
            return self.stage_campfire(w, (i, k), dest, cargo, stages, reserved);
        }
        let mut entry = self.machine_runs[k].clone();
        let batch = &entry.batch;
        let inside = w.container(at).ok_or(Reason::NoStation)?;
        let lying = if batch.burns_fuel() { Camp::fuel_inside(w, at, batch) } else { None };
        if !entry.cancelled {
            // Summed by item: the fuel can be an input too.
            let mut needed = BTreeMap::<String, u32>::new();
            if !entry.loaded {
                let (tools, used): (Vec<_>, Vec<_>) = entry
                    .to_load()
                    .into_iter()
                    .partition(|(item, _)| batch.reusable.iter().any(|(tool, _)| tool == item));
                needed.extend(used);
                self.fetch_tools(w, &tools, at, cargo, stages, reserved)?;
                entry.fuel = None;
            }
            let waiting = batch.inputs.iter().any(|(i, _)| inside.contains_key(i));
            if batch.burns_fuel() && (!entry.loaded || waiting) {
                let fuelled = lying.as_ref().is_some_and(|(item, n)| {
                    fuel::burns(w, item).is_some_and(|burn| {
                        entry.loaded || u64::from(burn) * u64::from(*n) >= batch.burn_needed()
                    })
                });
                if !fuelled {
                    let (item, n) = self
                        .fuel_for(w, batch)
                        .ok_or_else(|| Reason::WaitingFor("minecraft:coal".to_owned()))?;
                    let n = match &lying {
                        Some((old, have)) if *old == item => n.saturating_sub(*have).max(1),
                        _ => n,
                    };
                    *needed.entry(item.clone()).or_default() += n;
                    entry.fuel = Some((item, n));
                }
            }
            for (item, n) in needed {
                self.fetch(w, &item, n, at, cargo, stages, reserved)?;
            }
        }
        // An old fuel taken out to make room, and the bucket a lava bucket leaves.
        let swapped = lying.filter(|l| entry.fuel.as_ref().is_some_and(|f| f.0 != l.0));
        let bucket = entry
            .fuel
            .as_ref()
            .filter(|f| f.0 == LAVA_BUCKET)
            .map(|f| (EMPTY_BUCKET.to_owned(), f.1));
        let load = self.workstation_ticks(at, POLL_TICKS);
        stages.push(Stage::timed(at, Action::MachineRun { run }, load));
        // Stores whatever ends up carried: the products, or everything taken back after a cancel.
        for (item, n) in entry
            .batch
            .outputs
            .iter()
            .chain(entry.batch.inputs.iter())
            .chain(entry.batch.reusable.iter())
            .chain(entry.fuel.iter())
            .chain(swapped.iter())
            .chain(bucket.iter())
        {
            stages.push(Stage::new(
                dest,
                Action::Put {
                    to: dest,
                    face: Face::Up,
                    item: item.clone(),
                    count: *n,
                },
            ));
        }
        self.machine_runs[k] = entry;
        Ok(())
    }

    fn machine_take(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        item: &str,
        n: u32,
        now: u64,
    ) -> Result<u32, Reason> {
        let there = w
            .container(at)
            .and_then(|c| c.get(item).copied())
            .unwrap_or(0)
            .min(n);
        if there == 0 {
            return Ok(0);
        }
        let mut got = 0;
        for face in [Face::Down, Face::Up, Face::Side] {
            if got < there {
                match w.take(who, at, face, item, there - got) {
                    Ok(n) => got += n,
                    Err(Reason::NoStation) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        if got < there {
            // Presses in an inscriber, ingredients in an orb: no face gives them up.
            got += w.take_by_hand(who, at, item, there - got)?;
        }
        let held = w.cargo(who).get(item).copied().unwrap_or(0);
        self.ledger_took(who, at, item, got, now, held, 0);
        Ok(got)
    }

    /// Takes back what a batch put in.
    fn unload_machine(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        run: &MachineRun,
        now: u64,
    ) -> Result<(), Reason> {
        // An unloaded batch holds only the tools left for it.
        let inside: Vec<_> = if run.loaded {
            let tools = run.batch.reusable.iter();
            run.batch.inputs.iter().chain(tools).chain(run.fuel.iter()).collect()
        } else {
            run.held.iter().collect()
        };
        for (item, n) in inside {
            self.machine_take(w, who, at, item, *n, now)?;
        }
        self.take_bucket(w, who, at, &run.batch, now)
    }

    fn take_bucket(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        batch: &MachineBatch,
        now: u64,
    ) -> Result<(), Reason> {
        if batch.burns_fuel()
            && let Some((item, n)) = Camp::fuel_inside(w, at, batch)
            && item == EMPTY_BUCKET
        {
            self.machine_take(w, who, at, &item, n, now)?;
        }
        Ok(())
    }

    fn feed_machine(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        (item, n, face): (&str, u32, Face),
        now: u64,
        apart: bool,
    ) -> Result<(), Reason> {
        if w.cargo(who).get(item).copied().unwrap_or(0) < n {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        let moved = if apart {
            w.put_apart(who, at, face, item, n)?
        } else {
            w.put(who, at, face, item, n)?
        };
        if moved > 0 {
            self.ledger_put(who, at, item, moved, now);
        }
        if moved < n {
            Err(Reason::NoStorageSpace)
        } else {
            Ok(())
        }
    }

    /// One visit to the machine; `Ok(false)` keeps the colonist waiting beside it.
    pub(crate) fn work_machine_run(
        &mut self,
        i: usize,
        w: &mut dyn World,
        id: u32,
        at: Pos,
        now: u64,
    ) -> Result<bool, Reason> {
        let who = self.colonists[i].id;
        let Some(k) = self.machine_runs.iter().position(|r| r.id == id) else {
            return Ok(true);
        };
        let mut run = self.machine_runs[k].clone();
        if run.batch.machine == CAMPFIRE {
            return self.work_campfire(i, w, k, now);
        }
        if run.cancelled {
            if run.occupies() {
                self.unload_machine(w, who, at, &run, now)?;
            }
            self.machine_runs.remove(k);
            return Ok(true);
        }
        let unpowered = run.batch.powered
            && w.block(at).id() == Some(crate::core::power_machines::ELECTRIC_FURNACE)
            && !self.rt.powered_furnaces.contains(&at);
        if !run.loaded {
            if !self.machine_free(w, at, id, &run.batch) {
                return Err(Reason::Refused("occupied".into()));
            }
            if unpowered {
                self.machine_runs[k].no_power = true;
                return Err(Reason::NoPower);
            }
            let mut fed = Ok(());
            if let Some((fuel, n)) = &run.fuel {
                if let Some((old, m)) = Camp::fuel_inside(w, at, &run.batch)
                    && old != *fuel
                {
                    self.machine_take(w, who, at, &old, m, now)?;
                }
                fed = self.feed_machine(w, who, at, (fuel, *n, Face::Side), now, false);
            }
            for (item, n) in &run.to_load() {
                let apart = run.batch.machine == ENERGIZING_ORB;
                fed = fed.and_then(|()| self.feed_machine(w, who, at, (item, *n, Face::Up), now, apart));
            }
            if let Err(reason) = fed {
                // Everything the batch could have put in, held tools included.
                run.loaded = true;
                // Never half-loaded: the task's store stages return what comes back out.
                self.unload_machine(w, who, at, &run, now)?;
                self.machine_runs[k].held.clear();
                return Err(reason);
            }
            run.at = Some(at);
            run.loaded = true;
            run.no_power = false;
            run.held.clear();
            run.since = now;
            self.machine_runs[k] = run;
            return Ok(false);
        }
        let inside = w.container(at).ok_or(Reason::NoStation)?;
        // A refuel fetched on a return visit.
        let lying = if run.batch.burns_fuel() { Camp::fuel_inside(w, at, &run.batch) } else { None };
        if let Some((fuel, n)) = &run.fuel
            && !lying.as_ref().is_some_and(|l| l.0 == *fuel)
            && w.cargo(who).get(fuel).copied().unwrap_or(0) >= *n
        {
            if let Some((old, m)) = lying {
                self.machine_take(w, who, at, &old, m, now)?;
            }
            self.feed_machine(w, who, at, (fuel, *n, Face::Side), now, false)?;
            run.since = now;
            self.machine_runs[k] = run;
            return Ok(false);
        }
        let ready = run
            .batch
            .outputs
            .first()
            .is_some_and(|(item, n)| inside.get(item).is_some_and(|have| have >= n));
        let consumed = !run
            .batch
            .inputs
            .iter()
            .any(|(item, _)| inside.contains_key(item));
        let produced = run
            .batch
            .outputs
            .iter()
            .any(|(item, _)| inside.contains_key(item));
        // Inputs and output both gone past the deadline: someone else emptied the machine.
        let lost = consumed && !produced && now.saturating_sub(run.since) >= run.batch.patience();
        if ready || (consumed && produced) || lost {
            for (item, n) in &run.batch.outputs {
                if self.machine_take(w, who, at, item, *n, now)? > 0 {
                    self.note_stored(i, w, at, item);
                }
            }
            for (item, n) in self.hand_over_tools(k, &run.batch, at) {
                self.machine_take(w, who, at, &item, n, now)?;
            }
            self.take_bucket(w, who, at, &run.batch, now)?;
            self.machine_runs.remove(k);
            return Ok(true);
        }
        if unpowered || now.saturating_sub(run.since) >= run.batch.patience() {
            let reason = if run.batch.powered {
                Reason::NoPower
            } else {
                Reason::WaitingFor(
                    run.batch
                        .outputs
                        .first()
                        .map(|o| o.0.clone())
                        .unwrap_or_default(),
                )
            };
            run.since = now;
            run.no_power = run.batch.powered;
            self.machine_runs[k] = run;
            return Err(reason);
        }
        Ok(false)
    }
}
