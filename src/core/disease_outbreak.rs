//! EV12 disease outbreak (#445, DIS1 #903): severity races immunity on a colonist over days, and tending decides the close races.

use super::Line;
use super::World;
use super::body::Medicine;
use super::camp::Camp;
use super::chronic::ConditionKind;
use super::recreation::roll;
use super::{Pos, Work};
use crate::line;
use serde::{Deserialize, Serialize};

/// The `Wound::injury` of the illness entry in `Body::needing_tend`: it is no part's injury.
pub const SICKNESS: usize = usize::MAX - 1;
/// Consciousness lost at full severity.
pub const CONSCIOUSNESS_LOSS: f32 = 0.35;
/// Severity lost a day once immunity is complete.
pub const RECEDE_PER_DAY: f32 = 1.0;
/// Hours a tending holds.
pub const TEND_HOURS: f32 = 24.0;
/// Severity from which a losing patient is announced and treated first.
pub const GRAVE: f32 = 0.5;
/// How much faster immunity grows while a quality 1 tending holds.
const TEND_IMMUNITY: f32 = 0.2;
/// Hours a preventive dose protects.
pub const DOSE_HOURS: f32 = 72.0;
/// Medicine that preventive doses leave in the stockpile for the sick.
pub const DOSE_RESERVE: u32 = 5;
/// Fewer colonists than this only catch what they survive untended.
pub const STARTER_COLONY: usize = 3;
/// Colonists for each further one an outbreak strikes.
const PER_EXTRA_PATIENT: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiseaseKind {
    Flu,
    Plague,
    Malaria,
    SleepingSickness,
}

impl DiseaseKind {
    pub const ALL: [DiseaseKind; 4] = [DiseaseKind::Flu, DiseaseKind::Plague, DiseaseKind::Malaria, DiseaseKind::SleepingSickness];

    /// (severity, immunity, taken off the severity by a quality 1 tending), each per Minecraft day.
    fn rates(self) -> (f32, f32, f32) {
        match self {
            DiseaseKind::Flu => (0.26, 0.40, 0.08),
            DiseaseKind::Plague => (0.45, 0.40, 0.25),
            DiseaseKind::Malaria => (0.33, 0.30, 0.20),
            DiseaseKind::SleepingSickness => (0.26, 0.235, 0.15),
        }
    }

    /// How fast the ill tire.
    pub fn tire_mult(self) -> f32 {
        match self {
            DiseaseKind::Flu | DiseaseKind::Plague => 1.2,
            DiseaseKind::Malaria => 1.3,
            DiseaseKind::SleepingSickness => 2.0,
        }
    }

