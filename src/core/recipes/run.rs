//! #709: a planned machine step carried out by colonists: fetch, load, wait, collect, store.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::plan::{Source, Step};
use super::{Consumption, Ingredient, Metadata, Recipe, RecipeRegistry, TagMembership};
use super::campfire::{self, CAMPFIRE};
use super::fuel::{self, EMPTY_BUCKET, LAVA_BUCKET};
use super::machines::{MachineRow, Machines};
use crate::core::camp::{Camp, TaskKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{ColonistId, Counts, FUELS, Face, Pos, Reason, World, manhattan};

const POLL_TICKS: u32 = 20;
const SLOT_MAX: u64 = 64;
const MAX_RUNS_OPEN: usize = 16;
/// How long a machine that refused a batch, or never cooked it, is left alone.
const REST_TICKS: u64 = 1200;
/// The slots looked through in a block whose row a reload took away.
const UNLISTED_SLOTS: u32 = 64;

fn draws_energy(recipe: &Recipe) -> bool {
    recipe.energy.is_some_and(|e| e > 0)
}

/// What one load of `row` can hold.
fn fits_machine(
    row: &MachineRow,
    runs: u64,
    items: u64,
    outputs: &[(String, u32)],
) -> Result<(), BatchError> {
    // A campfire is collected food by food.
    if row.campfire() && outputs.iter().map(|o| u64::from(o.1)).sum::<u64>() != items {
        return Err(BatchError::Unsupported);
    }
    if row.one_craft && runs > 1 || row.one_per_slot && items > row.input.len() as u64 {
        return Err(BatchError::Unsupported);
    }
    if row.max_items.is_some_and(|most| items > most) || row.campfire() && items > campfire::SLOTS {
        return Err(BatchError::TooLarge);
    }
    Ok(())
}

/// Every food on a campfire cooks at once; other machines take their recipes in turn.
fn batch_ticks(row: &MachineRow, recipe: &Recipe, runs: u64) -> u64 {
    let turns = if row.campfire() { 1 } else { runs };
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
    /// The recipe draws energy, whatever the machine's row says.
    pub powered: bool,
    /// Crafts in this load.
    #[serde(default)]
    pub runs: u64,
    /// The block whose row the plan shaped this batch by, when it is not `machine` itself.
    #[serde(default)]
    pub planned_on: Option<String>,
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
    /// The batch of one planner step and the graph recipe it runs, shaped by the row of the chosen machine.
    pub fn from_step(step: &Step, recipe: &Recipe, table: &Machines) -> Result<Self, BatchError> {
        let machine = step.machine.kind.0.clone();
        let on = step.machine.id.as_str();
        let row = table.row(on).ok_or(BatchError::NotAMachine)?;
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
        fits_machine(row, step.runs, inputs.values().sum(), &outputs)?;
        Ok(Self {
            powered: draws_energy(recipe),
            ticks: batch_ticks(row, recipe, step.runs),
            runs: step.runs,
            planned_on: (on != machine).then(|| on.to_owned()),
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
        let row = registry.machines().row(machine).ok_or(BatchError::NotAMachine)?;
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
        fits_machine(row, runs, inputs.values().sum(), &outputs)?;
        Ok(Self {
            machine: machine.to_owned(),
            inputs: slots(inputs)?,
            reusable: slots(reusable)?,
            outputs,
            ticks: batch_ticks(row, recipe, runs),
            powered: draws_energy(recipe),
            runs,
            planned_on: None,
            fuel: None,
        })
    }

    /// The row the plan shaped this batch by.
    pub(crate) fn planned_row<'t>(&self, table: &'t Machines) -> Option<&'t MachineRow> {
        table.row(self.planned_on.as_deref().unwrap_or(&self.machine))
    }

    /// Whether a block with `row` can take this load.
    fn fits(&self, row: &MachineRow) -> bool {
        let items = self.inputs.iter().map(|i| u64::from(i.1)).sum();
        fits_machine(row, self.runs, items, &self.outputs).is_ok()
    }

    /// The fuel burn time the whole batch takes in a machine of `row`.
    fn burn_needed(&self, row: &MachineRow) -> u64 {
        self.ticks.saturating_mul(row.burn)
    }

    /// How many of a fuel that burns `burn` ticks fire the batch.
    pub(crate) fn fuel_needed(&self, row: &MachineRow, burn: u32) -> u64 {
        self.burn_needed(row).div_ceil(u64::from(burn.max(1))).max(1)
    }

    /// How long a loaded machine may stay silent before the colonist gives up for now.
    pub(super) fn patience(&self) -> u64 {
        self.ticks.saturating_mul(2).saturating_add(200)
    }
}

/// The table row of the block standing at `at`.
fn row_at(w: &dyn World, at: Pos) -> Result<MachineRow, Reason> {
    let table = w.machines();
    w.block(at).id().and_then(|id| table.row(id)).cloned().ok_or(Reason::NoStation)
}

/// What lies in the machine slots at `at`; augments and upgrade slots are not looked at.
pub(super) fn slot_contents(w: &dyn World, at: Pos) -> Option<Counts> {
    w.slot_contents(at, &row_at(w, at).ok()?.slots())
}

/// What lies in the input slots at `at`, tools included.
pub(super) fn input_contents(w: &dyn World, at: Pos) -> Option<Counts> {
    w.slot_contents(at, &row_at(w, at).ok()?.input)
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
    /// The block the batch or its held tools were left in.
    #[serde(default)]
    pub on: Option<String>,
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
            on: None,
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
            .machines_for(w, &batch)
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

    /// The camp's machines that can take `batch`, best first.
    fn machines_for(&self, w: &dyn World, batch: &MachineBatch) -> Vec<Pos> {
        let table = w.machines();
        let mut found = self.machines_of(w, &batch.machine);
        found.retain(|&p| w.block(p).id().and_then(|id| table.row(id)).is_some_and(|r| batch.fits(r)));
        found
    }

    /// Blocks that run what `kind` runs: `kind` itself before stand-ins, then nearest to the centre.
    pub(super) fn machines_of(&self, w: &dyn World, kind: &str) -> Vec<Pos> {
        let table = w.machines();
        let is = |p: Pos| w.block(p).id().is_some_and(|id| table.runs(kind, id)) && !self.machines.iter().any(|m| m.at == p);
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
        found.extend(self.rt.slot_machines.iter().copied().filter(|&p| is(p)));
        let c = self.center;
        found.sort_by_cached_key(|&p| (w.block(p).id() != Some(kind), manhattan(p, c), p));
        found.dedup();
        found
    }

    /// Empty but for fuel, and nobody else is using or heading to it.
    fn machine_free(&self, w: &dyn World, at: Pos, run: u32, batch: &MachineBatch) -> bool {
        if batch.machine == CAMPFIRE {
            return campfire::lit(w, at) && !self.machine_runs.iter().any(|r| r.id != run && r.at == Some(at));
        }
        let own = self.machine_runs.iter().find(|r| r.id == run);
        let fires = row_at(w, at).is_ok_and(|r| r.fuel.is_some());
        slot_contents(w, at).is_some_and(|c| {
            c.keys().all(|i| {
                fires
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
        let now = w.time();
        self.rt.resting_machines.retain(|_, until| *until > now);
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
                    .machines_for(w, &run.batch)
                    .into_iter()
                    .find(|&p| {
                        !self.rt.resting_machines.contains_key(&p)
                            && !board.iter().any(|j| j.at == p)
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
        // Without its row (a reload took it) the machine is only visited to take the batch back.
        let row = row_at(w, at).ok();
        if row.is_none() && !entry.occupies() {
            return Err(Reason::NoStation);
        }
        let fires = row.as_ref().is_some_and(|r| r.fuel.is_some());
        let lying = if fires { Camp::fuel_inside(w, at, batch) } else { None };
        if !entry.cancelled && let Some(row) = &row {
            let inside = w.slot_contents(at, &row.input).ok_or(Reason::NoStation)?;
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
            if fires && (!entry.loaded || waiting) {
                let fuelled = lying.as_ref().is_some_and(|(item, n)| {
                    fuel::burns(w, item).is_some_and(|burn| {
                        entry.loaded || u64::from(burn) * u64::from(*n) >= batch.burn_needed(row)
                    })
                });
                if !fuelled {
                    let (item, n) = self
                        .fuel_for(w, row, batch)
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
        (at, slots): (Pos, &[u32]),
        item: &str,
        n: u32,
        now: u64,
    ) -> Result<u32, Reason> {
        let there = w.slot_contents(at, slots).and_then(|c| c.get(item).copied()).unwrap_or(0).min(n);
        if there == 0 {
            return Ok(0);
        }
        let got = w.take_slots(who, at, slots, item, there)?;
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
        // A broken or unloaded machine gives nothing back.
        let Ok(slots) = row_at(w, at).map(|r| r.slots()) else {
            return Ok(());
        };
        for (item, n) in inside {
            self.machine_take(w, who, (at, &slots), item, *n, now)?;
        }
        self.take_bucket(w, who, at, &run.batch, now)
    }

    /// Takes what a run left in a block that has no row any more, from any slot it has.
    fn unload_unlisted(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        run: &MachineRun,
        now: u64,
    ) -> Result<(), Reason> {
        // A block that took the machine's place keeps what is in it.
        if w.block(at).id() != run.on.as_deref() {
            return Ok(());
        }
        log::warn!("foundry: the machine at {at:?} has no row any more; taking the camp's things back");
        let every: Vec<u32> = (0..UNLISTED_SLOTS).collect();
        let bucket = (EMPTY_BUCKET.to_owned(), 1);
        let batch = &run.batch;
        let inside: Vec<_> = if run.loaded {
            batch.inputs.iter().chain(&batch.reusable).chain(&batch.outputs).chain(&run.fuel).chain([&bucket]).collect()
        } else {
            run.held.iter().collect()
        };
        for (item, n) in inside {
            let there = w.container(at).and_then(|c| c.get(item).copied()).unwrap_or(0).min(*n);
            if there == 0 {
                continue;
            }
            let got = w.take_slots(who, at, &every, item, there)?;
            let held = w.cargo(who).get(item).copied().unwrap_or(0);
            self.ledger_took(who, at, item, got, now, held, 0);
        }
        Ok(())
    }

    fn take_bucket(
        &mut self,
        w: &mut dyn World,
        who: ColonistId,
        at: Pos,
        batch: &MachineBatch,
        now: u64,
    ) -> Result<(), Reason> {
        if let Some(slot) = row_at(w, at).ok().and_then(|r| r.fuel)
            && let Some((item, n)) = Camp::fuel_inside(w, at, batch)
            && item == EMPTY_BUCKET
        {
            self.machine_take(w, who, (at, &[slot]), &item, n, now)?;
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
    ) -> Result<(), Reason> {
        if w.cargo(who).get(item).copied().unwrap_or(0) < n {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        let row = row_at(w, at)?;
        let (slots, apart) = if face == Face::Side {
            (row.fuel.into_iter().collect(), false)
        } else {
            (row.input, row.one_per_slot)
        };
        let moved = w.put_slots(who, at, &slots, face, item, n, apart)?;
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
        let row = row_at(w, at).ok();
        // Only a block that is there and has no row lost it; an unloaded or broken one is waited for.
        let unlisted = row.is_none() && w.block(at).id().is_some();
        if run.cancelled {
            if run.occupies() {
                if unlisted {
                    self.unload_unlisted(w, who, at, &run, now)?;
                } else {
                    self.unload_machine(w, who, at, &run, now)?;
                }
            }
            self.machine_runs.remove(k);
            return Ok(true);
        }
        if unlisted {
            if run.occupies() {
                self.unload_unlisted(w, who, at, &run, now)?;
            }
            // The batch goes back on the board for a machine that still has a row.
            let waiting = &mut self.machine_runs[k];
            (waiting.loaded, waiting.at) = (false, None);
            waiting.held.clear();
            return Ok(true);
        }
        let row = row.ok_or(Reason::NoStation)?;
        let fuel_slot: Vec<u32> = row.fuel.into_iter().collect();
        let powered = row.power || run.batch.powered;
        let unpowered = powered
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
            for (item, n) in &run.to_load() {
                fed = fed.and_then(|()| self.feed_machine(w, who, at, (item, *n, Face::Up), now));
            }
            // The machine's own fuel leaves only once it has taken the batch.
            if fed.is_err() {
                run.fuel = None;
            } else if let Some((fuel, n)) = &run.fuel {
                if let Some((old, m)) = Camp::fuel_inside(w, at, &run.batch)
                    && old != *fuel
                {
                    fed = self.machine_take(w, who, (at, &fuel_slot), &old, m, now).map(drop);
                }
                fed = fed.and_then(|()| self.feed_machine(w, who, at, (fuel, *n, Face::Side), now));
            }
            if let Err(reason) = fed {
                // Everything the batch could have put in, held tools included.
                run.loaded = true;
                // Never half-loaded: the task's store stages return what comes back out.
                self.unload_machine(w, who, at, &run, now)?;
                self.machine_runs[k].held.clear();
                if reason == Reason::NoStorageSpace {
                    self.rt.resting_machines.insert(at, now.saturating_add(REST_TICKS));
                }
                return Err(reason);
            }
            run.at = Some(at);
            run.loaded = true;
            run.on = w.block(at).id().map(str::to_owned);
            run.no_power = false;
            run.held.clear();
            run.since = now;
            self.machine_runs[k] = run;
            return Ok(false);
        }
        let into = w.slot_contents(at, &row.input).ok_or(Reason::NoStation)?;
        let out = w.slot_contents(at, &row.output).ok_or(Reason::NoStation)?;
        // A refuel fetched on a return visit.
        let lying = if row.fuel.is_some() { Camp::fuel_inside(w, at, &run.batch) } else { None };
        if let Some((fuel, n)) = &run.fuel
            && !lying.as_ref().is_some_and(|l| l.0 == *fuel)
            && w.cargo(who).get(fuel).copied().unwrap_or(0) >= *n
        {
            if let Some((old, m)) = lying {
                self.machine_take(w, who, (at, &fuel_slot), &old, m, now)?;
            }
            self.feed_machine(w, who, at, (fuel, *n, Face::Side), now)?;
            run.since = now;
            self.machine_runs[k] = run;
            return Ok(false);
        }
        let ready = run
            .batch
            .outputs
            .first()
            .is_some_and(|(item, n)| out.get(item).is_some_and(|have| have >= n));
        let consumed = !run
            .batch
            .inputs
            .iter()
            .any(|(item, _)| into.contains_key(item));
        let produced = run
            .batch
            .outputs
            .iter()
            .any(|(item, _)| out.contains_key(item));
        // Inputs and output both gone past the deadline: someone else emptied the machine.
        let lost = consumed && !produced && now.saturating_sub(run.since) >= run.batch.patience();
        if ready || (consumed && produced) || lost {
            for (item, n) in &run.batch.outputs {
                if self.machine_take(w, who, (at, &row.output), item, *n, now)? > 0 {
                    self.note_stored(i, w, at, item);
                }
            }
            for (item, n) in self.hand_over_tools(k, &run.batch, at) {
                self.machine_take(w, who, (at, &row.input), &item, n, now)?;
            }
            self.take_bucket(w, who, at, &run.batch, now)?;
            self.machine_runs.remove(k);
            return Ok(true);
        }
        let silent = now.saturating_sub(run.since) >= run.batch.patience();
        if unpowered || silent {
            let reason = if powered {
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
            if silent {
                self.rt.resting_machines.insert(at, now.saturating_add(REST_TICKS));
            }
            let untouched = run.batch.inputs.iter().all(|(item, n)| into.get(item).is_some_and(|have| have >= n));
            // A machine that never started gives the batch back, to run in another one. A powered one may
            // yet get its energy.
            if silent && !powered && untouched {
                self.unload_machine(w, who, at, &run, now)?;
                (run.loaded, run.at) = (false, None);
                run.held.clear();
            }
            run.since = now;
            run.no_power = powered;
            self.machine_runs[k] = run;
            return Err(reason);
        }
        Ok(false)
    }
}
