//! EV12 disease outbreak: severity races immunity on a colonist, and tending slows the severity.

use super::Line;
use super::World;
use super::camp::Camp;
use super::recreation::roll;
use crate::line;
use serde::{Deserialize, Serialize};

/// The `Wound::injury` of the illness entry in `Body::needing_tend`: it is no part's injury.
pub const SICKNESS: usize = usize::MAX - 1;
/// Consciousness lost at full severity.
pub const CONSCIOUSNESS_LOSS: f32 = 0.35;
/// Severity lost a day once immunity is complete.
pub const RECEDE_PER_DAY: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiseaseKind {
    Flu,
    Plague,
    Malaria,
}

impl DiseaseKind {
    pub const ALL: [DiseaseKind; 3] = [DiseaseKind::Flu, DiseaseKind::Plague, DiseaseKind::Malaria];

    /// (severity, immunity, taken off the severity by a quality 1 tending), each per day (RimWorld).
    fn rates(self) -> (f32, f32, f32) {
        match self {
            DiseaseKind::Flu => (0.2488, 0.2388, 0.0773),
            DiseaseKind::Plague => (0.666, 0.5224, 0.3628),
            DiseaseKind::Malaria => (0.37, 0.3145, 0.232),
        }
    }

    pub fn line(self) -> Line {
        match self {
            DiseaseKind::Flu => line!("ui.foundry_settlements.disease_flu", "Flu"),
            DiseaseKind::Plague => line!("ui.foundry_settlements.disease_plague", "Plague"),
            DiseaseKind::Malaria => line!("ui.foundry_settlements.disease_malaria", "Malaria"),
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

    /// `hours` pass; `rest` speeds immunity. False once cured.
    pub fn step(&mut self, hours: f32, rest: f32) -> bool {
        let (severity, immunity, tend) = self.kind.rates();
        let days = hours / 24.0;
        let held = self.tended_left.min(hours).max(0.0);
        self.tended_left = (self.tended_left - hours).max(0.0);
        if self.immunity >= 1.0 {
            self.severity -= RECEDE_PER_DAY * days;
        } else {
            self.severity +=
                severity * days - tend * self.tended_q.unwrap_or(0.0).min(1.0) * held / 24.0;
            self.immunity = (self.immunity + immunity * rest * days).min(1.0);
        }
        self.severity > 0.0
    }
}

impl Camp {
    /// `count` healthy colonists catch one illness; returns how many did.
    pub(crate) fn disease_outbreak(
        &mut self,
        w: &mut dyn World,
        now: u64,
        count: u32,
        seed: u64,
    ) -> usize {
        let mut pool: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| {
                let c = &self.colonists[i];
                c.prisoner.is_none()
                    && c.leaving.is_none()
                    && c.body.disease.is_none()
                    && !c.body.is_dead()
                    && w.colonist_pos(c.id).is_some()
            })
            .collect();
        let kind = DiseaseKind::ALL[(roll(seed ^ 0xD15) % 3) as usize];
        let mut struck = 0;
        while struck < count as usize && !pool.is_empty() {
            let i =
                pool.swap_remove((roll(seed ^ (struck as u64 + 1)) % pool.len() as u64) as usize);
            self.colonists[i].body.disease = Some(Disease::new(kind));
            let name = self.colonists[i].name.clone();
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.disease_outbreak",
                "%s has come down with an illness: %s.",
                name,
                kind.line()
            ));
            self.sync_body(i, w, now);
            struck += 1;
        }
        struck
    }
}

#[cfg(test)]
#[path = "tests/disease_outbreak_tests.rs"]
mod disease_outbreak_tests;
