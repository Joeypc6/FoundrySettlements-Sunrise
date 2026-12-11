//! TS2-rot-ledger: food poisoning. A cooked batch rolls twice (kitchen cleanliness, then the cook's
//! skill), a poisoned meal sickens the eater for a day in three stages with vomiting.
//!
//! Numbers: the colony-sim wiki Food poisoning (chances, stage durations, multipliers). The cleanliness
//! sign (dirtier = more poison), the level-to-skill map, the mood and the 30-point vomit are speccer
//! choices. Only the move and work multipliers are applied; pain, filtration and eating speed are
//! carried in [`PoisonMods`] for the capacities hook of TS1 comfort-health.

use super::body::Rng;
use super::camp::Camp;
use super::thoughts::{ThoughtDef, DAY};
use super::{ColonistId, Pos, World};
use serde::{Deserialize, Serialize};

/// A poisoning lasts this many ticks.
pub const DURATION: u64 = 24_000;
/// Stage boundaries from the onset.
pub const MAJOR_FROM: u64 = 4_000;
pub const RECOVER_FROM: u64 = 20_000;
/// Outdoors a batch has this chance from its kitchen roll.
pub const P_OUTDOORS: f32 = 0.02;
/// The most a filthy kitchen adds.
pub const P_FILTHY: f32 = 0.05;
/// A kitchen this clean or cleaner poisons nothing; the chance then climbs to [`P_FILTHY`] over
/// [`KITCHEN_SPAN`] points of cleanliness.
pub const KITCHEN_SAFE: f32 = -2.0;
pub const KITCHEN_SPAN: f32 = 3.0;
/// Raw meat, fish and eggs eaten raw.
pub const P_RAW: f32 = 0.02;
/// Hunger a vomit costs.
pub const VOMIT_HUNGER: f32 = 30.0;
/// The decal a vomit leaves (RM3-wiring).

/// "Food poisoning": raw -3 for the episode (unverified, speccer choice).
pub const POISONED: ThoughtDef = ThoughtDef {
    key: "food_poisoning",
    lang: "thought.foundry_settlements.food_poisoning",
    en: "Food poisoning",
    raw: -3,
    span: DAY,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

/// A poisoning in progress (`Option<Poison>` on the colonist).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Poison {
    pub start: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PStage {
    Initial,
    Major,
    Recovering,
}

impl PStage {
    /// The stage as it reads on the colonist page.
    pub fn line(self) -> super::Line {
        match self {
            PStage::Initial => crate::line!("screen.foundry_settlements.poison_initial", "initial"),
            PStage::Major => crate::line!("screen.foundry_settlements.poison_major", "major"),
            PStage::Recovering => crate::line!("screen.foundry_settlements.poison_recovering", "recovering"),
        }
    }
}

/// The stage `now`, None once the 24000 ticks are over.
pub fn stage(p: &Poison, now: u64) -> Option<PStage> {
    let t = now.checked_sub(p.start)?;
    Some(match t {
        0..MAJOR_FROM => PStage::Initial,
        MAJOR_FROM..RECOVER_FROM => PStage::Major,
        RECOVER_FROM..DURATION => PStage::Recovering,
        _ => return None,
    })
}

/// What a stage does to the body (multipliers; pain is added).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoisonMods {
    pub pain: f32,
    pub consciousness: f32,
    pub moving: f32,
    pub manipulation: f32,
    pub filtration: f32,
    pub eating: f32,
}

impl PoisonMods {
    pub const NONE: PoisonMods = PoisonMods { pain: 0.0, consciousness: 1.0, moving: 1.0, manipulation: 1.0, filtration: 1.0, eating: 1.0 };
}

