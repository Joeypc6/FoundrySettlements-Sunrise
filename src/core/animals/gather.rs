//! Gathering products and hand-feeding (spec 5.3). H2.

use super::data::{AnimalDef, Product, ProductType};
use super::{AnimalData, Owner, hunger};
use crate::core::camp::{Camp, Colonist, ZoneKind, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Creature, Pos, Reason, Work, World, manhattan};
use std::collections::BTreeSet;

/// Handling XP awarded for one gather action (spec 5.1).
pub const XP_GATHER: u32 = 2;

/// How far from a laying animal (outside its pasture) its product still counts as laid.
const LAID_REACH: u32 = 8;

/// Cold and warm chickens lay their own egg colours where the data map says `minecraft:egg`.
fn is_laid(result: &str, item: &str) -> bool {
    result == item || (result == "minecraft:egg" && matches!(item, "minecraft:blue_egg" | "minecraft:brown_egg"))
}

/// Loose stacks that are a herd or pasture animal's laid product; handlers may collect them as well as haulers.
pub(crate) fn laid_items(camp: &Camp, w: &dyn World) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    if !camp.rt.animal_rules.animals {
        return out;
    }
    let herd = camp
        .herd
        .iter()
        .filter(|r| matches!(r.data.owner, Some(Owner::Colony(_))) && r.data.corpse.is_none())
        .map(|r| (r.kind.as_str(), r.pos, r.pen));
    let pastured = camp.rt.animals.iter().map(|(zone, a)| (a.kind.as_str(), block_of(a.pos), Some(*zone)));
    let mut layers = Vec::new();
    for (kind, pos, pen) in herd.chain(pastured) {
        let Some(def) = w.animal_def(kind) else { continue };
        let pen = pen.and_then(|id| camp.zones.iter().find(|z| z.id == id && z.kind == ZoneKind::Pasture));
        for product in def.products().iter().filter(|p| p.kind == ProductType::Lays) {
            layers.push((pos, pen, product.result.clone()));
        }
    }
    if layers.is_empty() {
        return out;
    }
    for loose in camp.collectable(w) {
        let at = block_of(loose.pos);
        if layers.iter().any(|(pos, pen, result)| is_laid(result, &loose.item) && (manhattan(*pos, at) <= LAID_REACH || pen.is_some_and(|z| super::pens::in_pen(z, loose.pos)))) {
            out.insert(loose.handle);
        }
    }
    out
}

impl Camp {
    /// `effective_priority` for one job: a laid product's pickup is ranching work as much as hauling.
    pub(crate) fn job_priority(&self, c: &Colonist, key: &JobKey) -> Option<u8> {
        if self.job_order(key).is_some_and(|o| self.for_electricians(o)) {
            return self.is_electrician(c).then_some(1);
        }
        let own = self.effective_priority(c, key.work());
        match key {
            // A member's part of leaving, whatever they think of hauling.
            JobKey::PackCaravan { .. } => Some(1),
            // Doctors carry the downed too.
            JobKey::Rescue { .. } => own.or_else(|| self.effective_priority(c, Work::Doctor)),
            JobKey::Collect { handle } if self.rt.laid_items.contains(handle) => own.into_iter().chain(self.effective_priority(c, Work::Ranch)).min(),
            _ => own,
        }
    }
}

/// Dwell ticks for the `GatherProduct` stage.
const GATHER_DWELL: u32 = 20;

/// Chance a gathered product is lost at the colony sim skill `s`: `max(0, 0.3 - 0.015 * s)` (spec 5.3).
pub fn waste_chance(s: u32) -> f32 {
    (0.3 - 0.015 * (s as f32)).max(0.0)
}

/// Whether a roll in `0..1_000_000` (from `tame::next_roll`) wastes the product at skill `s`.
pub fn is_wasted(s: u32, roll_million: u32) -> bool {
    let p = waste_chance(s);
    if p <= 0.0 {
        return false;
    }
    let threshold = (f64::from(p) * 1_000_000.0).round() as u32;
    (roll_million % 1_000_000) < threshold
}

