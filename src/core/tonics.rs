//! DRUGS1 (#899): the drinks, smokes and draughts colonists take, what a dose does and how they come by one.
//!
//! A colonist takes a dose in the settlement's staggered social pass, out of its own pack; an errand fetches what
//! the pack lacks. Tolerance, dependence and overdose are in [`super::tonic_dependence`], who may take what in
//! [`super::tonic_policy`], the brewing of ale in [`super::tonic_casks`].

use super::camp::{Camp, Colonist, FULL, SOCIAL_EVERY, Task, TaskKind, block_of};
use super::jobs::{Action, REACH2};
use super::mind::{BreakKind, Cause, Tier, unit};
use super::people::Trait;
use super::recreation::roll;
use super::timing::MC_DAY;
use super::tonic_dependence::{self as dependence, Change, Habit, Overdose};
use super::tonic_policy::Look;
use super::{ColonistId, Counts, Face, Line, Vec3, World, dist2};
use crate::line;
use serde::{Deserialize, Serialize};

pub const HEARTH_MASH: &str = "foundry_settlements:hearth_mash";
pub const BRIMLEAF: &str = "foundry_settlements:brimleaf";
pub const CALMING_HERB: &str = "foundry_settlements:calming_herb";
/// The benefit a fully tolerant colonist no longer gets.
const TOLERANCE_LOSS: f32 = 0.6;
/// Ticks between two doses of a binge.
const BINGE_EVERY: u64 = 3_000;
/// Mean days between two unprovoked binges of a craver and of a curious colonist.
const CRAVER_DAYS: f32 = 20.0;
const CURIOUS_DAYS: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tonic {
    HearthAle,
    BrimleafTea,
    HazeRoll,
    Sunpetal,
    GlimmerDust,
    SparkTonic,
    VigorDraught,
    Feverbane,
    EverflameElixir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Taken for fun, harmless at its safe interval.
    Social,
    /// Never without risk.
    Hard,
    /// The only class children may take.
    Medical,
}

pub struct Def {
    pub item: &'static str,
    pub class: Class,
    pub ticks: u64,
    pub mood: i32,
    pub work: f32,
    pub step: f32,
    pub aim: f32,
    /// The share of pain it takes away.
    pub numb: f32,
    /// Rest and recreation gained at once.
    pub rest: f32,
    pub fun: f32,
    /// Ticks after which another dose carries no risk of dependence; `None`: never.
    pub safe: Option<u64>,
    pub dependence: f32,
    pub overdose: f32,
    pub tolerance: f32,
    /// Ticks a dependent colonist gets by on one dose.
    pub need: u64,
}

const PLAIN: Def = Def {
    item: "",
    class: Class::Social,
    ticks: 8_000,
    mood: 0,
    work: 1.0,
    step: 1.0,
    aim: 1.0,
    numb: 0.0,
    rest: 0.0,
    fun: 0.0,
    safe: None,
    dependence: 0.0,
    overdose: 0.0,
    tolerance: 0.0,
    need: MC_DAY,
};

