//! DIS2 (#904): lasting conditions of a body: passing ones an outbreak brings, and chronic ones that come with age and old injuries.

use super::Line;
use super::World;
use super::backstories::COLONY_CHILD;
use super::body::{Body, Capacities, Kind, State, Wound};
use super::camp::{Camp, Colonist};
use super::recreation::roll;
use super::surgery::PartRef;
use super::timing::MC_DAY;
use super::traders::YEAR_DAYS;
use crate::line;
use serde::{Deserialize, Serialize};

/// `Wound::injury` of condition `n` in `Body::needing_tend` is this plus `n`: it is no part's injury.
const CONDITIONS: usize = usize::MAX - 64;
/// How much of its penalty the best tending takes off a chronic condition.
pub const TEND_RELIEF: f32 = 0.6;
/// The least that all conditions together leave of one capacity.
const LEAST_LEFT: f32 = 0.5;
/// Pain of a passing condition at full severity.
const PAIN: f32 = 0.05;
/// Share of a passing condition that clears in a day, untended and what the best tending adds.
const CLEAR_PER_DAY: (f32, f32) = (0.25, 0.25);
/// Hours a tending holds for a passing condition.
const PASSING_TEND_HOURS: f32 = 24.0;
/// Hours a tending holds for a chronic condition.
pub const CHRONIC_TEND_HOURS: f32 = 72.0;
/// Severity a chronic condition starts at when it appears in the settlement.
const ONSET_SEVERITY: f32 = 0.2;
/// A scarred part wears out this many years sooner, and this many times as often.
const SCAR_YEARS: u32 = 20;
const SCAR_ODDS: f32 = 3.0;
/// The daily chance that badly blocked, untended arteries bring on a heart attack.
const HEART_ATTACK_PER_DAY: f32 = 0.02;
const ADULT: u32 = 18;
/// Newcomers bring what this many days at their age would have given them.
const ARRIVAL_DAYS: f32 = 40.0;
const SICKLY_CHILD: &str = "foundry_settlements:sickly_child";
const SICKLY_ODDS: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionKind {
    GutParasites,
    MuscleCramps,
    NerveNanites,
    SinewNanites,
    Asthma,
    BadBack,
    Cataracts,
    HearingLoss,
    Frail,
    ArteryBlockage,
    Dementia,
}

/// What a condition takes off each capacity at full severity; below 0 it adds.
#[derive(Clone, Copy, Default)]
struct Toll {
    moving: f32,
    manipulation: f32,
    sight: f32,
    hearing: f32,
    breathing: f32,
    pumping: f32,
}

impl ConditionKind {
    pub const ALL: [ConditionKind; 11] = [
        ConditionKind::GutParasites,
        ConditionKind::MuscleCramps,
        ConditionKind::NerveNanites,
        ConditionKind::SinewNanites,
        ConditionKind::Asthma,
        ConditionKind::BadBack,
        ConditionKind::Cataracts,
        ConditionKind::HearingLoss,
        ConditionKind::Frail,
        ConditionKind::ArteryBlockage,
        ConditionKind::Dementia,
    ];

    /// Whether it clears up on its own.
    pub fn passes(self) -> bool {
        matches!(
            self,
            ConditionKind::GutParasites
                | ConditionKind::MuscleCramps
                | ConditionKind::NerveNanites
                | ConditionKind::SinewNanites
        )
    }

    /// Whether a doctor can ease it; the others need a new part, or stay.
    pub fn tendable(self) -> bool {
        self.passes()
            || matches!(
                self,
                ConditionKind::Asthma | ConditionKind::BadBack | ConditionKind::ArteryBlockage
            )
    }

    /// The part it sits in; it goes when that part does.
    pub fn part(self) -> Option<Kind> {
        match self {
            ConditionKind::Asthma => Some(Kind::Lung),
            ConditionKind::BadBack => Some(Kind::Spine),
            ConditionKind::Cataracts => Some(Kind::Eye),
            ConditionKind::HearingLoss => Some(Kind::Ear),
            ConditionKind::ArteryBlockage => Some(Kind::Heart),
            _ => None,
        }
    }

