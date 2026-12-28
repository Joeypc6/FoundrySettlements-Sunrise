//! Hunger, troughs and feed jobs (spec 5A). N1.

use super::data::{self, AnimalDef, DEFAULT_FOOD};
use super::{AnimalData, FEED_TROUGH, Owner, Settings, pens};
use crate::core::camp::{Camp, ZoneKind, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Creature, Line, Pos, Reason, Work, World, manhattan};
use crate::line;
use serde::{Deserialize, Serialize};

/// Minecraft day in ticks.
pub const DAY_TICKS: u64 = 24_000;
/// Staggered hunger pass interval per loaded animal (spec 5A).
pub const HUNGER_PASS_TICKS: u64 = 200;
/// Maximum items held in one feed trough (spec 5A).
pub const TROUGH_CAP: u32 = 64;
/// Troughs under half capacity are queued for refilling (spec 5A).
pub const TROUGH_REFILL_BELOW: u32 = TROUGH_CAP / 2;
/// Handful dropped on an empty feeding spot.
pub const DROP_FEED_COUNT: u32 = 8;
/// Nutrition per grazing bite (spec 5A).
pub const GRAZE_NUTRITION: f32 = 0.5;
/// Fallback nutrition for any listed food absent from `animal_food` (spec 5A).
pub const DEFAULT_FOOD_NUTRITION: f32 = 0.25;
/// Animals below 30% food seek food within 16 blocks (spec 5A).
pub const SEEK_FOOD_FRAC: f32 = 0.30;
/// Search radius in blocks for grazing, troughs, and loose feed (spec 5A).
pub const SEEK_RADIUS: i32 = 16;
/// Baby maximum food and daily hunger scale relative to adult (spec 5A).
pub const BABY_SCALE: f32 = 0.6;
/// Malnutrition rise/fall per day (spec 5A).
pub const MALNUTRITION_RATE_PER_DAY: f32 = 0.45;
/// Malnutrition severity at which the animal is downed (spec 5A).
pub const MALNUTRITION_DOWNED: f32 = 0.8;
/// Malnutrition severity at which the animal dies (spec 5A).
pub const MALNUTRITION_DEATH: f32 = 1.0;
/// Handling XP awarded for feeding an animal or stocking feed (spec 5.1).
pub const XP_FEED: u32 = 2;
/// Health restored by a handler's FeedAnimal action (spec 5.3).
pub const FEED_HEAL: f32 = 4.0;

/// The feed ledger of the colony's troughs (`Camp::troughs`): cell, item, count.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Troughs {
    pub rows: Vec<(Pos, String, u32)>,
}

impl Troughs {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Total feed items currently held at `pos`.
    pub fn total_at(&self, pos: Pos) -> u32 {
        self.rows.iter().filter(|(p, _, _)| *p == pos).map(|(_, _, c)| *c).sum()
    }

    /// Remaining capacity at `pos`.
    pub fn room_at(&self, pos: Pos) -> u32 {
        TROUGH_CAP.saturating_sub(self.total_at(pos))
    }

    /// Distinct positions currently holding feed.
    pub fn positions(&self) -> Vec<Pos> {
        let mut out = Vec::new();
        for (p, _, c) in &self.rows {
            if *c > 0 && !out.contains(p) {
                out.push(*p);
            }
        }
        out
    }

    /// First item stored at `pos` accepted by `accepts`.
    pub fn food_at(&self, pos: Pos, accepts: impl Fn(&str) -> bool) -> Option<String> {
        self.rows
            .iter()
            .find(|(p, item, count)| *p == pos && *count > 0 && accepts(item))
            .map(|(_, item, _)| item.clone())
    }

