//! #683: what the colony eats. Colonists remember their last meals; a food the colony forbids is skipped
//! unless somebody starves; tired, sick or raw-fed colonists give the request system its reasons.

use super::camp::{Camp, STARVING};
use super::colonist_requests::run::raise_signal_for;
use super::thoughts::{ThoughtDef, DAY, DEFAULT_MULT};
use super::{ColonistId, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Meals a colonist remembers.
pub const MEALS_KEPT: usize = 8;
/// The same food this many times among the last [`MEALS_KEPT`] meals makes a colonist tired of it.
pub const TIRED_AFTER: usize = 6;
/// Raw foods with a mood penalty this many times among the last six meals.
pub const RAW_AFTER: usize = 4;
/// Prepared meals at most this many among the last six, while the colony has no kitchen.
pub const RAW_MEALS_AT_MOST: usize = 1;
/// Poisonings from one food within [`SICK_WINDOW`] that make colonists want it gone.
pub const SICK_AFTER: usize = 2;
pub const SICK_WINDOW: u64 = 5 * DAY;
/// Poisonings a colonist remembers.
const SICK_KEPT: usize = 4;
/// Ticks between two looks at the colony's meals (about 20 seconds).
pub const LOOK_EVERY: u64 = 400;

/// A forbidden food eaten because somebody was starving.
pub const ATE_FORBIDDEN: ThoughtDef = ThoughtDef {
    key: "ate_forbidden_food",
    lang: "thought.foundry_settlements.ate_forbidden_food",
    en: "Ate a forbidden food",
    raw: -4,
    span: DAY / 2,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// The colony's food policy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diet {
    #[serde(default)]
    pub forbidden: BTreeSet<String>,
}

impl Diet {
    pub fn is_empty(&self) -> bool {
        self.forbidden.is_empty()
    }

    pub fn forbids(&self, item: &str) -> bool {
        self.forbidden.contains(item)
    }

    pub fn forbid(&mut self, item: &str) {
        self.forbidden.insert(item.to_owned());
    }

    pub fn allow(&mut self, item: &str) {
        self.forbidden.remove(item);
    }

    /// Flips the state of `item`; true when it is now forbidden.
    pub fn toggle(&mut self, item: &str) -> bool {
        if !self.forbidden.remove(item) {
            self.forbidden.insert(item.to_owned());
            return true;
        }
        false
    }
}

/// What one colonist remembers of what it ate.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MealLog {
    #[serde(default)]
    pub meals: Vec<String>,
    /// A food that made the colonist sick, and when.
    #[serde(default)]
    pub sick: Vec<(String, u64)>,
}

impl MealLog {
    pub fn is_empty(&self) -> bool {
        self.meals.is_empty() && self.sick.is_empty()
    }

    pub fn ate(&mut self, item: &str) {
        self.meals.push(item.to_owned());
        if self.meals.len() > MEALS_KEPT {
            self.meals.remove(0);
        }
    }

    pub fn fell_sick(&mut self, item: &str, now: u64) {
        self.sick.push((item.to_owned(), now));
        if self.sick.len() > SICK_KEPT {
            self.sick.remove(0);
        }
    }

    fn last(&self, n: usize) -> &[String] {
        &self.meals[self.meals.len().saturating_sub(n)..]
    }

    /// The food that fills almost all of the last meals, if any.
    pub fn tired_of(&self) -> Option<&str> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for m in &self.meals {
            *counts.entry(m).or_default() += 1;
        }
        counts.into_iter().find(|(_, n)| *n >= TIRED_AFTER).map(|(item, _)| item)
    }

    /// The raw food (with a mood penalty) that fills most of the last six meals.
    pub fn raw_fed(&self) -> Option<&str> {
        let last = self.last(6);
        if last.len() < 6 {
            return None;
        }
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for m in last.iter().filter(|m| super::food::gives_raw_mood_penalty(m)) {
            *counts.entry(m).or_default() += 1;
        }
        let total: usize = counts.values().sum();
        if total < RAW_AFTER {
            return None;
        }
        counts.into_iter().max_by_key(|(_, n)| *n).map(|(item, _)| item)
    }

    /// Whether the last six meals had at most [`RAW_MEALS_AT_MOST`] prepared ones.
    pub fn mostly_raw(&self) -> bool {
        let last = self.last(6);
        last.len() >= 6 && last.iter().filter(|m| super::food::is_prepared(m)).count() <= RAW_MEALS_AT_MOST
    }
}