static DEFS: [Def; 9] = [
    Def { item: "foundry_settlements:hearth_ale", ticks: 6_000, mood: 10, work: 0.95, step: 0.97, aim: 0.9, fun: 15.0, safe: Some(MC_DAY / 2), dependence: 0.01, tolerance: 0.07, ..PLAIN },
    Def { item: "foundry_settlements:brimleaf_tea", mood: 12, work: 1.05, rest: 10.0, fun: 10.0, safe: Some(MC_DAY / 2), dependence: 0.01, tolerance: 0.07, ..PLAIN },
    Def { item: "foundry_settlements:haze_roll", mood: 26, work: 0.75, step: 0.85, aim: 0.85, fun: 25.0, safe: Some(MC_DAY), dependence: 0.02, tolerance: 0.1, ..PLAIN },
    Def { item: "foundry_settlements:sunpetal", ticks: 12_000, mood: 32, fun: 40.0, safe: Some(MC_DAY), dependence: 0.02, tolerance: 0.1, ..PLAIN },
    Def { item: "foundry_settlements:glimmer_dust", class: Class::Hard, mood: 40, work: 1.1, fun: 40.0, dependence: 0.08, overdose: 0.03, tolerance: 0.1, ..PLAIN },
    Def { item: "foundry_settlements:spark_tonic", class: Class::Hard, ticks: 6_000, work: 1.5, rest: FULL, dependence: 0.05, overdose: 0.02, tolerance: 0.1, ..PLAIN },
    Def { item: "foundry_settlements:vigor_draught", class: Class::Hard, step: 1.2, aim: 1.15, numb: 0.9, rest: 20.0, dependence: 0.05, overdose: 0.02, tolerance: 0.1, ..PLAIN },
    Def { item: "foundry_settlements:feverbane", class: Class::Medical, ticks: 2 * MC_DAY, safe: Some(0), ..PLAIN },
    Def { item: "foundry_settlements:everflame_elixir", class: Class::Hard, ticks: dependence::EVERFLAME_NEED, mood: 10, work: 1.15, step: 1.15, aim: 1.1, numb: 0.3, dependence: 1.0, need: dependence::EVERFLAME_NEED, ..PLAIN },
];

impl Tonic {
    pub const ALL: [Tonic; 9] = [
        Tonic::HearthAle,
        Tonic::BrimleafTea,
        Tonic::HazeRoll,
        Tonic::Sunpetal,
        Tonic::GlimmerDust,
        Tonic::SparkTonic,
        Tonic::VigorDraught,
        Tonic::Feverbane,
        Tonic::EverflameElixir,
    ];

    pub fn def(self) -> &'static Def {
        &DEFS[self as usize]
    }

    pub fn item(self) -> &'static str {
        self.def().item
    }

    pub fn class(self) -> Class {
        self.def().class
    }

    pub fn of_item(id: &str) -> Option<Tonic> {
        Tonic::ALL.into_iter().find(|t| t.item() == id)
    }

    /// By its item id, with or without the namespace.
    pub fn parse(s: &str) -> Option<Tonic> {
        let s = s.to_ascii_lowercase();
        Tonic::ALL.into_iter().find(|t| t.item() == s || super::short(t.item()) == s)
    }

    /// Whether dependence on it lasts for life and its lack kills.
    pub fn permanent(self) -> bool {
        self == Tonic::EverflameElixir
    }

    pub fn line(self) -> Line {
        match self {
            Tonic::HearthAle => line!("item.foundry_settlements.hearth_ale", "Hearth Ale"),
            Tonic::BrimleafTea => line!("item.foundry_settlements.brimleaf_tea", "Brimleaf Tea"),
            Tonic::HazeRoll => line!("item.foundry_settlements.haze_roll", "Haze Roll"),
            Tonic::Sunpetal => line!("item.foundry_settlements.sunpetal", "Sunpetal"),
            Tonic::GlimmerDust => line!("item.foundry_settlements.glimmer_dust", "Glimmer Dust"),
            Tonic::SparkTonic => line!("item.foundry_settlements.spark_tonic", "Spark Tonic"),
            Tonic::VigorDraught => line!("item.foundry_settlements.vigor_draught", "Vigor Draught"),
            Tonic::Feverbane => line!("item.foundry_settlements.feverbane", "Feverbane"),
            Tonic::EverflameElixir => line!("item.foundry_settlements.everflame_elixir", "Everflame Elixir"),
        }
    }

    pub fn desc_line(self) -> Line {
        match self {
            Tonic::HearthAle => line!("tonic.foundry_settlements.hearth_ale_desc", "Warms the mood; hands and aim are a little less steady. Safe every half day."),
            Tonic::BrimleafTea => line!("tonic.foundry_settlements.brimleaf_tea_desc", "A gentle lift of mood, focus and rest. Safe every half day."),
            Tonic::HazeRoll => line!("tonic.foundry_settlements.haze_roll_desc", "A strong lift of mood, but slow work and slow steps. Safe once a day."),
            Tonic::Sunpetal => line!("tonic.foundry_settlements.sunpetal_desc", "A rare wild flower that brings joy. Safe once a day."),
            Tonic::GlimmerDust => line!("tonic.foundry_settlements.glimmer_dust_desc", "Bliss at a high risk of dependence and overdose."),
            Tonic::SparkTonic => line!("tonic.foundry_settlements.spark_tonic_desc", "Wide awake at once and half again as fast at work. Risks dependence and overdose."),
            Tonic::VigorDraught => line!("tonic.foundry_settlements.vigor_draught_desc", "For a fight: faster, steadier and nearly without pain. Risks dependence and overdose."),
            Tonic::Feverbane => line!("tonic.foundry_settlements.feverbane_desc", "Keeps illness and new wound infections away for two days."),
            Tonic::EverflameElixir => line!("tonic.foundry_settlements.everflame_elixir_desc", "Heals scars and strengthens body and mind. Once taken it is needed for life, every two and a half days, or its taker goes berserk and dies."),
        }
    }
}