    /// Adds feed; returns how many items fitted (up to [`TROUGH_CAP`] per cell).
    pub fn fill(&mut self, pos: Pos, item: &str, count: u32) -> u32 {
        let add = count.min(self.room_at(pos));
        if add == 0 {
            return 0;
        }
        if let Some(row) = self.rows.iter_mut().find(|(p, it, _)| *p == pos && it == item) {
            row.2 = row.2.saturating_add(add);
        } else {
            self.rows.push((pos, item.to_owned(), add));
        }
        add
    }

    /// Eats one `item` from `pos`. Returns `true` if one was available and consumed.
    pub fn eat(&mut self, pos: Pos, item: &str) -> bool {
        let Some(idx) = self.rows.iter().position(|(p, it, c)| *p == pos && it == item && *c > 0) else {
            return false;
        };
        self.rows[idx].2 -= 1;
        if self.rows[idx].2 == 0 {
            self.rows.remove(idx);
        }
        true
    }

    /// The trough broke: removes all rows at `pos` and returns what it held.
    pub fn remove(&mut self, pos: Pos) -> Vec<(String, u32)> {
        let mut dropped = Vec::new();
        let mut kept = Vec::with_capacity(self.rows.len());
        for row in self.rows.drain(..) {
            if row.0 == pos {
                if row.2 > 0 {
                    dropped.push((row.1, row.2));
                }
            } else {
                kept.push(row);
            }
        }
        self.rows = kept;
        dropped
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hunger {
    #[default]
    Fed,
    Hungry,
    Urgent,
    Starving,
}

impl Hunger {
    /// Product and gathering rate multiplier for this hunger stage (spec 5A).
    pub fn product_factor(self) -> f32 {
        match self {
            Hunger::Fed => 1.0,
            Hunger::Hungry => 0.5,
            Hunger::Urgent => 0.25,
            Hunger::Starving => 0.0,
        }
    }

    /// Baby growth rate multiplier for this hunger stage (spec 5A).
    pub fn growth_factor(self) -> f32 {
        self.product_factor()
    }

    /// Only a Fed animal breeds (spec 5A).
    pub fn may_breed(self) -> bool {
        matches!(self, Hunger::Fed)
    }

    /// Translated label for UI and Jade (spec 10).
    pub fn line(self) -> Line {
        match self {
            Hunger::Fed => line!("screen.foundry_settlements.animals_fed", "Fed"),
            Hunger::Hungry => line!("screen.foundry_settlements.animals_hungry", "Hungry"),
            Hunger::Urgent => line!("screen.foundry_settlements.animals_urgent", "Urgently hungry"),
            Hunger::Starving => line!("screen.foundry_settlements.animals_starving", "Starving"),
        }
    }
}

/// Maximum nutrition capacity for this animal (`body_size`, x0.6 for a baby).
pub fn max_food(def: &AnimalDef, baby: bool) -> f32 {
    let scale = if baby { BABY_SCALE } else { 1.0 };
    (def.body_size() * scale).max(0.05)
}

/// Hunger-rate multiplier while malnutrition is above 0 (spec 5A):
/// x1.5 from >0, x2 from 0.2, x2.5 from 0.4, x3 from 0.6.
pub fn malnutrition_hunger_mult(severity: f32) -> f32 {
    if severity <= 0.0 {
        1.0
    } else if severity < 0.2 {
        1.5
    } else if severity < 0.4 {
        2.0
    } else if severity < 0.6 {
        2.5
    } else {
        3.0
    }
}

/// Movement speed multiplier from malnutrition (spec 5A): `1 - severity / 2`.
pub fn malnutrition_speed_mult(severity: f32) -> f32 {
    (1.0 - severity.clamp(0.0, 1.0) / 2.0).clamp(0.5, 1.0)
}

/// Attribute modifier delta for `AddMultipliedTotal` on `minecraft:movement_speed`.
pub fn malnutrition_speed_delta(severity: f32) -> f64 {
    -(f64::from(severity.clamp(0.0, 1.0)) / 2.0)
}

/// Whether the animal is below 30% food and should seek food (spec 5A).
pub fn needs_food(data: &AnimalData, def: &AnimalDef, baby: bool) -> bool {
    let max = max_food(def, baby);
    def.hunger() > 0.0 && data.food < max * SEEK_FOOD_FRAC
}

/// Whether the animal is full enough to stop eating.
pub fn is_full(data: &AnimalData, def: &AnimalDef, baby: bool) -> bool {
    data.food >= max_food(def, baby) - 1e-4
}

/// Adds `nutrition` to `data.food`, clamped to `max_food(def, baby)`. Returns true if any was gained.
pub fn eat_nutrition(data: &mut AnimalData, def: &AnimalDef, baby: bool, nutrition: f32) -> bool {
    if nutrition <= 0.0 {
        return false;
    }
    let max = max_food(def, baby);
    let before = data.food.clamp(0.0, max);
    let after = (before + nutrition).min(max);
    data.food = after;
    after > before + 1e-6
}

/// Whether starvation severity has reached the downed threshold (0.8).
pub fn is_starvation_downed(data: &AnimalData) -> bool {
    data.malnutrition >= MALNUTRITION_DOWNED
}

/// Whether starvation severity has reached the lethal threshold (1.0).
pub fn is_starvation_dead(data: &AnimalData) -> bool {
    data.malnutrition >= MALNUTRITION_DEATH
}

/// A starving colony animal gives nothing (spec 5A). A new tame that no hunger pass has reached is not starving.
pub fn gives_nothing(data: &AnimalData, def: &AnimalDef, baby: bool) -> bool {
    matches!(data.owner, Some(Owner::Colony(_)))
        && (data.fed_at > 0 || data.malnutrition > 0.0)
        && hunger_stage(data, def, baby) == Hunger::Starving
}

/// The stage of an animal's food (spec 5A).
pub fn hunger_stage(data: &AnimalData, def: &AnimalDef, baby: bool) -> Hunger {
    // Without hunger (an unlisted mod mob, #157) old food values mean nothing.
    if def.hunger() <= 0.0 {
        return Hunger::Fed;
    }
    if data.food <= 0.0 {
        return Hunger::Starving;
    }
    let frac = data.food / max_food(def, baby);
    if frac > 0.25 {
        Hunger::Fed
    } else if frac >= 0.125 {
        Hunger::Hungry
    } else {
        Hunger::Urgent
    }
}

fn food_loss(def: &AnimalDef, baby: bool, malnutrition: f32, dt: u64, rules: &Settings) -> f32 {
    let baby_scale = if baby { BABY_SCALE } else { 1.0 };
    let pct = rules.hunger_percent.clamp(0, 500) as f32 / 100.0;
    let daily = def.hunger().max(0.0) * baby_scale * pct * malnutrition_hunger_mult(malnutrition);
    daily * (dt as f32 / DAY_TICKS as f32)
}

/// Advances food and malnutrition by `dt` ticks (spec 5A).
/// When `animal_hunger` or `animals` is off, both values are frozen.
pub fn advance(data: &mut AnimalData, def: &AnimalDef, baby: bool, dt: u64, rules: &Settings) {
    if !rules.animals || !rules.hunger || dt == 0 {
        return;
    }
    let max = max_food(def, baby);
    let loss = food_loss(def, baby, data.malnutrition, dt, rules);
    data.food = (data.food.min(max) - loss).max(0.0);

    let mal_step = MALNUTRITION_RATE_PER_DAY * (dt as f32 / DAY_TICKS as f32);
    if data.food <= 0.0 {
        data.malnutrition = (data.malnutrition + mal_step).min(MALNUTRITION_DEATH);
    } else {
        data.malnutrition = (data.malnutrition - mal_step).max(0.0);
    }
}

/// Unload catch-up: food drops to no lower than 0 and malnutrition does not accrue (spec 5A).
pub fn catch_up_unloaded(data: &mut AnimalData, def: &AnimalDef, baby: bool, dt: u64, rules: &Settings) {
    if !rules.animals || !rules.hunger || dt == 0 {
        return;
    }
    let max = max_food(def, baby);
    let loss = food_loss(def, baby, data.malnutrition, dt, rules);
    data.food = (data.food.min(max) - loss).max(0.0);
}

/// Concrete item IDs an animal accepts as feed (resolves `#tag` via `data::breed_food`, else `DEFAULT_FOOD`).
fn concrete_foods(kind: &str, def: Option<&AnimalDef>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(d) = def {
        for f in d.foods() {
            if !f.starts_with('#') && !out.contains(&f) {
                out.push(f);
            }
        }
    }
    if out.is_empty() {
        if let Some(fallback) = data::breed_food(kind, def) {
            out.push(fallback);
        } else {
            out.push(DEFAULT_FOOD.to_owned());
        }
    }
    out
}

fn assigned_pen(camp: &Camp, handle: u64) -> Option<u32> {
    let row = camp.herd.iter().find(|r| super::handle_of(r.uuid) == handle)?;
    pens::pen_of(camp, row.uuid)
}

/// Collects tamed living animals from the camp's last scan, deduplicated by handle.
fn camp_animals(camp: &Camp) -> Vec<&Creature> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for a in camp
        .rt
        .tamed_animals
        .iter()
        .chain(camp.rt.animals.iter().map(|(_, a)| a))
        .chain(camp.rt.downed_animals.iter().filter(|a| a.tamed))
    {
        if a.corpse || seen.contains(&a.handle) {
            continue;
        }
        seen.push(a.handle);
        out.push(a);
    }
    out
}

/// Animals in `pos`'s pasture (standing inside or explicitly assigned via `pens::pen_of`), or within `SEEK_RADIUS`.
fn animals_for_station<'a>(camp: &'a Camp, all: &[&'a Creature], pos: Pos) -> Vec<&'a Creature> {
    if let Some(zone) = super::pens::pen_at(&camp.zones, pos) {
        all.iter()
            .copied()
            .filter(|a| super::pens::holds_cell(&camp.zones, zone, block_of(a.pos)) || assigned_pen(camp, a.handle) == Some(zone.id))
            .collect()
    } else {
        all.iter()
            .copied()
            .filter(|a| {
                let p = block_of(a.pos);
                (p[0] - pos[0]).abs() <= SEEK_RADIUS && (p[2] - pos[2]).abs() <= SEEK_RADIUS
            })
            .collect()
    }
}

/// Picks a feed item for `animals`: prefers stock, else first accepted concrete item; skips zero-hunger kinds.
fn pick_feed(camp: &Camp, w: &dyn World, animals: &[&Creature]) -> Option<(String, bool)> {
    let mut candidates = Vec::new();
    for a in animals {
        let def = w.animal_def(&a.kind);
        if def.as_ref().is_some_and(|d| d.hunger() <= 0.0) {
            continue;
        }
        for item in concrete_foods(&a.kind, def.as_ref()) {
            if !candidates.contains(&item) {
                candidates.push(item);
            }
        }
    }
    if let Some(in_stock) = candidates.iter().find(|item| camp.stock(w, item) > 0) {
        return Some((in_stock.clone(), true));
    }
    candidates.into_iter().next().map(|item| (item, false))
}

/// Whether `animal` has a stocked trough or loose feed within reach inside its pen/area.
pub(super) fn has_reachable_food(camp: &Camp, w: &dyn World, animal: &Creature, def: &AnimalDef) -> bool {
    let ap = block_of(animal.pos);
    let foods = concrete_foods(&animal.kind, Some(def));
    let pen = assigned_pen(camp, animal.handle)
        .and_then(|zid| camp.zones.iter().find(|z| z.id == zid && z.kind == ZoneKind::Pasture))
        .or_else(|| super::pens::pen_at(&camp.zones, ap));
    let area = camp.herd.iter().find(|r| super::handle_of(r.uuid) == animal.handle).and_then(|r| super::pens::area_of(camp, r.uuid));
    let in_bounds = |p: Pos| {
        (p[0] - ap[0]).abs() <= SEEK_RADIUS
            && (p[2] - ap[2]).abs() <= SEEK_RADIUS
            && match area {
                Some(a) => a.contains(p),
                None => pen.is_none_or(|z| super::pens::in_pen_cell(z, p)),
            }
    };
    if camp.troughs.positions().into_iter().any(|tp| {
        in_bounds(tp) && camp.troughs.food_at(tp, |it| foods.iter().any(|f| f == it)).is_some()
    }) {
        return true;
    }
    w.items(ap, SEEK_RADIUS).iter().any(|l| {
        l.count > 0 && in_bounds(block_of(l.pos)) && foods.iter().any(|f| f == &l.item)
    })
}

/// Plans `FillTrough`, `DropFeed`, and `FeedAnimal` (for downed/starving tamed animals).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.hunger {
        return;
    }
    let animals = camp_animals(camp);
    if animals.is_empty() {
        return;
    }

