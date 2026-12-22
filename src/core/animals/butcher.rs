//! Butcher job and colonist carrying (spec 3.3, 5.4). A3.

use super::corpse::{self, Stage as CorpseStage};
use super::{BUTCHER_TABLE, jobs};
use crate::core::camp::{Camp, Colonist, TaskKind, block_of};
use crate::core::filth::Kind as FilthKind;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Pos, Reason, Work, World, manhattan};
use serde::{Deserialize, Serialize};

/// Base ticks spent butchering at a butcher table before work-speed scaling (spec 3.3).
pub const BUTCHER_TICKS: u32 = 180;
/// Ticks spent lifting an animal before carrying it (matches colonist Rescue / Bury).
pub const CARRY_LIFT_TICKS: u32 = 20;
/// Vertical offset in blocks while a colonist carries an animal (spec 5.4).
pub const CARRY_Y_OFFSET: f64 = 1.2;
/// Cook XP awarded for finishing a butcher job.
pub const BUTCHER_XP: u32 = 4;

/// Raw meats the "butcher until X meat" bill counts in the stockpile.
pub const MEATS: [&str; 5] = ["minecraft:beef", "minecraft:porkchop", "minecraft:mutton", "minecraft:chicken", "minecraft:rabbit"];
/// Largest meat limit a bill can be set to.
pub const MAX_MEAT_LIMIT: u32 = 640;
/// Meat a left or right click moves the limit by.
pub const MEAT_STEP: u32 = 32;

/// The camp's butcher-table bills: butcher everything, or only until the stockpile holds `meat_limit` raw meat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bills {
    pub on: bool,
    /// 0 butchers every corpse; otherwise corpses wait while the stockpile holds this much meat.
    pub meat_limit: u32,
    pub hides_on: bool,
    pub hides_limit: u32,
    pub bones_on: bool,
    pub bones_limit: u32,
}

impl Default for Bills {
    fn default() -> Self {
        Bills { on: true, meat_limit: 0, hides_on: false, hides_limit: 32, bones_on: false, bones_limit: 32 }
    }
}

impl Bills {
    pub fn is_default(&self) -> bool {
        *self == Bills::default()
    }

    /// Whether a corpse may be butchered with `meat` raw meat in stock.
    pub fn allows(&self, meat: u32) -> bool {
        self.on && (self.meat_limit == 0 || meat < self.meat_limit)
    }

    pub fn needs(&self, meat: u32, hides: u32, bones: u32) -> bool {
        self.allows(meat) || (self.hides_on && hides < self.hides_limit) || (self.bones_on && bones < self.bones_limit)
    }

    /// Moves the limit one step (`up` or down), clamped; 0 means no limit.
    pub fn step_limit(&mut self, up: bool) {
        self.meat_limit = if up { self.meat_limit.saturating_add(MEAT_STEP).min(MAX_MEAT_LIMIT) } else { self.meat_limit.saturating_sub(MEAT_STEP) };
    }
}

/// Raw meat in the camp's stockpile.
pub fn meat_stock(camp: &Camp, w: &dyn World) -> u32 {
    MEATS.iter().map(|m| camp.stock(w, m)).sum()
}

pub fn needed(camp: &Camp, w: &dyn World) -> bool {
    camp.butcher_bills.needs(meat_stock(camp, w), camp.stock(w, "minecraft:leather"), camp.stock(w, "minecraft:bone"))
}

/// Whether an item id looks like an axe (fallback when item tags are unavailable).
pub fn is_axe_id(item_id: &str) -> bool {
    let short = crate::core::short(item_id);
    short == "axe" || short.ends_with("_axe")
}

/// Share of the drops a cook of `level` gets (spec 3.3: `0.75 + 0.025 * s`, `s = 2 * level`).
pub fn efficiency(level: u32) -> f32 {
    0.75 + 0.025 * jobs::skill(level) as f32
}

/// Effective drop factor for a cook of `level` on a corpse at `stage`.
pub fn yield_for(level: u32, stage: CorpseStage) -> f32 {
    efficiency(level) * corpse::yield_factor(stage)
}

/// Nearest butcher table in the camp to `from`, if any.
fn nearest_table(camp: &Camp, from: Pos) -> Option<Pos> {
    camp.rt.butcher_tables.iter().copied().min_by_key(|t| (manhattan(from, *t), *t))
}

/// The table a butcher job on `handle` is bound for, if a colonist has one.
fn claimed_table(camp: &Camp, handle: u64) -> Option<Pos> {
    camp.colonists.iter().find_map(|c| match c.task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Job(JobKey::Butcher { target, table })) if *target == handle => Some(*table),
        _ => None,
    })
}

/// Corpses bound for `table`: claimed by a job there, else unclaimed with it as their nearest table.
pub fn corpses_at(camp: &Camp, table: Pos) -> usize {
    camp.rt
        .dead_animals
        .iter()
        .filter(|d| d.corpse)
        .filter(|d| {
            let at = block_of(d.pos);
            // A table just placed may not be in the scanned list yet.
            let nearest = || nearest_table(camp, at).filter(|t| (manhattan(at, *t), *t) < (manhattan(at, table), table)).unwrap_or(table);
            claimed_table(camp, d.handle).unwrap_or_else(nearest) == table
        })
        .count()
}

/// Colonists on a butcher job at `table`.
pub fn workers_at(camp: &Camp, table: Pos) -> impl Iterator<Item = &Colonist> {
    camp.colonists.iter().filter(move |c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Butcher { table: at, .. })) if *at == table))
}