    pub fn line(self) -> Line {
        match self {
            DiseaseKind::Flu => line!("ui.foundry_settlements.disease_flu", "Flu"),
            DiseaseKind::Plague => line!("ui.foundry_settlements.disease_plague", "Plague"),
            DiseaseKind::Malaria => line!("ui.foundry_settlements.disease_malaria", "Malaria"),
            DiseaseKind::SleepingSickness => line!("ui.foundry_settlements.disease_sleeping_sickness", "Sleeping sickness"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Disease {
    pub kind: DiseaseKind,
    pub severity: f32,
    pub immunity: f32,
    #[serde(default)]
    pub tended_q: Option<f32>,
    /// Hours the last tending still holds.
    #[serde(default)]
    pub tended_left: f32,
}

impl Disease {
    pub fn new(kind: DiseaseKind) -> Disease {
        Disease {
            kind,
            severity: 0.05,
            immunity: 0.0,
            tended_q: None,
            tended_left: 0.0,
        }
    }

    /// Whether a doctor has something to do.
    pub fn needs_tend(&self) -> bool {
        self.immunity < 1.0 && self.tended_left <= 0.0
    }

    /// Whether a doctor should see to this before other work.
    pub fn is_urgent(&self) -> bool {
        self.immunity < 1.0 && (self.severity >= GRAVE || self.tended_left <= 0.0 && self.severity > self.immunity)
    }

    /// `hours` pass; `rest` speeds immunity. False once cured.
    pub fn step(&mut self, hours: f32, rest: f32) -> bool {
        let (severity, immunity, tend) = self.kind.rates();
        let days = hours / 24.0;
        let held = self.tended_left.clamp(0.0, hours) / 24.0;
        self.tended_left = (self.tended_left - hours).max(0.0);
        if self.immunity >= 1.0 {
            self.severity -= RECEDE_PER_DAY * days;
        } else {
            let quality = self.tended_q.unwrap_or(0.0).min(1.0);
            self.severity += severity * days - tend * quality * held;
            self.immunity = (self.immunity + immunity * rest * (days + TEND_IMMUNITY * quality * held)).min(1.0);
        }
        self.severity > 0.0
    }
}

/// What an outbreak spreads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ailment {
    Disease(DiseaseKind),
    Condition(ConditionKind),
}

impl Ailment {
    /// Whether everyone gets over it without a doctor.
    pub fn is_mild(self) -> bool {
        !matches!(self, Ailment::Disease(DiseaseKind::Plague | DiseaseKind::Malaria | DiseaseKind::SleepingSickness))
    }

    fn line(self) -> Line {
        match self {
            Ailment::Disease(kind) => kind.line(),
            Ailment::Condition(kind) => kind.line(),
        }
    }
}

/// How the land a settlement stands on decides what its people catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Climate {
    Temperate,
    Cold,
    Savanna,
    HotWet,
}

const HOT_WET: &[&str] = &["#minecraft:is_jungle", "minecraft:swamp", "minecraft:mangrove_swamp"];
const SAVANNA: &[&str] = &["#minecraft:is_savanna"];
const COLD: &[&str] = &["#minecraft:is_taiga", "minecraft:snowy_plains", "minecraft:ice_spikes", "minecraft:snowy_slopes", "minecraft:frozen_peaks"];

impl Climate {
    pub fn at(w: &dyn World, at: Pos) -> Climate {
        let is = |biomes: &[&str]| biomes.iter().any(|b| w.biome_is(at, b) == Some(true));
        if is(HOT_WET) {
            Climate::HotWet
        } else if is(SAVANNA) {
            Climate::Savanna
        } else if is(COLD) {
            Climate::Cold
        } else {
            Climate::Temperate
        }
    }

    /// What can break out here, by weight. Nanites stray only where bionics are made.
    pub fn ailments(self, bionics: bool) -> Vec<(Ailment, u64)> {
        use Ailment::{Condition, Disease};
        let [flu, plague, malaria, sleeping, gut, cramps] = match self {
            Climate::Temperate => [5, 2, 0, 0, 2, 1],
            Climate::Cold => [7, 1, 0, 0, 1, 2],
            Climate::Savanna => [3, 2, 2, 2, 2, 2],
            Climate::HotWet => [2, 2, 5, 3, 3, 2],
        };
        let nanites = u64::from(bionics);
        let mut out = vec![
            (Disease(DiseaseKind::Flu), flu),
            (Disease(DiseaseKind::Plague), plague),
            (Disease(DiseaseKind::Malaria), malaria),
            (Disease(DiseaseKind::SleepingSickness), sleeping),
            (Condition(ConditionKind::GutParasites), gut),
            (Condition(ConditionKind::MuscleCramps), cramps),
            (Condition(ConditionKind::NerveNanites), nanites),
            (Condition(ConditionKind::SinewNanites), nanites),
        ];
        out.retain(|(_, weight)| *weight > 0);
        out
    }
}

impl Camp {
    /// Whether colonist `i` could treat others: free, grown, on their feet, and set to do it.
    pub(crate) fn is_able_doctor(&self, i: usize, now: u64) -> bool {
        let c = &self.colonists[i];
        c.prisoner.is_none()
            && c.leaving.is_none()
            && !c.is_child(now)
            && !c.on_caravan()
            && !c.incapable(Work::Doctor)
            && !c.body.capacities().is_downed()
            && (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor).is_some())
    }

    /// Up to `count` healthy colonists catch one ailment of the land around; returns how many did.
    pub(crate) fn disease_outbreak(&mut self, w: &mut dyn World, now: u64, count: u32, seed: u64) -> usize {
        if !self.rt.rules.diseases {
            return 0;
        }
        let free = |c: &super::camp::Colonist| c.prisoner.is_none() && c.leaving.is_none() && !c.body.is_dead();
        let people = self.colonists.iter().filter(|c| free(c)).count();
        let adults = self.colonists.iter().filter(|c| free(c) && !c.is_child(now)).count();
        let is_ill = |c: &super::camp::Colonist| c.body.disease.is_some() || c.body.conditions.iter().any(|x| x.kind.passes());
        let ill = self.colonists.iter().filter(|c| free(c) && is_ill(c)).count();
        let starter = adults < STARTER_COLONY;
        // Never more than a third at once, so someone is left to nurse and feed the others.
        let most = (people / 3).max(1).saturating_sub(ill);
        let count = (count as usize + people / PER_EXTRA_PATIENT).min(most);

        let mut ailments = Climate::at(w, self.hall.unwrap_or(self.center)).ailments(self.research.has("bionics"));
        ailments.retain(|(a, _)| !starter || a.is_mild());
        let mut left = roll(seed ^ 0xD15) % ailments.iter().map(|(_, n)| n).sum::<u64>();
        let Some(&(ailment, _)) = ailments.iter().find(|(_, n)| {
            let hit = left < *n;
            left = left.saturating_sub(*n);
            hit
        }) else {
            return 0;
        };

        let mut doctors: Vec<usize> = (0..self.colonists.len()).filter(|&i| self.is_able_doctor(i, now) && !is_ill(&self.colonists[i])).collect();
        let mut pool: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| {
                let c = &self.colonists[i];
                free(c)
                    && !is_ill(c)
                    && c.body.dosed_left <= 0.0
                    && !c.guarded_from_illness(now)
                    && w.colonist_pos(c.id).is_some()
            })
            .collect();
        let mut struck = 0;
        while struck < count && !pool.is_empty() {
            let i = pool.swap_remove((roll(seed ^ (struck as u64 + 1)) % pool.len() as u64) as usize);
            // The last healthy doctor is spared; a starter settlement gets over everything it can catch.
            if !starter && doctors == [i] {
                continue;
            }
            doctors.retain(|&d| d != i);
            let c = &mut self.colonists[i];
            match ailment {
                Ailment::Disease(kind) => c.body.disease = Some(Disease::new(kind)),
                Ailment::Condition(kind) => {
                    c.body.catch(kind, 1.0, seed);
                }
            }
            let name = c.name.clone();
            self.rt.jail.notes.push(line!("message.foundry_settlements.disease_outbreak", "%s has come down with an illness: %s.", name, ailment.line()));
            self.sync_body(i, w, now);
            struck += 1;
        }
        struck
    }

