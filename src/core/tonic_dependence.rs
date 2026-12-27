//! DRUGS2 (#900): tolerance, dependence, withdrawal and overdose.
//!
//! Every length is told in Minecraft days and saved as a stamp or a count of lived ticks; [`super::timing`] moves the
//! stamps while the settlement stands still. A slept night helps the body recover and never makes the need worse.

use super::people::Trait;
use super::recreation::roll;
use super::timing::{MC_DAY, Shift, WAKE_LEAD, WITHDRAWAL};
use super::tonics::{Class, Dose, Effects, MoodFrom, Tonic, TonicState};
use super::camp::SOCIAL_EVERY;
use serde::{Deserialize, Serialize};

/// Tolerance lost in a day.
const TOLERANCE_PER_DAY: f32 = 0.15;
/// Below this tolerance a dose at its safe interval never causes dependence.
pub const SAFE_TOLERANCE: f32 = 0.3;
/// A habit is remembered this long after the last dose, for "every N days" rules.
const REMEMBER: u64 = 10 * MC_DAY;
/// Consciousness lost to an overdose; a severe one brings a healthy colonist down.
const SICK: f32 = 0.25;
const COLLAPSE: f32 = 0.8;
const SICK_FOR: u64 = 6_000;
const COLLAPSE_FOR: u64 = 9_000;
/// What each hard dose still at work adds to the chance of an overdose.
const MIXED: f32 = 0.25;

pub const EVERFLAME_NEED: u64 = MC_DAY * 5 / 2;
pub const EVERFLAME_BERSERK: u64 = MC_DAY * 3;
pub const EVERFLAME_DEATH: u64 = MC_DAY * 4;

pub fn is_never(t: &u64) -> bool {
    *t == 0
}

/// What a colonist's body has got used to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub kind: Tonic,
    /// 0..=1.
    #[serde(default)]
    pub tolerance: f32,
    /// The last dose.
    pub last: u64,
    #[serde(default)]
    pub dependent: bool,
    /// Ticks of withdrawal lived through.
    #[serde(default)]
    pub clean: u64,
}

impl Habit {
    pub fn withdrawn(&self, now: u64) -> bool {
        self.dependent && now.saturating_sub(self.last) > self.kind.def().need
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overdose {
    pub until: u64,
    pub severe: bool,
}

/// What a dose did beside its effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub dependent: bool,
    /// An overdose, and whether it is a severe one.
    pub overdose: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Withdrawal(Tonic),
    Recovered(Tonic),
}

/// How much more easily a colonist becomes dependent.
pub fn proneness(traits: &[Trait]) -> f32 {
    if traits.contains(&Trait::TonicCraver) {
        2.0
    } else if traits.contains(&Trait::TonicCurious) {
        1.3
    } else {
        1.0
    }
}

/// How long the withdrawal from `kind` lasts for the colonist behind `seed`.
pub fn recovery(kind: Tonic, seed: u64) -> u64 {
    WITHDRAWAL.at(roll(seed ^ kind as u64))
}

pub(super) fn low_moods(state: &TonicState, now: u64) -> impl Iterator<Item = (MoodFrom, i32)> + '_ {
    let withdrawn = state.habits.iter().filter(move |h| h.withdrawn(now));
    let sick = state.overdose.filter(|o| now < o.until).map(|_| (MoodFrom::Overdose, -10));
    withdrawn.map(|h| (MoodFrom::Withdrawal(h.kind), if h.kind.class() == Class::Hard { -35 } else { -20 })).chain(sick)
}

/// Adds what withdrawal and an overdose cost at work and on foot.
pub(super) fn burden(state: &TonicState, now: u64, out: &mut Effects) {
    for h in state.habits.iter().filter(|h| h.withdrawn(now)) {
        let (work, step) = if h.kind.class() == Class::Hard { (0.7, 0.85) } else { (0.85, 0.95) };
        out.work *= work;
        out.step *= step;
    }
    if state.overdose.is_some_and(|o| now < o.until) {
        out.work *= 0.5;
        out.step *= 0.6;
        out.aim *= 0.6;
    }
}

impl TonicState {
    pub fn habit(&self, kind: Tonic) -> Option<&Habit> {
        self.habits.iter().find(|h| h.kind == kind)
    }

    /// Ticks since the last dose of `kind`; `None` when it never took one it remembers.
    pub fn since(&self, kind: Tonic, now: u64) -> Option<u64> {
        self.habit(kind).map(|h| now.saturating_sub(h.last))
    }

    /// The consciousness an overdose costs now.
    pub fn stupor(&self, now: u64) -> f32 {
        self.overdose.filter(|o| now < o.until).map_or(0.0, |o| if o.severe { COLLAPSE } else { SICK })
    }