/// The lang key of an item's name, for the second `%s` of a request.
pub fn item_key(item: &str) -> String {
    let (ns, path) = item.split_once(':').unwrap_or(("minecraft", item));
    format!("item.{ns}.{path}")
}

/// Whether a colonist at `hunger` takes `item` now: a forbidden food only when starving.
pub fn takes(camp: &Camp, item: &str, hunger: f32) -> bool {
    !camp.diet.forbids(item) || hunger < STARVING
}

impl Camp {
    /// The colonist ate `item`: the meal is remembered, and a forbidden one costs mood.
    pub(crate) fn remember_meal(&mut self, i: usize, item: &str, now: u64) {
        let forbidden = self.diet.forbids(item);
        let c = &mut self.colonists[i];
        c.meal_log.ate(item);
        if forbidden {
            c.thoughts.add(&ATE_FORBIDDEN, now, &c.traits);
        }
    }

    /// Any colony food a colonist would eat now other than `item` (and not forbidden).
    pub(crate) fn other_food(&self, w: &dyn World, item: &str) -> bool {
        self.food_supply_containers(w).into_iter().any(|p| {
            w.container(p).unwrap_or_default().keys().any(|k| k != item && super::nutrition(k).is_some() && !self.diet.forbids(k) && self.available(w, p, k) > 0)
        })
    }

    /// Every [`LOOK_EVERY`] ticks: raises the reason signals the food requests wait for.
    pub(crate) fn plan_diet(&mut self, w: &dyn World, now: u64) {
        if now < self.rt.diet_next {
            return;
        }
        self.rt.diet_next = now + LOOK_EVERY;
        let mut tired: Option<(ColonistId, String)> = None;
        let mut raw: Option<(ColonistId, String)> = None;
        let mut raw_meals = None;
        for c in self.colonists.iter().filter(|c| c.prisoner.is_none() && c.child_until.is_none()) {
            if let Some(item) = c.meal_log.tired_of().filter(|i| !self.diet.forbids(i)) {
                tired.get_or_insert((c.id, item.to_owned()));
            }
            if let Some(item) = c.meal_log.raw_fed().filter(|i| !self.diet.forbids(i)) {
                raw.get_or_insert((c.id, item.to_owned()));
            }
            if c.meal_log.mostly_raw() {
                raw_meals.get_or_insert(c.id);
            }
        }
        let sick = self.sick_food(now);
        for (name, found) in [("food_tired", tired), ("food_raw", raw), ("food_sick", sick)] {
            let Some((who, item)) = found else { continue };
            let signal = if self.other_food(w, &item) { name } else { "food_source" };
            raise_signal_for(self, signal, Some(who), &item_key(&item), &item, now);
        }
        if let Some(who) = raw_meals {
            raise_signal_for(self, "raw_meals", Some(who), "", "", now);
        }
    }

    /// A food that sickened colonists at least [`SICK_AFTER`] times lately, and one of the sick.
    fn sick_food(&self, now: u64) -> Option<(ColonistId, String)> {
        let mut counts: BTreeMap<&str, (usize, ColonistId)> = BTreeMap::new();
        for c in &self.colonists {
            for (item, at) in c.meal_log.sick.iter().filter(|(_, at)| now.saturating_sub(*at) <= SICK_WINDOW) {
                let e = counts.entry(item).or_insert((0, c.id));
                e.0 += 1;
            }
        }
        counts.into_iter().find(|(item, (n, _))| *n >= SICK_AFTER && !self.diet.forbids(item)).map(|(item, (_, who))| (who, item.to_owned()))
    }
}