    /// Tells the players when a colonist is losing to an illness, and when they are over it.
    pub(crate) fn note_illness(&mut self, i: usize, before: Option<Disease>) {
        let Some(before) = before else { return };
        let c = &self.colonists[i];
        let name = c.name.clone();
        match c.body.disease {
            None => self.rt.jail.notes.push(line!("message.foundry_settlements.disease_recovered", "%s has recovered from an illness: %s.", name, before.kind.line())),
            Some(d) if before.severity < GRAVE && d.severity >= GRAVE && d.immunity < d.severity => {
                self.rt.jail.notes.push(line!("message.foundry_settlements.disease_grave", "%s may die of an illness (%s) without a doctor's care.", name, d.kind.line()));
            }
            Some(_) => {}
        }
    }

    fn take_dose(&mut self, w: &mut dyn World, from: Pos, medicine: &str) -> bool {
        if self.available(w, from, medicine) == 0 {
            return false;
        }
        if !self.is_terminal(from) {
            return w.stock_take(from, medicine, 1) > 0;
        }
        let taken = w.network_remove(from, medicine, 1);
        self.net_took(medicine, taken);
        taken > 0
    }

    /// Whether what happens to colonist `i` is played out: they are loaded, or on the road with a caravan.
    pub(crate) fn is_observed(&self, i: usize, w: &dyn World) -> bool {
        w.colonist_pos(self.colonists[i].id).is_some() || self.colonist_away_on_caravan(i)
    }

    /// While the settlement gives preventive doses, everyone healthy gets one from the stockpile whenever the last wears off.
    pub(crate) fn dose_pass(&mut self, w: &mut dyn World) {
        if !self.preventive_doses || !self.rt.rules.diseases {
            return;
        }
        let grades = [super::body::HERBAL_MEDICINE, super::body::INDUSTRIAL_MEDICINE];
        let places: Vec<Pos> = self.supply_containers(w).into_iter().filter(|&p| self.is_stock(p) && self.reachable(p)).collect();
        let mut spare = grades.map(|m| places.iter().map(|&p| self.available(w, p, m)).sum::<u32>().saturating_sub(DOSE_RESERVE));
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            if c.prisoner.is_some() || c.leaving.is_some() || c.body.dosed_left > 0.0 || c.body.disease.is_some() || c.body.is_dead() || c.on_caravan() || w.colonist_pos(c.id).is_none() {
                continue;
            }
            let policy = self.medicine_policy_of(c);
            let Some(g) = (0..grades.len()).find(|&g| spare[g] > 0 && policy.allows(Medicine::of_item(grades[g]))) else { continue };
            if places.iter().any(|&p| self.take_dose(w, p, grades[g])) {
                spare[g] -= 1;
                self.colonists[i].body.dosed_left = DOSE_HOURS;
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/disease_outbreak_tests.rs"]
mod disease_outbreak_tests;