    /// (youngest age, chance a day at that age); none for a passing one.
    fn onset(self) -> Option<(u32, f32)> {
        Some(match self {
            ConditionKind::Asthma => (ADULT, 0.0002),
            ConditionKind::BadBack => (40, 0.002),
            ConditionKind::ArteryBlockage => (45, 0.0015),
            ConditionKind::Cataracts => (50, 0.002),
            ConditionKind::HearingLoss => (50, 0.002),
            ConditionKind::Frail => (55, 0.002),
            ConditionKind::Dementia => (65, 0.0015),
            _ => return None,
        })
    }

    /// Severity a chronic condition gains a day while no tending holds.
    fn wear_per_day(self) -> f32 {
        match self {
            ConditionKind::Asthma => 0.02,
            ConditionKind::ArteryBlockage => 0.015,
            ConditionKind::BadBack | ConditionKind::Cataracts | ConditionKind::HearingLoss => 0.01,
            ConditionKind::Frail | ConditionKind::Dementia => 0.005,
            _ => 0.0,
        }
    }

    fn toll(self) -> Toll {
        let none = Toll::default();
        match self {
            ConditionKind::GutParasites => Toll { moving: 0.1, manipulation: 0.1, ..none },
            ConditionKind::MuscleCramps => Toll { moving: 0.25, manipulation: 0.25, ..none },
            ConditionKind::NerveNanites => Toll { sight: -0.3, hearing: -0.3, manipulation: -0.2, ..none },
            ConditionKind::SinewNanites => Toll { moving: -0.25, manipulation: -0.25, ..none },
            // One lung or eye of two.
            ConditionKind::Asthma => Toll { breathing: 0.25, moving: 0.15, ..none },
            ConditionKind::Cataracts => Toll { sight: 0.3, ..none },
            ConditionKind::HearingLoss => Toll { hearing: 0.3, ..none },
            ConditionKind::BadBack => Toll { moving: 0.35, manipulation: 0.15, ..none },
            ConditionKind::Frail => Toll { moving: 0.3, manipulation: 0.3, ..none },
            ConditionKind::ArteryBlockage => Toll { pumping: 0.3, moving: 0.15, ..none },
            ConditionKind::Dementia => none,
        }
    }

    /// Extra hunger, tiredness and lost learning at full severity.
    fn hunger(self) -> f32 {
        if self == ConditionKind::GutParasites { 0.5 } else { 0.0 }
    }

    fn tiring(self) -> f32 {
        match self {
            ConditionKind::MuscleCramps | ConditionKind::NerveNanites => 0.3,
            ConditionKind::SinewNanites => 0.5,
            _ => 0.0,
        }
    }

    fn learning_loss(self) -> f32 {
        if self == ConditionKind::Dementia { 0.5 } else { 0.0 }
    }

    pub fn line(self) -> Line {
        match self {
            ConditionKind::GutParasites => line!("ui.foundry_settlements.condition_gut_parasites", "Gut parasites"),
            ConditionKind::MuscleCramps => line!("ui.foundry_settlements.condition_muscle_cramps", "Muscle cramps"),
            ConditionKind::NerveNanites => line!("ui.foundry_settlements.condition_nerve_nanites", "Stray nerve nanites"),
            ConditionKind::SinewNanites => line!("ui.foundry_settlements.condition_sinew_nanites", "Stray muscle nanites"),
            ConditionKind::Asthma => line!("ui.foundry_settlements.condition_asthma", "Asthma"),
            ConditionKind::BadBack => line!("ui.foundry_settlements.condition_bad_back", "Bad back"),
            ConditionKind::Cataracts => line!("ui.foundry_settlements.condition_cataracts", "Cataracts"),
            ConditionKind::HearingLoss => line!("ui.foundry_settlements.condition_hearing_loss", "Hearing loss"),
            ConditionKind::Frail => line!("ui.foundry_settlements.condition_frail", "Frail"),
            ConditionKind::ArteryBlockage => line!("ui.foundry_settlements.condition_artery_blockage", "Blocked arteries"),
            ConditionKind::Dementia => line!("ui.foundry_settlements.condition_dementia", "Dementia"),
        }
    }

