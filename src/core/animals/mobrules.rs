//! Mob rules (spec 9A). M1.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const PROVOKE_TICKS: u64 = 600;
pub const PROVOKE_CAP: usize = 4;
pub const PROVOKE_RANGE: f64 = 32.0;
pub const TAG_HOSTILE: &str = "foundry.hostile";
pub const TAG_NEUTRAL: &str = "foundry.neutral";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Behaviour {
    #[default]
    Vanilla,
    Neutral,
    Harmless,
}

impl Behaviour {
    pub fn name(self) -> &'static str {
        match self {
            Behaviour::Vanilla => "vanilla",
            Behaviour::Neutral => "neutral",
            Behaviour::Harmless => "harmless",
        }
    }
}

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
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Natural,
    Spawner,
    Event,
}

pub const BLOCKABLE: [(Group, &[Reason]); 3] = [
    (Group::Natural, &[Reason::Natural, Reason::ChunkGeneration]),
    (Group::Spawner, &[Reason::Spawner, Reason::TrialSpawner]),
    (Group::Event, &[Reason::Reinforcement, Reason::Patrol, Reason::Structure, Reason::Event, Reason::MobSummoned, Reason::Triggered, Reason::Jockey]),
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobRule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behaviour: Option<Behaviour>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "super::data::flags")]
    pub spawn: BTreeMap<Group, bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub behaviour: Behaviour,
    pub natural: bool,
    pub spawner: bool,
    pub event: bool,
}

impl Resolved {
    pub fn format(self) -> String {
        let flag = |on: bool| if on { "on" } else { "off" };
        format!(
            "behaviour={}, spawn: natural={}, spawner={}, event={}",
            self.behaviour.name(),
            flag(self.natural),
            flag(self.spawner),
            flag(self.event),
        )
    }
}

pub fn group_of(reason: Reason) -> Option<Group> {
    BLOCKABLE.iter().find_map(|(group, reasons)| reasons.contains(&reason).then_some(*group))
}

pub fn behaviour(data: Option<&MobRule>, saved: Option<&MobRule>) -> Behaviour {
    saved
        .and_then(|r| r.behaviour)
        .or_else(|| data.and_then(|r| r.behaviour))
        .unwrap_or(Behaviour::Vanilla)
}

pub fn spawn_allowed(data: Option<&MobRule>, saved: Option<&MobRule>, group: Group) -> bool {
    saved
        .and_then(|r| r.spawn.get(&group).copied())
        .or_else(|| data.and_then(|r| r.spawn.get(&group).copied()))
        .unwrap_or(true)
}

pub fn spawn_blocked(data: Option<&MobRule>, saved: Option<&MobRule>, reason: Reason) -> bool {
    let Some(group) = group_of(reason) else {
        return false;
    };
    !spawn_allowed(data, saved, group)
}

pub fn resolve(data: Option<&MobRule>, saved: Option<&MobRule>) -> Resolved {
    Resolved {
        behaviour: behaviour(data, saved),
        natural: spawn_allowed(data, saved, Group::Natural),
        spawner: spawn_allowed(data, saved, Group::Spawner),
        event: spawn_allowed(data, saved, Group::Event),
    }
}

// Per-entity order from MOBS 0.5: kind `harmless` wins over entity tags.
pub fn entity_behaviour(kind: Behaviour, tag_hostile: bool, tag_neutral: bool) -> Behaviour {
    if kind == Behaviour::Harmless {
        Behaviour::Harmless
    } else if tag_hostile {
        Behaviour::Vanilla
    } else if tag_neutral {
        Behaviour::Neutral
    } else {
        kind
    }
}

pub fn is_calm(effective: Behaviour, provoked: bool) -> bool {
    match effective {
        Behaviour::Harmless => true,
        Behaviour::Neutral => !provoked,
        Behaviour::Vanilla => false,
    }
}

pub fn blocks_damage(attacker: Behaviour) -> bool {
    attacker == Behaviour::Harmless
}

pub fn is_refused(kind: &str) -> bool {
    kind == "minecraft:player"
        || kind == "foundry_settlements:colonist"
        || crate::core::raids::raider(kind).is_some()
}

pub fn same_kind_ignored(mob_kind: &str, attacker_kind: &str) -> bool {
    mob_kind == attacker_kind
}

#[derive(Clone, Debug, Default)]
pub struct Provoked(pub HashMap<i32, Vec<(i32, u64)>>);

impl Provoked {
    pub fn hit(&mut self, mob: i32, attacker: i32, now: u64) {
        self.hit_for(mob, attacker, now, PROVOKE_TICKS);
    }

    pub fn hit_for(&mut self, mob: i32, attacker: i32, now: u64, ticks: u64) {
        if mob <= 0 || attacker <= 0 || mob == attacker {
            return;
        }
        let until = now.saturating_add(ticks);
        let list = self.0.entry(mob).or_default();
        list.retain(|(_, exp)| *exp > now);
        if let Some(slot) = list.iter_mut().find(|(id, _)| *id == attacker) {
            slot.1 = slot.1.max(until);
            return;
        }
        if list.len() >= PROVOKE_CAP {
            if let Some((oldest, _)) = list.iter().enumerate().min_by_key(|(_, (_, exp))| *exp) {
                list.remove(oldest);
            }
        }
        list.push((attacker, until));
    }

    pub fn allows(&self, mob: i32, target: i32, now: u64) -> bool {
        self.0
            .get(&mob)
            .is_some_and(|list| list.iter().any(|(id, until)| *id == target && *until > now))
    }

    pub fn is_provoked(&self, mob: i32, now: u64) -> bool {
        self.0
            .get(&mob)
            .is_some_and(|list| list.iter().any(|(_, until)| *until > now))
    }

    pub fn latest_attacker(&self, mob: i32, now: u64) -> Option<i32> {
        self.0
            .get(&mob)?
            .iter()
            .filter(|(_, until)| *until > now)
            .max_by_key(|(_, until)| *until)
            .map(|(id, _)| *id)
    }

    pub fn forget(&mut self, entity: i32) {
        self.0.remove(&entity);
        self.0.retain(|_, list| {
            list.retain(|(id, _)| *id != entity);
            !list.is_empty()
        });
    }

    pub fn expire(&mut self, now: u64, mut keep: impl FnMut(i32, i32) -> bool) -> Vec<i32> {
        let mut changed = Vec::new();
        self.0.retain(|&mob, list| {
            let before = list.len();
            list.retain(|&(attacker, until)| until > now && keep(mob, attacker));
            if list.len() != before {
                changed.push(mob);
            }
            !list.is_empty()
        });
        changed
    }
}