    // 1. Feed troughs under half capacity with animals that eat that feed in their pen/area.
    let mut troughs = camp.rt.feed_troughs.clone();
    troughs.sort_by_key(|p| (manhattan(*p, camp.center), *p));
    for pos in troughs {
        let current = camp.troughs.total_at(pos);
        if current >= TROUGH_REFILL_BELOW {
            continue;
        }
        let eaters = animals_for_station(camp, &animals, pos);
        if eaters.is_empty() {
            continue;
        }
        let Some((item, _has_stock)) = pick_feed(camp, w, &eaters) else {
            continue;
        };
        let need = TROUGH_CAP.saturating_sub(current);
        board.push(Job {
            key: JobKey::FillTrough { pos },
            at: pos,
            urgent: current == 0,
            detail: Detail::FillTrough { item, count: need },
        });
    }

    // 2. Empty feeding spots with animals that eat that feed in their pen/area.
    let mut spots = camp.rt.feeding_spots.clone();
    spots.sort_by_key(|p| (manhattan(*p, camp.center), *p));
    for pos in spots {
        let eaters = animals_for_station(camp, &animals, pos);
        if eaters.is_empty() {
            continue;
        }
        let Some((item, _has_stock)) = pick_feed(camp, w, &eaters) else {
            continue;
        };
        let has_loose = w.items(pos, 1).iter().any(|l| {
            let lp = block_of(l.pos);
            manhattan(lp, pos) <= 1
                && l.count > 0
                && eaters.iter().any(|a| concrete_foods(&a.kind, w.animal_def(&a.kind).as_ref()).contains(&l.item))
        });
        if has_loose {
            continue;
        }
        board.push(Job {
            key: JobKey::DropFeed { pos },
            at: pos,
            urgent: false,
            detail: Detail::DropFeed { item, count: DROP_FEED_COUNT },
        });
    }