    /// What it changes, for the body sheet.
    pub fn affects(self) -> Line {
        let toll = self.toll();
        let mut out = Vec::new();
        if toll.moving != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_moving", "Moving"));
        }
        if toll.manipulation != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_manipulation", "Manipulation"));
        }
        if toll.sight != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_sight", "Sight"));
        }
        if toll.hearing != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_hearing", "Hearing"));
        }
        if toll.breathing != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_breathing", "Breathing"));
        }
        if toll.pumping != 0.0 {
            out.push(line!("ui.foundry_settlements.cap_blood_pumping", "Blood pumping"));
        }
        if self.hunger() != 0.0 {
            out.push(line!("ui.foundry_settlements.affects_hunger", "Hunger"));
        }
        if self.tiring() != 0.0 {
            out.push(line!("ui.foundry_settlements.affects_rest", "Rest"));
        }
        if self.learning_loss() != 0.0 {
            out.push(line!("ui.foundry_settlements.affects_learning", "Learning"));
        }
        Line::joined(out, ", ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub kind: ConditionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartRef>,
    /// 0 to 1: a passing condition falls to 0 and is gone, a chronic one wears on.
    pub severity: f32,
    #[serde(default)]
    pub tended_q: f32,
    /// Hours the last tending still holds.
    #[serde(default)]
    pub tended_left: f32,
}

impl Condition {
    pub fn needs_tend(&self) -> bool {
        self.kind.tendable() && self.tended_left <= 0.0
    }

    pub(crate) fn tended(&mut self, quality: f32) {
        self.tended_q = quality;
        self.tended_left = if self.kind.passes() { PASSING_TEND_HOURS } else { CHRONIC_TEND_HOURS };
    }

    /// The severity that is felt: tending eases a chronic condition while it holds.
    fn felt(&self) -> f32 {
        let eased = !self.kind.passes() && self.tended_left > 0.0;
        self.severity.clamp(0.0, 1.0) * if eased { 1.0 - TEND_RELIEF * self.tended_q.clamp(0.0, 1.0) } else { 1.0 }
    }

    /// `hours` pass. False once it has cleared up.
    fn step(&mut self, hours: f32) -> bool {
        let held = self.tended_left.clamp(0.0, hours);
        self.tended_left = (self.tended_left - hours).max(0.0);
        if self.kind.passes() {
            let (alone, helped) = CLEAR_PER_DAY;
            self.severity -= (alone * hours + helped * self.tended_q.min(1.0) * held) / 24.0;
        } else {
            self.severity = (self.severity + self.kind.wear_per_day() * (hours - held) / 24.0).min(1.0);
        }
        self.severity > 0.0
    }

    /// "Cataracts (Left eye)".
    pub fn line(&self) -> Line {
        match self.part.filter(|p| p.side != super::body::Side::Center) {
            Some(p) => line!("ui.foundry_settlements.condition_at", "%s (%s)", self.kind.line(), super::operations::part_line(p)),
            None => self.kind.line(),
        }
    }

    /// Its row on the body sheet, with how bad it is.
    pub fn sheet_line(&self) -> Line {
        let severity = format!("{:.0}", (self.severity.clamp(0.0, 1.0) * 100.0).max(1.0));
        if self.kind.tendable() && self.tended_left > 0.0 {
            line!("screen.foundry_settlements.condition_line_tended", "%s: %s%% (tended)", self.line(), severity)
        } else {
            line!("screen.foundry_settlements.condition_line", "%s: %s%%", self.line(), severity)
        }
    }
}

/// Which condition of the body an entry of `needing_tend` stands for.
pub fn condition_of(wound: &Wound) -> Option<usize> {
    wound.injury.checked_sub(CONDITIONS).filter(|&n| n < super::disease_outbreak::SICKNESS - CONDITIONS)
}

impl Body {
    /// Gives the body a condition, in a scarred part of its kind first; false where it cannot have it (again).
    pub fn catch(&mut self, kind: ConditionKind, severity: f32, seed: u64) -> bool {
        let taken = |part| self.conditions.iter().any(|c| c.kind == kind && c.part == part);
        let part = match kind.part() {
            None if taken(None) => return false,
            None => None,
            Some(sits) => {
                let free = |i: &usize| self.parts[*i].state == State::Natural && !taken(PartRef::of(self, *i));
                let mut parts: Vec<usize> = self.all(sits).into_iter().filter(free).collect();
                if parts.iter().any(|&i| self.parts[i].scar > 0.0) {
                    parts.retain(|&i| self.parts[i].scar > 0.0);
                }
                if parts.is_empty() {
                    return false;
                }
                PartRef::of(self, parts[(roll(seed) % parts.len() as u64) as usize])
            }
        };
        self.conditions.push(Condition { kind, part, severity, tended_q: 0.0, tended_left: 0.0 });
        true
    }