    /// Takes a dose. `rolls` (0..1) decide dependence, overdose and how bad that is.
    pub fn dose(&mut self, kind: Tonic, proneness: f32, rolls: [f32; 3], now: u64) -> Taken {
        let def = kind.def();
        let mut taken = Taken::default();
        let mixed = self.doses.iter().filter(|d| now < d.until && d.kind.class() == Class::Hard && !d.kind.permanent()).count() as f32;
        if def.overdose > 0.0 && rolls[1] < def.overdose + MIXED * mixed {
            let severe = rolls[2] < 0.3 || self.overdose.is_some_and(|o| now < o.until);
            self.overdose = Some(Overdose { until: now + if severe { COLLAPSE_FOR } else { SICK_FOR }, severe });
            taken.overdose = Some(severe);
        }
        let known = self.habits.iter().position(|h| h.kind == kind).unwrap_or_else(|| {
            self.habits.push(Habit { kind, tolerance: 0.0, last: 0, dependent: false, clean: 0 });
            self.habits.len() - 1
        });
        let h = &mut self.habits[known];
        let safe = h.tolerance < SAFE_TOLERANCE && def.safe.is_some_and(|gap| h.last == 0 || now.saturating_sub(h.last) >= gap);
        if !h.dependent && !safe && rolls[0] < def.dependence * (1.0 + 4.0 * h.tolerance) * proneness {
            h.dependent = true;
            taken.dependent = true;
        }
        h.tolerance = (h.tolerance + def.tolerance).min(1.0);
        h.last = now;
        h.clean = 0;
        self.doses.retain(|d| d.kind != kind && now < d.until);
        self.doses.push(Dose { kind, until: now + def.ticks });
        self.seen = now;
        taken
    }

    /// `ticks` pass: doses wear off, tolerance fades, withdrawal is lived through.
    pub fn upkeep(&mut self, ticks: u64, now: u64, seed: u64) -> Vec<Change> {
        let mut changes = Vec::new();
        if self.habits.is_empty() && self.doses.is_empty() && self.overdose.is_none() {
            self.seen = 0;
            return changes;
        }
        let away = now.saturating_sub(self.seen);
        if self.seen != 0 && away > 3 * SOCIAL_EVERY {
            self.shift(&Shift(away));
        }
        self.seen = now;
        self.doses.retain(|d| now < d.until);
        self.overdose = self.overdose.filter(|o| now < o.until);
        for h in &mut self.habits {
            h.fade(ticks);
            if !h.withdrawn(now) {
                continue;
            }
            if h.clean == 0 {
                changes.push(Change::Withdrawal(h.kind));
            }
            h.clean += ticks;
            if !h.kind.permanent() && h.clean >= recovery(h.kind, seed) {
                (h.dependent, h.clean) = (false, 0);
                changes.push(Change::Recovered(h.kind));
            }
        }
        self.habits.retain(|h| h.dependent || h.tolerance > 0.0 || now.saturating_sub(h.last) < REMEMBER);
        changes
    }

    /// Where nobody can bring it a dose the need waits; doses and an overdose still run out.
    pub(super) fn hold(&mut self, now: u64) {
        if self.habits.is_empty() {
            return;
        }
        let waited = Shift(now.saturating_sub(self.seen));
        waited.all(self.habits.iter_mut().map(|h| &mut h.last));
        self.seen = now;
        self.doses.retain(|d| now < d.until);
        self.overdose = self.overdose.filter(|o| now < o.until);
    }

    /// Back from the dead: no time has passed, and the lack that may have killed starts over.
    pub(super) fn renew(&mut self, now: u64) {
        if self.habits.is_empty() {
            return;
        }
        self.shift(&Shift(now.saturating_sub(self.seen)));
        self.seen = now;
        self.habits.iter_mut().filter(|h| h.kind.permanent()).for_each(|h| (h.last, h.clean) = (now, 0));
    }

    pub(super) fn shift(&mut self, s: &Shift) {
        s.all(self.doses.iter_mut().map(|d| &mut d.until));
        s.all(self.habits.iter_mut().map(|h| &mut h.last));
        s.all(self.overdose.iter_mut().map(|o| &mut o.until));
        s.at(&mut self.seen);
    }

    /// A slept night of `skipped` ticks: intervals and recovery go on, but nobody wakes in withdrawal who was not in it.
    /// `held`: the need waits, as in [`TonicState::hold`].
    pub(super) fn slept(&mut self, skipped: u64, now: u64, held: bool, nearer: impl Fn(&mut u64)) {
        self.doses.iter_mut().map(|d| &mut d.until).chain(self.overdose.iter_mut().map(|o| &mut o.until)).for_each(nearer);
        for h in self.habits.iter_mut() {
            if held {
                continue;
            }
            h.fade(skipped);
            if h.kind.permanent() {
                continue;
            }
            if h.withdrawn(now) {
                h.clean += skipped;
            } else {
                let edge = if h.dependent { (now + WAKE_LEAD).saturating_sub(h.kind.def().need).min(h.last) } else { 1 };
                h.last = h.last.saturating_sub(skipped).max(edge);
            }
        }
    }
}

impl Habit {
    fn fade(&mut self, ticks: u64) {
        self.tolerance = (self.tolerance - TOLERANCE_PER_DAY * ticks as f32 / MC_DAY as f32).max(0.0);
    }
}