/// A dose at work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dose {
    pub kind: Tonic,
    pub until: u64,
}

/// What a colonist took, what it is used to and which policy it follows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TonicState {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub doses: Vec<Dose>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub habits: Vec<Habit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overdose: Option<Overdose>,
    /// A dose a player told it to take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordered: Option<Tonic>,
    /// Its own policy; `None` follows the settlement's default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<u32>,
    /// The last pass that looked at it: the time it spent away does not count against it.
    #[serde(skip_serializing_if = "super::tonic_dependence::is_never")]
    pub seen: u64,
}

/// What all doses and withdrawals make of a colonist together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub work: f32,
    pub step: f32,
    pub aim: f32,
    pub mood: i32,
}

/// Where a part of a tonic's effect on the mood comes from.
pub(super) enum MoodFrom {
    Dose(Tonic),
    Withdrawal(Tonic),
    Overdose,
}

impl Default for Effects {
    fn default() -> Self {
        Effects { work: 1.0, step: 1.0, aim: 1.0, mood: 0 }
    }
}

impl TonicState {
    pub fn is_clear(&self) -> bool {
        *self == TonicState::default()
    }

    pub fn active(&self, kind: Tonic, now: u64) -> bool {
        self.doses.iter().any(|d| d.kind == kind && now < d.until)
    }

    fn strength(&self, kind: Tonic) -> f32 {
        1.0 - TOLERANCE_LOSS * self.habit(kind).map_or(0.0, |h| h.tolerance)
    }

    pub fn effects(&self, now: u64) -> Effects {
        let mut out = Effects::default();
        for d in self.doses.iter().filter(|d| now < d.until) {
            let (def, k) = (d.kind.def(), self.strength(d.kind));
            let eased = |v: f32| if v > 1.0 { 1.0 + (v - 1.0) * k } else { v };
            out.work *= eased(def.work);
            out.step *= eased(def.step);
            out.aim *= eased(def.aim);
        }
        dependence::burden(self, now, &mut out);
        out.mood = self.moods(now).map(|(_, v)| v).sum();
        out
    }

    fn moods(&self, now: u64) -> impl Iterator<Item = (MoodFrom, i32)> + '_ {
        let doses = self.doses.iter().filter(move |d| now < d.until);
        doses.map(move |d| (MoodFrom::Dose(d.kind), (d.kind.def().mood as f32 * self.strength(d.kind)).round() as i32)).chain(dependence::low_moods(self, now))
    }

    /// What doses, withdrawal and an overdose do to the mood, a line each.
    pub fn mood_lines(&self, now: u64) -> Vec<(Line, i32)> {
        let line = |from| match from {
            MoodFrom::Dose(kind) => kind.line(),
            MoodFrom::Withdrawal(kind) => line!("tonic.foundry_settlements.withdrawal", "Withdrawal: %s", kind.line()),
            MoodFrom::Overdose => line!("tonic.foundry_settlements.overdose", "Overdose"),
        };
        self.moods(now).filter(|(_, v)| *v != 0).map(|(from, v)| (line(from), v)).collect()
    }

    /// The share of pain the doses take away.
    pub fn numb(&self, now: u64) -> f32 {
        self.doses.iter().filter(|d| now < d.until).map(|d| d.kind.def().numb * self.strength(d.kind)).fold(0.0, |a: f32, b| a.max((b * 100.0).round() / 100.0))
    }
}