    /// Drops the conditions whose part is gone or replaced.
    pub(crate) fn drop_partless_conditions(&mut self) {
        let parts = &self.parts;
        let natural = |p: PartRef| parts.iter().any(|x| (x.kind, x.side, x.index) == (p.kind, p.side, p.index) && x.state == State::Natural);
        self.conditions.retain(|c| c.part.is_none_or(natural));
    }

    pub(crate) fn step_conditions(&mut self, hours: f32) {
        self.conditions.retain_mut(|c| c.step(hours));
    }

    pub(crate) fn condition_wounds(&self) -> impl Iterator<Item = Wound> + '_ {
        let torso = self.find(Kind::Torso, super::body::Side::Center).unwrap_or(0);
        self.conditions.iter().enumerate().filter(|(_, c)| c.needs_tend()).map(move |(n, c)| Wound {
            part: c.part.and_then(|p| p.resolve(self)).unwrap_or(torso),
            injury: CONDITIONS + n,
            hp: 0.0,
            bleeding: 0.0,
        })
    }

    /// What a doctor has to do apart from the regular care of conditions.
    pub fn untended_wounds(&self) -> usize {
        self.needing_tend().iter().filter(|w| condition_of(w).is_none()).count()
    }

    /// Whether the only care due is that of conditions, which needs no sickbed.
    pub fn only_condition_care(&self) -> bool {
        let due = self.needing_tend();
        !due.is_empty() && due.iter().all(|w| condition_of(w).is_some())
    }

    pub(crate) fn condition_pain(&self) -> f32 {
        self.conditions.iter().filter(|c| c.kind.passes()).map(|c| PAIN * c.felt()).sum()
    }

    /// Conditions change the capacities last, so that none of them ever takes a colonist's life by itself.
    pub(crate) fn apply_conditions(&self, caps: &mut Capacities) {
        if self.conditions.is_empty() {
            return;
        }
        let left = |toll: fn(&Toll) -> f32| self.conditions.iter().fold(1.0, |acc, c| acc * (1.0 - toll(&c.kind.toll()) * c.felt())).max(LEAST_LEFT);
        caps.moving *= left(|t| t.moving);
        caps.manipulation *= left(|t| t.manipulation);
        caps.sight *= left(|t| t.sight);
        caps.hearing *= left(|t| t.hearing);
        caps.breathing *= left(|t| t.breathing);
        caps.blood_pumping *= left(|t| t.pumping);
    }

    fn condition_mult(&self, extra: fn(ConditionKind) -> f32) -> f32 {
        self.conditions.iter().fold(1.0, |acc, c| acc * (1.0 + extra(c.kind) * c.felt()))
    }

    pub(crate) fn condition_learning(&self) -> f32 {
        self.condition_mult(|k| -k.learning_loss())
    }
}

/// Whether something with chance `p` happens for `seed`.
fn happens(seed: u64, p: f32) -> bool {
    (roll(seed) % 1_000_000) as f32 / 1e6 < p
}

impl Colonist {
    /// Age in years: what they came with, from their UUID, and the years lived here. Children grow up over their childhood.
    pub fn age(&self, now: u64) -> u32 {
        // An old save has no arrival date.
        let lived = if self.joined == 0 { 0 } else { now.saturating_sub(self.joined) };
        if let Some(until) = self.child_until.filter(|&u| now < u) {
            return (u64::from(ADULT) * lived / until.saturating_sub(self.joined).max(1)) as u32;
        }
        let came = if self.backstory.childhood.as_deref() == Some(COLONY_CHILD) {
            ADULT
        } else {
            let r = roll(self.uuid as u64 ^ 0xA6E);
            let elder = if (r >> 32) % 4 == 0 { (r >> 40) % 26 } else { 0 };
            ADULT + (r % 30 + elder) as u32
        };
        came + (lived / (YEAR_DAYS * MC_DAY)) as u32
    }

