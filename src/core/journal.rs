//! REL5: a short saved journal of each colonist's milestones.

use super::camp::{Camp, Colonist};
use super::thoughts::DAY;
use super::{ColonistId, Line};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Milestones kept per colonist; the oldest drop off.
pub const JOURNAL_CAP: usize = 16;

/// Who brought a rescued colonist to safety.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rescuer {
    Unknown,
    Colonist(String),
    Player,
    Animal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Milestone {
    Rescued { by: Rescuer },
    FirstHarvest,
    FriendLost { id: u32, name: String },
    FirstLesson { mentor: String },
}

impl Milestone {
    pub fn line(&self) -> Line {
        match self {
            Milestone::Rescued { by: Rescuer::Unknown } => line!("journal.foundry_settlements.rescued", "Was rescued"),
            Milestone::Rescued { by: Rescuer::Colonist(name) } => line!("journal.foundry_settlements.rescued_by", "Was rescued by %s", name),
            Milestone::Rescued { by: Rescuer::Player } => line!("journal.foundry_settlements.rescued_player", "Was rescued by a player"),
            Milestone::Rescued { by: Rescuer::Animal } => line!("journal.foundry_settlements.rescued_animal", "Was rescued by a camp animal"),
            Milestone::FirstHarvest => line!("journal.foundry_settlements.first_harvest", "Brought in their first harvest"),
            Milestone::FirstLesson { mentor } => line!("journal.foundry_settlements.first_lesson", "Had a first mining lesson from %s", mentor),
            Milestone::FriendLost { name, .. } => line!("journal.foundry_settlements.friend_lost", "Lost their friend %s", name),
        }
    }

    /// Whether `old`, recorded at `then`, already tells of this one at `now`.
    fn repeats(&self, now: u64, old: &Milestone, then: u64) -> bool {
        match (self, old) {
            (Milestone::Rescued { .. }, Milestone::Rescued { .. }) => now.saturating_sub(then) < DAY,
            (Milestone::FirstHarvest, Milestone::FirstHarvest) => true,
            (Milestone::FirstLesson { .. }, Milestone::FirstLesson { .. }) => true,
            (Milestone::FriendLost { id, .. }, Milestone::FriendLost { id: old, .. }) => id == old,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub time: u64,
    pub what: Milestone,
}

impl Entry {
    /// The colony day, counted from 1.
    pub fn day(&self) -> u64 {
        self.time / DAY + 1
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    #[serde(default)]
    pub entries: VecDeque<Entry>,
}

impl Journal {
    pub fn record(&mut self, time: u64, what: Milestone) {
        if self.entries.iter().any(|e| what.repeats(time, &e.what, e.time)) {
            return;
        }
        self.entries.push_back(Entry { time, what });
        while self.entries.len() > JOURNAL_CAP {
            self.entries.pop_front();
        }
    }

    /// What the window shows, newest first.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev().take(JOURNAL_CAP)
    }
}

impl Colonist {
    /// A confirmed harvest; only the first one ever is a milestone.
    pub(crate) fn record_harvest(&mut self, now: u64) {
        if !self.title_progress.counters.contains_key("crops_harvested") {
            self.journal.record(now, Milestone::FirstHarvest);
        }
        self.title_progress.record("crops_harvested", 1, now / DAY);
    }
}

impl Camp {
    pub(crate) fn note_rescue(&mut self, id: ColonistId, by: Rescuer, now: u64) {
        if let Some(i) = self.index(id) {
            self.colonists[i].journal.record(now, Milestone::Rescued { by });
        }
    }

    pub(crate) fn note_friend_lost(&mut self, observer: ColonistId, friend: ColonistId, name: &str, now: u64) {
        if let Some(i) = self.index(observer) {
            self.colonists[i].journal.record(now, Milestone::FriendLost { id: friend.0, name: name.to_owned() });
        }
    }
}
