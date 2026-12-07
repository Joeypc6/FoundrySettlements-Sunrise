//! Mob rules (spec 9A). M1.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Behaviour {
    #[default]
    Vanilla,
    Neutral,
    Harmless,
}

/// Why a mob spawns, as the switches see it (the adapter maps `SpawnReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Natural,
    ChunkGeneration,
    Spawner,
    TrialSpawner,
    Reinforcement,
    Patrol,
    Structure,
    Event,
    MobSummoned,
    Triggered,
    Jockey,
    /// Every other reason, commands, eggs, buckets and conversions included.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Natural,
    Spawner,
    Event,
}

/// The only reasons a switch ever blocks; anything not listed always spawns.
pub const BLOCKABLE: [(Group, &[Reason]); 3] = [
    (Group::Natural, &[Reason::Natural, Reason::ChunkGeneration]),
    (Group::Spawner, &[Reason::Spawner, Reason::TrialSpawner]),
    (Group::Event, &[Reason::Reinforcement, Reason::Patrol, Reason::Structure, Reason::Event, Reason::MobSummoned, Reason::Triggered, Reason::Jockey]),
];

/// One data-map value or saved override: what it leaves out, the layer below decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobRule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behaviour: Option<Behaviour>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "super::data::flags")]
    pub spawn: BTreeMap<Group, bool>,
}

/// The behaviour after the saved override, then the data. Filled by M1.
pub fn behaviour(_data: Option<&MobRule>, _saved: Option<&MobRule>) -> Behaviour {
    Behaviour::Vanilla
}

/// Whether a spawn for `reason` is blocked ([`BLOCKABLE`] only). Filled by M1.
pub fn spawn_blocked(_data: Option<&MobRule>, _saved: Option<&MobRule>, _reason: Reason) -> bool {
    false
}

/// Who hit which neutral mob, by entity id (the hit hook has no UUIDs); not saved.
#[derive(Clone, Debug, Default)]
pub struct Provoked(pub HashMap<i32, Vec<(i32, u64)>>);

impl Provoked {
    /// `attacker` hit `mob`; the caller never records a tamed mob. Filled by M1.
    pub fn hit(&mut self, _mob: i32, _attacker: i32, _now: u64) {}

    /// Whether `mob` may target `target` now. Filled by M1.
    pub fn allows(&self, _mob: i32, _target: i32, _now: u64) -> bool {
        false
    }

    /// Drops what ended for an entity: death, tamed, downed. Filled by M1.
    pub fn forget(&mut self, _entity: i32) {}
}