    // 3. Hand-feed downed starving tamed animals and standing starving ones that cannot reach food (spec 5.3).
    let mut planned_feed = Vec::new();
    for a in camp.rt.downed_animals.iter().filter(|a| a.tamed && !a.corpse) {
        let def = w.animal_def(&a.kind);
        let needs_hand = w.animal_data(a.handle).is_some_and(|d| {
            is_starvation_downed(&d)
                || def.as_ref().is_some_and(|df| hunger_stage(&d, df, a.baby) == Hunger::Starving)
        });
        if !needs_hand {
            continue;
        }
        let Some((food, _)) = pick_feed(camp, w, &[a]) else {
            continue;
        };
        planned_feed.push(a.handle);
        board.push(Job {
            key: JobKey::FeedAnimal { target: a.handle },
            at: block_of(a.pos),
            urgent: true,
            detail: Detail::FeedAnimal { kind: a.kind.clone(), food },
        });
    }
    for a in animals.iter().copied().filter(|a| a.tamed && !a.downed && !a.corpse) {
        if planned_feed.contains(&a.handle) {
            continue;
        }
        let Some(def) = w.animal_def(&a.kind) else {
            continue;
        };
        if def.hunger() <= 0.0 {
            continue;
        }
        let starving = w.animal_data(a.handle).is_some_and(|d| hunger_stage(&d, &def, a.baby) == Hunger::Starving);
        if !starving || has_reachable_food(camp, w, a, &def) {
            continue;
        }
        let Some((food, _)) = pick_feed(camp, w, &[a]) else {
            continue;
        };
        planned_feed.push(a.handle);
        board.push(Job {
            key: JobKey::FeedAnimal { target: a.handle },
            at: block_of(a.pos),
            urgent: true,
            detail: Detail::FeedAnimal { kind: a.kind.clone(), food },
        });
    }
}