/// Product interval adjusted by the animal's hunger stage (spec 5A).
/// Returns `None` when the animal is starving (no product accrual/gathering).
pub fn effective_interval(product: &Product, data: &AnimalData, def: &AnimalDef, baby: bool, hunger_on: bool) -> Option<u64> {
    if !hunger_on {
        return Some(product.interval);
    }
    let factor = hunger::hunger_stage(data, def, baby).product_factor();
    if factor <= 0.0 {
        return None;
    }
    Some(((product.interval as f64) / f64::from(factor)).round() as u64)
}

/// Next tick when `product` is due again after gathering at `now`.
pub fn next_due_at(now: u64, product: &Product, data: &AnimalData, def: &AnimalDef, baby: bool, hunger_on: bool) -> u64 {
    let interval = effective_interval(product, data, def, baby, hunger_on).unwrap_or(product.interval);
    now.saturating_add(interval)
}

/// Whether `product` at index `idx` is due to be gathered at `now`.
pub fn is_due(idx: usize, product: &Product, data: &AnimalData, def: &AnimalDef, baby: bool, hunger_on: bool, now: u64) -> bool {
    if !matches!(product.kind, ProductType::Interact | ProductType::Timed) {
        return false;
    }
    if product.result.is_empty() {
        return false;
    }
    if effective_interval(product, data, def, baby, hunger_on).is_none() {
        return false;
    }
    let due = data.next_product.get(idx).copied().unwrap_or(0);
    now >= due
}

fn find_creature(camp: &Camp, w: &dyn World, handle: u64) -> Option<Creature> {
    if let Some(c) = super::seen(camp, handle) {
        return Some(c.clone());
    }
    let r = camp.radius.min(32);
    w.creatures(camp.center, r).into_iter().find(|c| c.handle == handle)
}

/// Plans `JobKey::Gather` for colony herd animals whose `interact` or `timed` products are due (spec 5.3).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals {
        return;
    }
    let now = w.time();
    let hunger_on = camp.rt.animal_rules.hunger;

    for row in &camp.herd {
        if row.data.owner.is_none() || row.data.corpse.is_some() || row.marks.slaughter {
            continue;
        }
        let handle = super::handle_of(row.uuid);
        let Some(creature) = find_creature(camp, w, handle) else {
            continue;
        };
        if !creature.tamed || creature.baby || creature.downed || creature.corpse {
            continue;
        }
        let Some(def) = w.animal_def(&creature.kind) else {
            continue;
        };
        if def.products().is_empty() {
            continue;
        }
        let data = w.animal_data(handle).unwrap_or_else(|| row.data.clone());
        for (idx, product) in def.products().iter().enumerate() {
            let Ok(prod_idx) = u8::try_from(idx) else {
                break;
            };
            if !is_due(idx, product, &data, &def, creature.baby, hunger_on, now) {
                continue;
            }
            let item = match product.kind {
                ProductType::Interact => product.tool.clone().unwrap_or_default(),
                ProductType::Timed => String::new(),
                ProductType::Shear | ProductType::Lays => continue,
            };
            board.push(Job {
                key: JobKey::Gather { target: handle, product: prod_idx },
                at: block_of(creature.pos),
                urgent: false,
                detail: Detail::Gather { kind: creature.kind.clone(), item, product: prod_idx },
            });
        }
    }
}

/// Stages a `Gather` job: fetches `item` when non-empty, then queues `Action::GatherProduct` (spec 5.3).
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let (JobKey::Gather { target, product }, Detail::Gather { item, .. }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("unknown job".into()));
    };
    if !camp.rt.animal_rules.animals {
        return Err(Reason::Refused("animals disabled".into()));
    }
    if !item.is_empty() {
        camp.fetch(w, item, 1, job.at, cargo, stages, reserved)?;
    }
    stages.push(Stage::timed(
        job.at,
        Action::GatherProduct { target: *target, item: item.clone(), product: *product },
        GATHER_DWELL,
    ));
    Ok(())
}

/// Executes `Action::GatherProduct`: gathers product into cargo, awards Handling XP, and refreshes herd data.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let Action::GatherProduct { target, item, product } = action else {
        return Ok(true);
    };
    let c = camp.colonists[i].id;
    w.gather_product(c, *target, *product, item)?;
    camp.gain(i, Work::Ranch, XP_GATHER, now);
    if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
        if let Some(data) = w.animal_data(*target) {
            row.data = data;
        }
    }
    Ok(true)
}