fn has_table(camp: &Camp, w: &dyn World, table: Pos) -> bool {
    w.block(table).id() == Some(BUTCHER_TABLE) || camp.rt.butcher_tables.contains(&table)
}

fn is_butcherable(w: &dyn World, handle: u64) -> bool {
    match w.animal_data(handle).and_then(|d| d.corpse) {
        Some(cs) => !matches!(corpse::stage(&cs), CorpseStage::Dessicated | CorpseStage::Gone),
        None => true,
    }
}

/// Plans `JobKey::Butcher` for each non-dessicated animal corpse in the camp when a butcher table exists (spec 3.3, 5.3).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.corpses || camp.rt.butcher_tables.is_empty() {
        return;
    }
    if !needed(camp, w) {
        return;
    }
    for body in &camp.rt.dead_animals {
        if !body.corpse {
            continue;
        }
        if !is_butcherable(w, body.handle) {
            continue;
        }
        let at = block_of(body.pos);
        let Some(table) = nearest_table(camp, at) else { continue };
        board.push(Job {
            key: JobKey::Butcher { target: body.handle, table },
            at,
            urgent: false,
            detail: Detail::Butcher { kind: body.kind.clone(), table },
        });
    }
}

/// Stages a `Butcher` job: walk to corpse & lift, carry to butcher table & set down, butcher for 180 ticks / speed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    i: usize,
    job: &Job,
    w: &dyn World,
    _cargo: &Counts,
    stages: &mut Vec<Stage>,
    _reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let (JobKey::Butcher { target, table }, Detail::Butcher { .. }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("unknown job".into()));
    };
    if !has_table(camp, w, *table) {
        return Err(Reason::NoStation);
    }
    let carrier = camp.colonists[i].id;
    if camp.rt.carried_animal.get(target).is_some_and(|&by| by != carrier) {
        return Err(Reason::Refused("carried by someone else".into()));
    }
    let from = super::seen(camp, *target).map(|c| block_of(c.pos)).unwrap_or(job.at);
    stages.push(Stage::timed(from, Action::CarryAnimal { target: *target, to: *table }, CARRY_LIFT_TICKS));
    stages.push(Stage::new(*table, Action::CarryAnimal { target: *target, to: *table }));
    stages.push(Stage::timed(*table, Action::ButcherAnimal { target: *target, table: *table }, camp.workstation_ticks(*table, BUTCHER_TICKS)));
    Ok(())
}

/// Executes `Action::CarryAnimal` (lift / set down) and `Action::ButcherAnimal` (spec 3.3, 5.4).
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let c = camp.colonists[i].id;
    match action {
        Action::CarryAnimal { target, to } => match camp.rt.carried_animal.get(target).copied() {
            None => {
                w.carry_animal(c, *target, None)?;
                camp.rt.carried_animal.insert(*target, c);
                Ok(true)
            }
            Some(by) if by != c => Err(Reason::Refused("carried by someone else".into())),
            Some(_) => {
                w.carry_animal(c, *target, Some(*to))?;
                camp.rt.carried_animal.remove(target);
                Ok(true)
            }
        },
        Action::ButcherAnimal { target, table } => {
            if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.corpses || !needed(camp, w) {
                return Err(Reason::Refused("butchering bill no longer needs work".into()));
            }
            if !has_table(camp, w, *table) {
                return Err(Reason::NoStation);
            }
            camp.rt.carried_animal.remove(target);
            let level = camp.colonists[i].skill(Work::Cook);
            let factor = efficiency(level);
            w.butcher_animal(c, *target, *table, factor)?;
            camp.gain(i, Work::Cook, BUTCHER_XP, now);
            // Blood decal beside the butcher table (respects filth_blood_percent and client Gore tint).
            if !camp.rt.filth.settings.off && !camp.rt.filth.settings.blood_suppressed() {
                let spot = w.colonist_pos(c).map(block_of).unwrap_or(*table);
                camp.add_filth(w, spot, FilthKind::Blood, 1);
            }
            Ok(true)
        }
        _ => Ok(true),
    }
}

/// Keeps every carried animal riding with its carrier each tick; if the carrier drops the job or is gone, sets it down (spec 5.4).
pub(crate) fn carry_follow(camp: &mut Camp, w: &mut dyn World) {
    if camp.rt.carried_animal.is_empty() {
        return;
    }
    let carried = std::mem::take(&mut camp.rt.carried_animal);
    for (handle, carrier) in carried {
        let still_carrying = !camp.rt.downed.contains(&carrier)
            && camp.index(carrier).is_some_and(|ci| {
                camp.colonists[ci].task.as_ref().is_some_and(|t| {
                    matches!(
                        &t.kind,
                        TaskKind::Job(JobKey::Butcher { target, .. } | JobKey::RescueAnimal { target, .. } | JobKey::Cure { target }) if *target == handle
                    ) && t.stages.iter().any(|s| {
                        matches!(s.action, Action::CarryAnimal { target, .. } | Action::LayAnimal { target, .. } if target == handle)
                    })
                })
            });
        if still_carrying && w.carry_animal(carrier, handle, None).is_ok() {
            camp.rt.carried_animal.insert(handle, carrier);
        } else {
            let drop_at = w.colonist_pos(carrier).map(block_of).unwrap_or(camp.center);
            let _ = w.carry_animal(carrier, handle, Some(drop_at));
        }
    }
}