pub fn mods(s: PStage) -> PoisonMods {
    match s {
        PStage::Initial => PoisonMods { pain: 0.20, consciousness: 0.6, moving: 0.8, manipulation: 0.9, filtration: 0.95, eating: 0.5 },
        PStage::Major => PoisonMods { pain: 0.40, consciousness: 0.5, moving: 0.5, manipulation: 0.8, filtration: 0.85, eating: 0.3 },
        PStage::Recovering => PoisonMods { pain: 0.20, consciousness: 0.6, moving: 0.8, manipulation: 0.9, filtration: 0.95, eating: 0.5 },
    }
}

/// Mean ticks between vomits (0.3 / 0.2 / 0.4 days).
pub fn vomit_mean(s: PStage) -> f32 {
    match s {
        PStage::Initial => 7_200.0,
        PStage::Major => 4_800.0,
        PStage::Recovering => 9_600.0,
    }
}

/// Roll 1: the kitchen. `cleanliness` is the room's; None = outdoors. The colony sim's curve with the sign that
/// makes its two statements agree: nothing at -2 or cleaner, 5 % at -5 and dirtier.
pub fn p_kitchen(cleanliness: Option<f32>) -> f32 {
    match cleanliness {
        None => P_OUTDOORS,
        Some(c) => P_FILTHY * ((KITCHEN_SAFE - c) / KITCHEN_SPAN).clamp(0.0, 1.0),
    }
}

/// Roll 2: the cook (Foundry level 1..10 maps to the wiki's skill 0..18).
pub fn p_cook(level: u32) -> f32 {
    let s = (level.saturating_sub(1) * 2).min(20);
    match s {
        0 => 0.05,
        1 => 0.04,
        2 => 0.03,
        3 => 0.02,
        4 => 0.015,
        5 => 0.01,
        6 => 0.005,
        7 => 0.0025,
        8 => 0.0015,
        _ => 0.001,
    }
}

/// Whether a cooked batch is poisoned: roll 1 (kitchen); only if it fails, roll 2 (cook).
pub fn roll_batch(rng: &mut Rng, cleanliness: Option<f32>, level: u32) -> bool {
    rng.chance(p_kitchen(cleanliness)) || rng.chance(p_cook(level))
}

/// Chance a raw food poisons the eater (plants 0, speccer choice).
pub fn p_raw(item: &str) -> f32 {
    let jelly = super::infest::jelly::raw_poison_chance(item);
    if jelly > 0.0 {
        return jelly;
    }
    match super::short(item) {
        "beef" | "porkchop" | "chicken" | "mutton" | "rabbit" | "cod" | "salmon" | "tropical_fish" | "pufferfish" | "egg" => P_RAW,
        _ => 0.0,
    }
}

/// Whether a vomit happens within `ticks` (exponential with the stage's mean).
pub fn vomit_due(rng: &mut Rng, s: PStage, ticks: u32) -> bool {
    rng.chance(1.0 - (-(ticks as f32) / vomit_mean(s)).exp())
}

impl Camp {
    /// The multipliers of a colonist's poisoning now (none when healthy).
    pub fn poison_mods(&self, id: ColonistId, now: u64) -> PoisonMods {
        self.colonists.iter().find(|c| c.id == id).and_then(|c| c.poison.as_ref()).and_then(|p| stage(p, now)).map_or(PoisonMods::NONE, mods)
    }

    /// The kitchen's cleanliness at a cooking station (None: outdoors).
    pub(crate) fn kitchen_cleanliness(&self, station: Pos) -> Option<f32> {
        let near = [station, [station[0], station[1] + 1, station[2]]];
        near.iter().find_map(|p| self.rt.rooms.room_at(*p)).map(|r| r.stats.cleanliness)
    }

    /// Makes the colonist sick (a poisoned meal eaten).
    pub(crate) fn poison_colonist(&mut self, i: usize, now: u64) {
        let c = &mut self.colonists[i];
        if c.poison.is_none_or(|p| stage(&p, now).is_none()) {
            c.poison = Some(Poison { start: now });
        }
        let traits = c.traits.clone();
        c.thoughts.add(&POISONED, now, &traits);
    }

