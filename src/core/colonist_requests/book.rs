//! What a colony remembers about its requests: the open ones, the running promises, the cooldowns and the log.

use super::def::Goal;
use super::direction::Active;
use crate::core::camp::Camp;
use crate::core::ColonistId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Most requests open at once.
pub const MAX_OPEN: usize = 2;
/// Quiet ticks between two new requests (5 minutes).
pub const GAP: u64 = 6_000;
/// Entries the log keeps.
pub const LOG_CAP: usize = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenRequest {
    pub id: u32,
    pub kind: String,
    pub asker: ColonistId,
    pub name: String,
    /// A lang key for the `%s` after the name (the missing material); may be empty.
    #[serde(default)]
    pub detail: String,
    /// What the request is about (a food's item id); may be empty.
    #[serde(default)]
    pub subject: String,
    /// Craft permission data shown in the request text; old requests have no attached data.
    #[serde(default)]
    pub craft: Option<super::super::craft_orders::CraftAsk>,
    pub raised: u64,
}

/// A goal the colony accepted; its building target is fixed when the promise is made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Buildings { building: String, count: u32 },
    Colonists { n: u32 },
    Staffed { building: String, count: u32 },
    Tier { building: String, tier: u8 },
    Workers { work: String, count: u32 },
    Beds { count: u32 },
    Storage { count: u32 },
}

impl Target {
    pub fn of(goal: &Goal, camp: &Camp) -> Target {
        use super::measure as now;
        match goal {
            Goal::BuildingCount { building, extra } => Target::Buildings { building: building.clone(), count: now::buildings(camp, building) + extra },
            Goal::ColonistsAtLeast { n } => Target::Colonists { n: *n },
            Goal::StaffedBuilding { building, extra } => Target::Staffed { building: building.clone(), count: now::staffed(camp, building) + extra },
            Goal::BuildingTier { building, extra } => Target::Tier { building: building.clone(), tier: now::tier(camp, building).saturating_add(*extra) },
            Goal::Workers { work, extra } => Target::Workers { work: work.clone(), count: now::workers(camp, work) + extra },
            Goal::Beds { extra } => Target::Beds { count: now::beds(camp) + extra },
            Goal::Storage { extra } => Target::Storage { count: now::storage(camp) + extra },
        }
    }

    /// The building a target is about, for orders that go first while it runs.
    pub fn building(&self) -> Option<&str> {
        match self {
            Target::Buildings { building, .. } | Target::Staffed { building, .. } | Target::Tier { building, .. } => Some(building),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Promise {
    pub request: u32,
    pub kind: String,
    pub answer: String,
    pub asker: ColonistId,
    pub name: String,
    #[serde(default)]
    pub subject: String,
    pub target: Target,
    pub made: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// Answered; nothing more to wait for.
    Answered,
    /// A promise is running.
    Pending,
    Kept,
    Broken,
    /// The asker died or left, or the answer was changed.
    Voided,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub request: u32,
    pub kind: String,
    pub asker: ColonistId,
    pub name: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub subject: String,
    pub answer: String,
    pub at: u64,
    pub result: Outcome,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestBook {
    #[serde(default)]
    pub next_id: u32,
    #[serde(default)]
    pub open: Vec<OpenRequest>,
    #[serde(default)]
    pub promises: Vec<Promise>,
    #[serde(default)]
    pub log: Vec<LogEntry>,
    /// When each kind was last raised (its cooldown runs from there).
    #[serde(default)]
    pub last: BTreeMap<String, u64>,
    /// Kinds the player answered Never; asked no more until the answer is changed.
    #[serde(default)]
    pub never: BTreeSet<String>,
    /// When the last request of any kind was raised.
    #[serde(default)]
    pub last_any: Option<u64>,
    /// The direction that runs now (#685).
    #[serde(default)]
    pub direction: Option<Active>,
    /// When the last direction ended.
    #[serde(default)]
    pub direction_ended: Option<u64>,
    /// When the colony last saw a raid, a death or hunger.
    #[serde(default)]
    pub seen: BTreeMap<String, u64>,
    /// How often each way lost or went unheard since it was last chosen.
    #[serde(default)]
    pub ignored: BTreeMap<String, u32>,
    /// Buildings whose orders go first while a promise about them runs.
    #[serde(default)]
    pub urgent: BTreeSet<String>,
    /// Orders this system made urgent, so only those are released again.
    #[serde(default)]
    pub boosted: BTreeSet<u32>,
}

impl RequestBook {
    pub fn is_empty(&self) -> bool {
        *self == RequestBook::default()
    }

    pub fn next(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn is_open(&self, kind: &str) -> bool {
        self.open.iter().any(|r| r.kind == kind)
    }

    pub fn push_log(&mut self, entry: LogEntry) {
        self.log.push(entry);
        if self.log.len() > LOG_CAP {
            self.log.remove(0);
        }
    }

    /// The newest log entry of `kind`: what the player last answered.
    pub fn latest(&self, kind: &str) -> Option<&LogEntry> {
        self.log.iter().rev().find(|e| e.kind == kind)
    }

    pub fn set_result(&mut self, request: u32, result: Outcome) {
        if let Some(entry) = self.log.iter_mut().find(|e| e.request == request) {
            entry.result = result;
        }
    }
}