    /// How fast this colonist gets hungry and tired, by traits and by what ails them.
    pub fn hunger_mult(&self) -> f32 {
        super::traits::hunger_mult(&self.traits) * self.body.condition_mult(ConditionKind::hunger)
    }

    pub fn tire_mult(&self) -> f32 {
        self.body.disease.map_or(1.0, |d| d.kind.tire_mult()) * self.body.condition_mult(ConditionKind::tiring)
    }

    /// The chance a day that `kind` begins at this age, more with a scar on the part it sits in.
    fn onset_per_day(&self, kind: ConditionKind, age: u32) -> f32 {
        let Some((from, base)) = kind.onset() else { return 0.0 };
        let scarred = kind.part().is_some_and(|k| self.body.parts.iter().any(|p| p.kind == k && p.state == State::Natural && p.scar > 0.0));
        let (from, base) = if scarred { (from.saturating_sub(SCAR_YEARS).max(ADULT), base * SCAR_ODDS) } else { (from, base) };
        if age < from { 0.0 } else { base * (1.0 + (age - from) as f32 / 10.0) }
    }

    /// The conditions a newcomer of this age brings along.
    fn arrive_with_conditions(&mut self) {
        let childhood = self.backstory.childhood.as_deref();
        if childhood == Some(COLONY_CHILD) {
            return;
        }
        let sickly = childhood == Some(SICKLY_CHILD);
        let age = self.age(self.joined);
        for (n, kind) in ConditionKind::ALL.into_iter().enumerate() {
            let odds = if sickly && kind == ConditionKind::Asthma { SICKLY_ODDS } else { 1.0 };
            let p = self.onset_per_day(kind, age) * ARRIVAL_DAYS * odds;
            let seed = roll(self.uuid as u64 ^ 0xC0D ^ ((n as u64) << 8));
            if happens(seed, p) {
                self.body.catch(kind, 0.2 + (roll(seed ^ 1) % 40) as f32 / 100.0, seed);
            }
        }
    }
}

impl Camp {
    /// Gives a newcomer the lasting conditions of their age and past, once both are settled.
    pub(crate) fn bring_conditions(&mut self, i: usize) {
        let c = &mut self.colonists[i];
        c.body.conditions.clear();
        if self.rt.rules.chronic_conditions {
            c.arrive_with_conditions();
        }
    }

    /// Age and old injuries bring chronic conditions, and blocked arteries left alone a heart attack.
    pub(crate) fn chronic_pass(&mut self, w: &mut dyn World, now: u64, hours: f32) {
        if !self.rt.rules.chronic_conditions {
            return;
        }
        let days = hours / 24.0;
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            if c.prisoner.is_some() || c.leaving.is_some() || c.is_child(now) || c.body.is_dead() || !self.is_observed(i, &*w) {
                continue;
            }
            let age = c.age(now);
            let seed = roll(c.uuid as u64 ^ now);
            for (n, kind) in ConditionKind::ALL.into_iter().enumerate() {
                let seed = seed ^ ((n as u64 + 1) << 8);
                if !happens(seed, self.colonists[i].onset_per_day(kind, age) * days) || !self.colonists[i].body.catch(kind, ONSET_SEVERITY, seed) {
                    continue;
                }
                let c = &self.colonists[i];
                if let Some(new) = c.body.conditions.last() {
                    self.rt.jail.notes.push(line!("message.foundry_settlements.condition_onset", "%s now lives with a lasting condition: %s.", c.name.clone(), new.line()));
                }
            }
            let c = &self.colonists[i];
            let blocked = c.body.conditions.iter().filter(|c| c.kind == ConditionKind::ArteryBlockage && c.tended_left <= 0.0).map(|c| c.severity).fold(0.0, f32::max);
            // Only a doctor can save them, so it waits for one who is not the patient.
            let cared = || (0..self.colonists.len()).any(|j| j != i && self.is_able_doctor(j, now));
            if c.body.heart_attack.is_none() && w.colonist_pos(c.id).is_some() && happens(seed ^ 0xAEA, HEART_ATTACK_PER_DAY * blocked * days) && cared() {
                self.start_heart_attack(i, w, now);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/chronic_tests.rs"]
mod chronic_tests;