    /// A cook unloading a station takes `k` meals: the batch roll (kitchen, then skill); poisoned
    /// batches return `k` bad items, else 0. Only a CookUnload task taking a cookable output rolls.
    pub(crate) fn cook_batch_bad(&mut self, i: usize, from: Pos, item: &str, k: u32) -> u32 {
        use super::jobs::JobKey;
        let unloading = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Job(JobKey::CookUnload { station })) if *station == from);
        if !unloading || !super::perish::is_food(item) {
            return 0;
        }
        let clean = self.kitchen_cleanliness(from);
        let level = self.colonists[i].skill(super::Work::Cook).max(1);
        if roll_batch(&mut self.colonists[i].body_rng, clean, level) { k } else { 0 }
    }

    /// The colonist ate `item` out of its hands: the oldest lot's poisoned share (or a raw food's own
    /// chance) sickens it.
    pub(crate) fn ate(&mut self, i: usize, item: &str, now: u64) {
        self.ate_from(i, i, item, now);
    }

    /// Colonist `i` ate `item` out of `holder`'s hands (a patient fed in bed).
    pub(crate) fn ate_from(&mut self, holder: usize, i: usize, item: &str, now: u64) {
        let id = self.colonists[holder].id;
        let mut lots = self.carried_lots(id, item, 1, now);
        let meal = super::perish::eat_lot(&mut lots, &mut self.colonists[i].body_rng);
        let sick = meal.is_some_and(|m| m.poisoned) || self.colonists[i].body_rng.chance(p_raw(item));
        if sick {
            self.poison_colonist(i, now);
            self.colonists[i].meal_log.fell_sick(item, now);
        }
        if self.rt.rules.food_rebalance && super::food::gives_raw_mood_penalty(item) {
            let c = &mut self.colonists[i];
            c.thoughts.add(&super::food::ATE_RAW_FOOD, now, &c.traits);
        }
        self.remember_meal(i, item, now);
    }

    /// Work speed multiplier of the colonist's poisoning (manipulation x consciousness).
    pub(crate) fn poison_work(&self, i: usize, now: u64) -> f32 {
        let m = self.poison_mods(self.colonists[i].id, now);
        m.manipulation * m.consciousness
    }

    /// Every ledger pass: ends finished poisonings and rolls the vomits.
    pub(crate) fn poison_pass(&mut self, w: &mut dyn World, now: u64) {
        for id in std::mem::take(&mut self.rt.force_poison) {
            if let Some(i) = self.index(id) {
                self.colonists[i].poison = None;
                self.poison_colonist(i, now);
            }
        }
        for i in 0..self.colonists.len() {
            let Some(p) = self.colonists[i].poison else { continue };
            let Some(s) = stage(&p, now) else {
                self.colonists[i].poison = None;
                continue;
            };
            let c = &mut self.colonists[i];
            if vomit_due(&mut c.body_rng, s, super::perish::PASS as u32) {
                c.hunger = (c.hunger - VOMIT_HUNGER).max(0.0);
                if let Some(v) = w.colonist_pos(c.id) {
                    self.rt.vomits.push([v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32]);
                }
            }
        }
        // FILTH-FL2: a bad infection turns the stomach about once a day.
        let infected = 1.0 - (-(super::perish::PASS as f32) / super::perish::DAY).exp();
        for i in 0..self.colonists.len() {
            if self.colonists[i].body.infection_load() < super::filth_sources::INFECTION_VOMIT_AT || !self.filth_roll(infected) {
                continue;
            }
            if let Some(v) = w.colonist_pos(self.colonists[i].id) {
                self.rt.vomits.push(super::filth_sources::feet_cell(v));
            }
        }
        // Each vomit leaves filth (a full floor just skips it).
        for at in std::mem::take(&mut self.rt.vomits) {
            self.add_filth(w, at, super::filth::Kind::Vomit, 2);
        }
    }
}

#[cfg(test)]
#[path = "tests/poison_tests.rs"]
mod tests;