/// Stages `FillTrough`, `DropFeed`, and `FeedAnimal` jobs.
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
    match &job.detail {
        Detail::FillTrough { item, count } => {
            let room = camp.troughs.room_at(job.at);
            if room == 0 {
                return Err(Reason::Refused("trough is full".into()));
            }
            let want = (*count).min(room).clamp(1, TROUGH_CAP);
            let have = cargo.get(item).copied().unwrap_or(0);
            let avail = have.saturating_add(camp.stock(w, item));
            let take = if avail > 0 { want.min(avail) } else { 1 };
            camp.fetch(w, item, take, job.at, cargo, stages, reserved)?;
            stages.push(Stage::timed(job.at, Action::StockFeed { pos: job.at, item: item.clone(), count: take }, 10));
            Ok(())
        }
        Detail::DropFeed { item, count } => {
            let want = (*count).clamp(1, TROUGH_CAP);
            let have = cargo.get(item).copied().unwrap_or(0);
            let avail = have.saturating_add(camp.stock(w, item));
            let take = if avail > 0 { want.min(avail) } else { 1 };
            camp.fetch(w, item, take, job.at, cargo, stages, reserved)?;
            stages.push(Stage::timed(job.at, Action::StockFeed { pos: job.at, item: item.clone(), count: take }, 10));
            Ok(())
        }
        Detail::FeedAnimal { food, .. } => {
            let JobKey::FeedAnimal { target } = job.key else {
                return Err(Reason::Refused("unknown job".into()));
            };
            camp.fetch(w, food, 1, job.at, cargo, stages, reserved)?;
            stages.push(Stage::timed(job.at, Action::FeedAnimal { target, item: food.clone() }, 10));
            Ok(())
        }
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

/// Executes `Action::StockFeed` and `Action::FeedAnimal`, awarding Handling XP.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let c = camp.colonists[i].id;
    match action {
        Action::StockFeed { pos, item, count } => {
            let is_trough = w.block(*pos).id() == Some(FEED_TROUGH) || camp.rt.feed_troughs.contains(pos);
            if is_trough {
                let want = (*count).min(camp.troughs.room_at(*pos));
                if want == 0 {
                    return Ok(true);
                }
                let taken = w.stock_feed(c, *pos, item, want)?;
                if taken > 0 {
                    camp.troughs.fill(*pos, item, taken);
                    camp.gain(i, Work::Ranch, XP_FEED, now);
                }
                Ok(true)
            } else {
                let taken = w.stock_feed(c, *pos, item, *count)?;
                if taken > 0 {
                    camp.gain(i, Work::Ranch, XP_FEED, now);
                }
                Ok(true)
            }
        }
        Action::FeedAnimal { target, item } => {
            w.feed_animal(c, *target, item)?;
            camp.gain(i, Work::Ranch, XP_FEED, now);
            if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
                if let Some(data) = w.animal_data(*target) {
                    row.data = data;
                }
            }
            Ok(true)
        }
        _ => Ok(true),
    }
}
