use super::{TAG_HELD, TAG_HIVE, TAG_HIVE_LOCKED, TAG_HOSTILE, TAG_LOOT, TAG_MAD, TAG_NEUTRAL, TAG_RAID, TAG_RISEN, TAG_VISITOR};
use crate::core::animals::Flags;
use crate::core::animals::data::AnimalDef;
use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use std::collections::HashMap;

pub const HARD_BOSSES: [&str; 3] = ["minecraft:ender_dragon", "minecraft:wither", "minecraft:warden"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    pub tameable: bool,
    pub downable: bool,
    pub corpse: bool,
}

impl Traits {
    pub const NONE: Traits = Traits { tameable: false, downable: false, corpse: false };
}

pub fn traits(kind: &str, row: Option<&AnimalDef>, tags: &[String]) -> Traits {
    if kind == "minecraft:player" || kind == "foundry_settlements:colonist" || HARD_BOSSES.contains(&kind) || has(tags, TAG_RAID) {
        return Traits::NONE;
    }
    let Some(def) = row else {
        return Traits::NONE;
    };
    if has(tags, TAG_RISEN) {
        return Traits::NONE;
    }
    let mut out = Traits { tameable: def.tameable(), downable: def.downable(), corpse: def.corpse() };
    if has(tags, TAG_VISITOR) || has(tags, TAG_HIVE_LOCKED) {
        out.tameable = false;
    }
    out
}

pub fn kind_behaviour(data: Option<&MobRule>, saved: Option<&MobRule>) -> Behaviour {
    saved.and_then(|r| r.behaviour).or_else(|| data.and_then(|r| r.behaviour)).unwrap_or(Behaviour::Vanilla)
}

pub fn entity_behaviour(data: Option<&MobRule>, saved: Option<&MobRule>, tags: &[String]) -> Behaviour {
    let kind_rule = kind_behaviour(data, saved);
    if kind_rule == Behaviour::Harmless {
        return Behaviour::Harmless;
    }
    if has(tags, TAG_HOSTILE) {
        return Behaviour::Vanilla;
    }
    if has(tags, TAG_NEUTRAL) {
        return Behaviour::Neutral;
    }
    kind_rule
}

pub fn event_spawn_allowed(data: Option<&MobRule>, saved: Option<&MobRule>) -> bool {
    if let Some(&allowed) = saved.and_then(|r| r.spawn.get(&Group::Event)) {
        return allowed;
    }
    if let Some(&allowed) = data.and_then(|r| r.spawn.get(&Group::Event)) {
        return allowed;
    }
    true
}

pub fn pick_event_kind<'a>(
    candidates: &[&'a str],
    rule: impl Fn(&str) -> (Option<MobRule>, Option<MobRule>),
    require_attack: bool,
    seed: u64,
) -> Option<&'a str> {
    let valid: Vec<&'a str> = candidates
        .iter()
        .copied()
        .filter(|kind| {
            let (data, saved) = rule(kind);
            if !event_spawn_allowed(data.as_ref(), saved.as_ref()) {
                return false;
            }
            if require_attack && kind_behaviour(data.as_ref(), saved.as_ref()) == Behaviour::Harmless {
                return false;
            }
            true
        })
        .collect();
    if valid.is_empty() {
        return None;
    }
    Some(valid[(seed as usize) % valid.len()])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MobTag {
    Mad,
    Hive,
    HiveLocked,
    Held,
    Risen,
    Visitor,
    Neutral,
    Hostile,
    Loot,
}

impl MobTag {
    pub const ALL: [MobTag; 9] = [
        MobTag::Mad,
        MobTag::Hive,
        MobTag::HiveLocked,
        MobTag::Held,
        MobTag::Risen,
        MobTag::Visitor,
        MobTag::Neutral,
        MobTag::Hostile,
        MobTag::Loot,
    ];

    pub const fn tag(self) -> &'static str {
        match self {
            MobTag::Mad => TAG_MAD,
            MobTag::Hive => TAG_HIVE,
            MobTag::HiveLocked => TAG_HIVE_LOCKED,
            MobTag::Held => TAG_HELD,
            MobTag::Risen => TAG_RISEN,
            MobTag::Visitor => TAG_VISITOR,
            MobTag::Neutral => TAG_NEUTRAL,
            MobTag::Hostile => TAG_HOSTILE,
            MobTag::Loot => TAG_LOOT,
        }
    }

    pub fn parse(s: &str) -> Option<MobTag> {
        MobTag::ALL.into_iter().find(|t| t.tag() == s)
    }
}

pub fn sync_flags(prev: Flags, kind: &str, row: Option<&AnimalDef>, tags: &[String], data: Option<&MobRule>, saved: Option<&MobRule>, provoked: bool) -> Flags {
    let t = traits(kind, row, tags);
    let behav = entity_behaviour(data, saved, tags);
    let mad = has(tags, TAG_MAD);
    Flags {
        tamed: prev.tamed,
        downed: prev.downed,
        corpse: prev.corpse,
        baby: prev.baby,
        owner: prev.owner,
        tameable: t.tameable,
        downable: t.downable,
        corpse_ok: t.corpse,
        calm: behav == Behaviour::Harmless || (behav == Behaviour::Neutral && !provoked && !mad),
        hive: has(tags, TAG_HIVE),
        mad,
        loot: has(tags, TAG_LOOT),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_tag(
    table: &mut HashMap<u32, Flags>,
    entity: u32,
    kind: &str,
    row: Option<&AnimalDef>,
    tags: &mut Vec<String>,
    tag: MobTag,
    on: bool,
    data: Option<&MobRule>,
    saved: Option<&MobRule>,
) -> Flags {
    let name = tag.tag();
    if on {
        if !tags.iter().any(|t| t == name) {
            tags.push(name.to_owned());
        }
    } else {
        tags.retain(|t| t != name);
    }
    let prev = table.get(&entity).copied().unwrap_or_default();
    let updated = sync_flags(prev, kind, row, tags, data, saved, false);
    table.insert(entity, updated);
    updated
}

pub fn should_drive_target(flags: Flags, behaviour: Behaviour) -> bool {
    behaviour != Behaviour::Harmless && !flags.downed && !flags.corpse && !flags.tamed && (flags.mad || flags.hive)
}

pub fn valid_driver_target(attacker_flags: Flags, attacker_kind: &str, target_flags: Flags, target_kind: &str) -> bool {
    if target_flags.downed || target_flags.corpse || target_kind == attacker_kind {
        return false;
    }
    if attacker_flags.hive && target_flags.hive {
        return false;
    }
    true
}

fn has(tags: &[String], needle: &str) -> bool {
    tags.iter().any(|t| t == needle)
}