impl Colonist {
    pub fn guarded_from_illness(&self, now: u64) -> bool {
        self.tonics.active(Tonic::Feverbane, now)
    }

    fn abstains(&self) -> bool {
        self.has(Trait::Abstainer)
    }

    /// Whether it would ever take `kind`, whatever the policy says.
    pub fn takes_tonic(&self, kind: Tonic, now: u64) -> bool {
        self.prisoner.is_none() && (kind.class() == Class::Medical || !self.abstains() && !self.is_child(now))
    }

    fn may_binge(&self, now: u64) -> bool {
        let drawn = self.has(Trait::TonicCurious) || self.has(Trait::TonicCraver) || self.tonics.habits.iter().any(|h| h.dependent);
        drawn && self.takes_tonic(Tonic::HearthAle, now)
    }
}

/// Why a player's order to take a dose was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Gone,
    Prisoner,
    Child,
    Abstains,
    NoStock,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::Gone => line!("tonic.foundry_settlements.refused_gone", "That colonist is not here."),
            Refusal::Prisoner => line!("tonic.foundry_settlements.refused_prisoner", "Prisoners take no tonics."),
            Refusal::Child => line!("tonic.foundry_settlements.refused_child", "Children only take medicine."),
            Refusal::Abstains => line!("tonic.foundry_settlements.refused_abstains", "They refuse to touch it."),
            Refusal::NoStock => line!("tonic.foundry_settlements.refused_stock", "There is none in stock."),
        }
    }
}

