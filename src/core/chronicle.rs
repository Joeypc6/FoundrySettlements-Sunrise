//! The camp's chronicle for the town hall's "Recent events": what leaves no dated record anywhere
//! else (a building finished, a research done, raiders). Arrivals and deaths are already dated (a
//! colonist's `joined`, a memorial's `died`), so the overview reads those where they are.

use super::Pos;
use super::benefits::{Collected, Haul, Switch};
use super::camp::{Camp, TaskKind};
use super::jobs::JobKey;
use serde::{Deserialize, Serialize};

/// The most entries a save keeps (the overview shows five).
pub const KEEP: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// A building order was finished (`name`: the blueprint).
    Built,
    /// A research was finished (`name`: its title).
    Researched,
    /// Raiders came (`name`: how many).
    Raid,
    /// A fire ended (`name`: how many blocks it burnt; FIRE-F5).
    Fire,
    Infestation,
    Boss,
    /// KIDNAP K7b: a rumour letter revealed a captive's outpost (`name`: the captive).
    Rumour,
    /// An expedition came home or was lost (`name`: its number).
    Caravan,
    OldDanger(super::mobs::DangerKind),
    MobEvent(super::mobs::MobEventKind),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The game time it happened.
    pub at: u64,
    pub what: What,
    pub name: String,
}

/// The last piece a colonist finished at a bench.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub by: String,
    pub item: String,
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station: Option<String>,
}

/// The last finished doctor's visit, at where the patient lay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub doctor: String,
    pub patient: String,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Made>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visit: Option<Visit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collected: Option<Collected>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haul: Option<Haul>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switched: Option<Switch>,
}

impl Recent {
    pub fn is_empty(&self) -> bool {
        self.made.is_none() && self.visit.is_none() && self.collected.is_none() && self.haul.is_none() && self.switched.is_none()
    }
}

/// How a settlement's people left the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Means {
    /// The ark they built at home.
    #[default]
    Ark,
    /// The dormant ark a caravan woke.
    Dormant,
}

/// A page of the Victory Chronicle (#928): written once and never dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Victory {
    pub at: u64,
    pub settlement: String,
    pub leader: String,
    pub means: Means,
    pub launched: Vec<String>,
    /// The days the settlement had lived.
    pub days: u64,
    pub peak_wealth: u64,
    pub fallen: Vec<String>,
}

impl Camp {
    pub(crate) fn note_made(&mut self, i: usize, w: &dyn super::World, item: &str) {
        let c = &self.colonists[i];
        let Some(task) = &c.task else { return };
        if !matches!(task.kind, TaskKind::Job(JobKey::Craft { .. } | JobKey::Sew { .. } | JobKey::SewOrder { .. } | JobKey::LoomOrder { .. } | JobKey::BrewOrder { .. } | JobKey::EnchantOrder { .. } | JobKey::SmithOrder { .. } | JobKey::Sculpt { .. } | JobKey::Fabricate { .. } | JobKey::Bill { .. })) {
            return;
        }
        let Some(pos) = task.bench.or_else(|| task.stages.front().map(|s| s.at)) else { return };
        self.recent.made = Some(Made { by: c.name.clone(), item: item.to_owned(), pos, station: w.block_id(pos) });
    }

    pub(crate) fn note_visit(&mut self, doctor: usize, patient: usize) {
        let Some(pos) = self.colonists[doctor].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at) else { return };
        self.recent.visit = Some(Visit { doctor: self.colonists[doctor].name.clone(), patient: self.colonists[patient].name.clone(), pos });
    }

    /// Writes an event into the chronicle, dropping the oldest past [`KEEP`].
    pub fn chronicle_add(&mut self, what: What, name: impl Into<String>, at: u64) {
        self.chronicle.push(Entry { at, what, name: name.into() });
        let extra = self.chronicle.len().saturating_sub(KEEP);
        self.chronicle.drain(..extra);
    }
}