impl Camp {
    fn tonic_look(&self, i: usize, w: &dyn World, now: u64) -> Look<'_> {
        let c = &self.colonists[i];
        Look {
            child: c.is_child(now),
            abstains: c.abstains(),
            drawn: c.has(Trait::TonicCurious) || c.has(Trait::TonicCraver),
            mood: ((c.mood + 100) / 2).clamp(0, 100) as u8,
            rest: (c.rest / FULL * 100.0).clamp(0.0, 100.0) as u8,
            fun: c.recreation.level,
            working: self.hour_kind(i, w) == super::schedule::HourKind::Work,
            state: &c.tonics,
            now,
        }
    }

    /// Whether colonist `i` would take a dose of `kind` now if it had one.
    pub(crate) fn wants_tonic(&self, i: usize, w: &dyn World, kind: Tonic, now: u64) -> bool {
        let c = &self.colonists[i];
        if !c.takes_tonic(kind, now) || self.colonist_away_on_caravan(i) {
            return false;
        }
        c.tonics.ordered == Some(kind) || self.tonic_policy_of(c).wants(kind, &self.tonic_look(i, w, now)).is_some()
    }

    /// How many of `kind` colonist `i` keeps in its pack.
    fn tonics_carried(&self, i: usize, w: &dyn World, kind: Tonic, now: u64) -> u32 {
        let c = &self.colonists[i];
        if !c.takes_tonic(kind, now) {
            return 0;
        }
        let lifeline = kind.permanent() && c.tonics.habit(kind).is_some_and(|h| h.dependent);
        let carry = u32::from(self.tonic_policy_of(c).rule(kind).carry).max(u32::from(lifeline));
        carry.max(u32::from(self.wants_tonic(i, w, kind, now)))
    }

    /// Takes the doses colonist `i` holds on to out of what it would put away.
    pub(crate) fn keep_tonics(&self, i: usize, w: &dyn World, cargo: &mut Counts) {
        let now = w.time();
        for kind in Tonic::ALL {
            if let Some(n) = cargo.get_mut(kind.item()) {
                *n = n.saturating_sub(self.tonics_carried(i, w, kind, now));
            }
        }
        cargo.retain(|_, n| *n > 0);
    }

    /// A task that fetches a dose colonist `i` wants or should carry.
    pub(crate) fn plan_tonic(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        if self.rt.tonic_stock.is_empty() {
            return None;
        }
        let wanted: Vec<(Tonic, u32)> = self.rt.tonic_stock.iter().map(|k| (*k, self.tonics_carried(i, w, *k, now))).filter(|(_, n)| *n > 0).collect();
        wanted.into_iter().find_map(|(kind, keep)| self.fetch_tonic(i, w, kind, keep, now))
    }

    /// A task that fetches what colonist `i`'s pack lacks of `keep` doses of `kind`.
    fn fetch_tonic(&mut self, i: usize, w: &dyn World, kind: Tonic, keep: u32, now: u64) -> Option<Task> {
        let id = self.colonists[i].id;
        let lacks = keep.saturating_sub(w.cargo(id).get(kind.item()).copied().unwrap_or(0));
        if lacks == 0 || w.cargo_free_slots(id) == 0 {
            return None;
        }
        let here = w.colonist_pos(id).map(block_of)?;
        let from = self.supply_containers(w);
        let (src, item, _) = self.source_ranked_in(w, from, here, |_, k| (k == kind.item()).then_some(0))?;
        let count = self.available(w, src, &item).min(lacks);
        let stage = self.supply_take_stage(w, src, item.clone(), count);
        self.reserve(src, &item, count);
        let task = Task::new(TaskKind::Gear, vec![stage], vec![(src, item, count)], now);
        super::infest::hive_free(self, i, task)
    }

    /// How long colonist `i`, dependent on the elixir, has gone without; 0 for anyone else.
    fn elixir_gap(&self, i: usize, now: u64) -> u64 {
        self.colonists[i].tonics.habit(Tonic::EverflameElixir).filter(|h| h.dependent).map_or(0, |h| now.saturating_sub(h.last))
    }

    fn fetches_elixir(&self, i: usize) -> bool {
        let item = Tonic::EverflameElixir.item();
        self.colonists[i].task.iter().flat_map(|t| &t.stages).any(|s| matches!(&s.action, Action::Take { item: k, .. } if k == item))
    }

    /// Whether colonist `i` fetches the elixir it goes mad or dies without.
    pub(crate) fn fetches_last_elixir(&self, i: usize, now: u64) -> bool {
        self.fetches_elixir(i) && self.elixir_gap(i, now) >= dependence::EVERFLAME_BERSERK
    }

    /// Whether colonist `i` has the elixir or is on its way to one; drops whatever it does, a break too, to fetch it.
    fn reach_elixir(&mut self, i: usize, w: &mut dyn World, now: u64) -> bool {
        let id = self.colonists[i].id;
        let item = Tonic::EverflameElixir.item();
        if self.fetches_elixir(i) || w.cargo(id).contains_key(item) {
            return true;
        }
        if self.rt.downed.contains(&id) || self.off_board(i) {
            return false;
        }
        self.rt.acting = Some(id);
        let task = self.fetch_tonic(i, w, Tonic::EverflameElixir, 1, now);
        self.rt.acting = None;
        let Some(task) = task else { return false };
        self.end_break(i, w, now);
        super::defence::wake(self, i, w);
        self.abort(i);
        w.stop(id);
        self.colonists[i].task = Some(task);
        self.colonists[i].status = line!("status.foundry_settlements.fetching_tonic", "Fetching a tonic");
        true
    }

    /// Whether nobody can bring colonist `i` a dose: on the road, in a cell or out of the loaded world.
    fn tonics_wait(&self, i: usize, w: &dyn World) -> bool {
        let c = &self.colonists[i];
        self.colonist_away_on_caravan(i) || self.caravan_leader(i).is_some() || self.colonist_away_on_pvp(i) || c.prisoner.is_some() || w.colonist_pos(c.id).is_none()
    }

    /// Part of the social pass: what the doses do, who takes one, and the ale in the barrels.
    pub(crate) fn tonic_pass(&mut self, w: &mut dyn World, now: u64) {
        self.cask_pass(w, now);
        self.count_tonics(w);
        let mut lost: Vec<ColonistId> = Vec::new();
        for i in 0..self.colonists.len() {
            if self.tonics_wait(i, w) {
                self.colonists[i].tonics.hold(now);
                self.sync_tonics(i, w, now);
                continue;
            }
            self.tonic_upkeep(i, w, now);
            let gap = self.elixir_gap(i, now);
            let took = self.take_wanted(i, w, now);
            if !took && gap >= dependence::EVERFLAME_DEATH {
                lost.push(self.colonists[i].id);
                continue;
            }
            let desperate = !took && gap >= dependence::EVERFLAME_BERSERK;
            if !took && !(desperate && self.reach_elixir(i, w, now)) && self.colonists[i].mind.active.is_none() {
                if !desperate {
                    self.roll_binge(i, w, now);
                } else if !self.rt.downed.contains(&self.colonists[i].id) {
                    self.start_break(i, w, BreakKind::Berserk, Tier::Extreme, None, Cause::Tonics, now);
                }
            }
            self.sync_tonics(i, w, now);
        }
        for id in lost {
            let Some(name) = self.index(id).map(|i| self.colonists[i].name.clone()) else { continue };
            self.kill_with(id, line!("message.foundry_settlements.death_everflame", "%s died for want of the Everflame Elixir.", name), "everflame", w);
        }
    }

    fn count_tonics(&mut self, w: &dyn World) {
        let mut found: Vec<Tonic> = Vec::new();
        for p in self.supply_containers(w) {
            found.extend(self.contents(w, p).unwrap_or_default().keys().filter_map(|k| Tonic::of_item(k)));
        }
        found.sort_unstable();
        found.dedup();
        self.rt.tonic_stock = found;
    }

    fn tonic_upkeep(&mut self, i: usize, w: &dyn World, now: u64) {
        let c = &mut self.colonists[i];
        let held = w.cargo(c.id);
        if c.tonics.ordered.is_some_and(|k| !self.rt.tonic_stock.contains(&k) && !held.contains_key(k.item())) {
            c.tonics.ordered = None;
        }
        let name = c.name.clone();
        for change in c.tonics.upkeep(SOCIAL_EVERY, now, c.uuid as u64) {
            self.rt.jail.notes.push(match change {
                Change::Withdrawal(kind) => line!("message.foundry_settlements.tonic_withdrawal", "%s is suffering from withdrawal: %s.", name.clone(), kind.line()),
                Change::Recovered(kind) => line!("message.foundry_settlements.tonic_recovered", "%s is no longer dependent on %s.", name.clone(), kind.line()),
            });
        }
    }

    /// Colonist `i` takes the first dose it wants from its pack. Asleep or in a break it only takes what
    /// keeps it alive.
    fn take_wanted(&mut self, i: usize, w: &mut dyn World, now: u64) -> bool {
        let dazed = self.colonists[i].asleep || self.colonists[i].mind.active.is_some();
        let ordered = self.colonists[i].tonics.ordered;
        let wanted: Vec<Tonic> = ordered.into_iter().chain(Tonic::ALL).filter(|k| (!dazed || k.permanent()) && self.wants_tonic(i, w, *k, now)).collect();
        if wanted.is_empty() {
            return false;
        }
        let cargo = w.cargo(self.colonists[i].id);
        wanted.into_iter().find(|k| cargo.contains_key(k.item())).is_some_and(|k| self.take_tonic(i, w, k, now))
    }

    /// Colonist `i` takes a dose of `kind` out of its pack.
    pub(crate) fn take_tonic(&mut self, i: usize, w: &mut dyn World, kind: Tonic, now: u64) -> bool {
        if w.consume(self.colonists[i].id, kind.item()).is_err() {
            return false;
        }
        let def = kind.def();
        let c = &mut self.colonists[i];
        let rolls = [c.body_rng.f32(), c.body_rng.f32(), c.body_rng.f32()];
        let taken = c.tonics.dose(kind, dependence::proneness(&c.traits), rolls, now);
        if c.tonics.ordered == Some(kind) {
            c.tonics.ordered = None;
        }
        c.rest = (c.rest + def.rest).min(FULL);
        c.recreation.gain(def.fun);
        if kind.permanent() {
            c.body.heal_worst_scar();
        }
        let name = c.name.clone();
        if taken.dependent {
            self.rt.jail.notes.push(line!("message.foundry_settlements.tonic_dependent", "%s has become dependent on %s.", name.clone(), kind.line()));
        }
        if let Some(severe) = taken.overdose {
            self.rt.jail.notes.push(if severe {
                line!("message.foundry_settlements.tonic_collapse", "%s took too much %s and collapsed.", name, kind.line())
            } else {
                line!("message.foundry_settlements.tonic_overdose", "%s took too much %s and feels sick.", name, kind.line())
            });
        }
        self.sync_tonics(i, w, now);
        true
    }

    /// Carries pain relief and stupor over to the body, which decides who is down.
    fn sync_tonics(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let c = &mut self.colonists[i];
        let (numb, stupor) = (c.tonics.numb(now), c.tonics.stupor(now));
        if (c.body.numb, c.body.stupor) != (numb, stupor) {
            (c.body.numb, c.body.stupor) = (numb, stupor);
            self.sync_body(i, w, now);
        }
    }

    pub(crate) fn tonics_tempt(&self, i: usize, now: u64) -> bool {
        self.rt.tonic_stock.iter().any(|k| k.class() != Class::Medical && !k.permanent()) && self.colonists[i].may_binge(now)
    }

    fn roll_binge(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let c = &self.colonists[i];
        let days = if c.has(Trait::TonicCraver) {
            CRAVER_DAYS
        } else if c.has(Trait::TonicCurious) {
            CURIOUS_DAYS
        } else {
            return;
        };
        if c.asleep || c.sick || c.drafted || self.rt.downed.contains(&c.id) || w.colonist_pos(c.id).is_none() || !self.tonics_tempt(i, now) {
            return;
        }
        let odds = 1.0 - (-(SOCIAL_EVERY as f32) / (days * MC_DAY as f32)).exp();
        if unit(roll(self.seed() ^ now) ^ c.uuid as u64 ^ 0x70_41C) < odds {
            self.start_break(i, w, BreakKind::TonicBinge, Tier::Major, None, Cause::Tonics, now);
        }
    }

    /// One act of a binge: takes whatever lifts the mood, from the pack or the nearest store, policy or not.
    pub(crate) fn tonic_binge(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let c = &self.colonists[i];
        if !c.takes_tonic(Tonic::HearthAle, now) || c.tonics.habits.iter().any(|h| now.saturating_sub(h.last) < BINGE_EVERY) {
            return;
        }
        let id = c.id;
        let tempting = |k: &str| Tonic::of_item(k).filter(|t| t.class() != Class::Medical && !t.permanent());
        if let Some(kind) = w.cargo(id).keys().find_map(|k| tempting(k)) {
            self.take_tonic(i, w, kind, now);
            return;
        }
        let from = self.supply_containers(w);
        let Some((p, item, _)) = self.source_ranked_in(w, from, block_of(pos), |_, k| tempting(k).map(|_| 0)) else { return };
        if dist2(pos, p) > REACH2 {
            super::infest::civil_walk(self, i, w, p, 0.7);
        } else {
            let _ = if self.is_terminal(p) { self.take_network(w, id, p, &item, 1) } else { w.take(id, p, Face::Up, &item, 1) };
        }
    }

    /// A player tells a colonist to take a dose, whatever its policy says.
    pub fn order_tonic(&mut self, id: ColonistId, kind: Tonic, now: u64) -> Result<(), Refusal> {
        let i = self.index(id).ok_or(Refusal::Gone)?;
        let c = &self.colonists[i];
        if c.prisoner.is_some() {
            return Err(Refusal::Prisoner);
        }
        if !c.takes_tonic(kind, now) {
            return Err(if c.is_child(now) { Refusal::Child } else { Refusal::Abstains });
        }
        if !self.rt.tonic_stock.contains(&kind) {
            return Err(Refusal::NoStock);
        }
        self.colonists[i].tonics.ordered = Some(kind);
        Ok(())
    }
}
