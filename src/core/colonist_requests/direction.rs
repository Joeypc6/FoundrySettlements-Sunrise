//! Directions (#685): a big request picks a way for the colony for some days. A direction changes work priorities,
//! work and research speed and how likely events and later requests are; the people whose way lost are unhappy.
//! Every number lives in `data/<ns>/foundry_directions/*.json`.

use super::book::RequestBook;
use super::def::{Condition, Effect, RequestDef};
use super::run::RequestError;
use crate::core::camp::{Camp, STARVING};
use crate::core::chronicle::What;
use crate::core::thoughts::{ThoughtDef, DEFAULT_MULT};
use crate::core::traders::DAY;
use crate::core::Work;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const SHIPPED: [(&str, &str); 5] = [
    (
        "defence",
        include_str!("../../../data/foundry_settlements/foundry_directions/defence.json"),
    ),
    (
        "trade",
        include_str!("../../../data/foundry_settlements/foundry_directions/trade.json"),
    ),
    (
        "farming",
        include_str!("../../../data/foundry_settlements/foundry_directions/farming.json"),
    ),
    (
        "craft",
        include_str!("../../../data/foundry_settlements/foundry_directions/craft.json"),
    ),
    (
        "knowledge",
        include_str!("../../../data/foundry_settlements/foundry_directions/knowledge.json"),
    ),
];

/// The request kinds that put a direction to the player.
pub const REQUESTS: [(&str, &str); 6] = [
    (
        "foundry_settlements:direction_raid",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_raid.json"),
    ),
    (
        "foundry_settlements:direction_hunger",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_hunger.json"),
    ),
    (
        "foundry_settlements:direction_wealth",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_wealth.json"),
    ),
    (
        "foundry_settlements:direction_deaths",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_deaths.json"),
    ),
    (
        "foundry_settlements:direction_skill",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_skill.json"),
    ),
    (
        "foundry_settlements:direction_hands",
        include_str!("../../../data/foundry_settlements/foundry_requests/direction_hands.json"),
    ),
];

/// What the colony remembers having seen, for the `seen` condition.
pub const EVENTS: [&str; 3] = ["raid", "death", "hunger"];

/// Event categories a direction may scale (`EventCategory::key`).
const CATEGORIES: [&str; 5] = ["threat_big", "threat_small", "good", "neutral", "weather"];

const LOST: ThoughtDef = ThoughtDef {
    key: "direction_lost",
    lang: "thought.foundry_settlements.direction_lost",
    en: "My way was not chosen",
    raw: -4,
    span: 2 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};
const IGNORED: ThoughtDef = ThoughtDef {
    key: "direction_ignored",
    lang: "thought.foundry_settlements.direction_ignored",
    en: "Nobody listens to us",
    raw: -6,
    span: 3 * DAY,
    stack_limit: 2,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};
const CUT: ThoughtDef = ThoughtDef {
    key: "direction_cut",
    lang: "thought.foundry_settlements.direction_cut",
    en: "Our way was cut short",
    raw: -5,
    span: 2 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const THOUGHTS: [&ThoughtDef; 3] = [&LOST, &IGNORED, &CUT];

fn hundred() -> u32 {
    100
}

fn two() -> u32 {
    2
}

fn three() -> u32 {
    3
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectionDef {
    pub name_key: String,
    pub advantage_key: String,
    pub cost_key: String,
    /// How long it runs.
    pub days: u32,
    /// Days after it ends before the colony may be asked for the next one.
    #[serde(default = "two")]
    pub rest_days: u32,
    /// Times its people lost or were ignored before they speak up louder.
    #[serde(default = "three")]
    pub speak_up_after: u32,
    /// Works whose people stand for this way.
    pub people: Vec<String>,
    /// Works that move one step up in everyone's priorities.
    #[serde(default)]
    pub boost: Vec<String>,
    /// Work speed per work, in percent.
    #[serde(default)]
    pub work_pct: BTreeMap<String, u32>,
    #[serde(default = "hundred")]
    pub research_pct: u32,
    /// Weight of event categories, in percent.
    #[serde(default)]
    pub event_pct: BTreeMap<String, u32>,
    /// Weight of request kinds (short ids), in percent.
    #[serde(default)]
    pub request_pct: BTreeMap<String, u32>,
}

fn parse_work(name: &str) -> Result<Work, String> {
    Work::parse(name).ok_or_else(|| format!("unknown work '{name}'"))
}

pub fn parse_direction(id: &str, json: &str) -> Result<DirectionDef, String> {
    let def: DirectionDef =
        serde_json::from_str(json).map_err(|e| format!("direction '{id}': {e}"))?;
    let bad = |d: String| format!("direction '{id}': {d}");
    if def.days == 0 || def.people.is_empty() {
        return Err(bad("needs days and people".into()));
    }
    for work in def
        .people
        .iter()
        .chain(&def.boost)
        .chain(def.work_pct.keys())
    {
        parse_work(work).map_err(bad)?;
    }
    for category in def.event_pct.keys() {
        if !CATEGORIES.contains(&category.as_str()) {
            return Err(bad(format!("unknown event category '{category}'")));
        }
    }
    let pcts = def
        .work_pct
        .values()
        .chain(def.event_pct.values())
        .chain(def.request_pct.values())
        .chain([&def.research_pct]);
    if pcts.into_iter().any(|p| !(10..=300).contains(p)) {
        return Err(bad("percentages must be between 10 and 300".into()));
    }
    Ok(def)
}

pub fn directions() -> &'static BTreeMap<String, DirectionDef> {
    static DEFS: OnceLock<BTreeMap<String, DirectionDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        SHIPPED
            .iter()
            .map(|(id, json)| {
                (
                    (*id).to_owned(),
                    parse_direction(id, json).expect("shipped direction JSON must be valid"),
                )
            })
            .collect()
    })
}

/// The direction that is running now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Active {
    pub id: String,
    pub started: u64,
    pub until: u64,
}

pub fn active_def(book: &RequestBook) -> Option<&'static DirectionDef> {
    book.direction
        .as_ref()
        .and_then(|a| directions().get(&a.id))
}

fn works(names: &[String]) -> Vec<Work> {
    names.iter().filter_map(|n| Work::parse(n)).collect()
}

/// Checks the direction part of a request file (conditions and effects it uses).
pub fn validate_condition(condition: &Condition) -> Result<(), String> {
    match condition {
        Condition::Seen { event, within_days }
            if !EVENTS.contains(&event.as_str()) || *within_days == 0 =>
        {
            Err(format!("seen: unknown event '{event}' or no days"))
        }
        Condition::Skilled { work, .. } => parse_work(work).map(drop),
        Condition::TraitAmong { traits } => {
            let named = |t: &String| {
                serde_json::from_value::<crate::core::people::Trait>(serde_json::Value::String(
                    t.clone(),
                ))
                .is_ok()
            };
            traits
                .iter()
                .find(|t| !named(t))
                .map_or(Ok(()), |t| Err(format!("unknown trait '{t}'")))
        }
        Condition::All { of } => of.iter().try_for_each(validate_condition),
        _ => Ok(()),
    }
}

pub fn validate_effect(effect: &Effect) -> Result<(), String> {
    let known = |id: &str| {
        directions()
            .contains_key(id)
            .then_some(())
            .ok_or_else(|| format!("unknown direction '{id}'"))
    };
    match effect {
        Effect::SetDirection { direction, lost } => {
            known(direction).and_then(|()| lost.iter().try_for_each(|l| known(l)))
        }
        Effect::IgnoreWay { direction } => known(direction),
        _ => Ok(()),
    }
}

/// Whether answering this kind starts a direction.
pub fn is_direction_kind(def: &RequestDef) -> bool {
    def.file
        .answers
        .iter()
        .flat_map(|a| &a.effects)
        .any(|e| matches!(e, Effect::SetDirection { .. }))
}

/// The way of the colonist who asks: the one a refusal leaves unheard.
fn asker_way(def: &RequestDef) -> Option<&str> {
    def.file
        .answers
        .iter()
        .flat_map(|a| &a.effects)
        .find_map(|e| match e {
            Effect::IgnoreWay { direction } => Some(direction.as_str()),
            _ => None,
        })
}

fn adults<'a>(camp: &'a Camp) -> impl Iterator<Item = &'a crate::core::camp::Colonist> {
    camp.colonists
        .iter()
        .filter(|c| c.prisoner.is_none() && c.child_until.is_none())
}

pub fn seen_within(camp: &Camp, event: &str, days: u32, now: u64) -> bool {
    camp.asks
        .seen
        .get(event)
        .is_some_and(|t| now.saturating_sub(*t) <= u64::from(days) * DAY)
}

pub fn skilled(camp: &Camp, work: &str, level: u32) -> bool {
    Work::parse(work).is_some_and(|w| adults(camp).any(|c| c.skill(w) >= level))
}

pub fn trait_among(camp: &Camp, names: &[String]) -> bool {
    let wanted: Vec<_> = names
        .iter()
        .filter_map(|n| {
            serde_json::from_value::<crate::core::people::Trait>(serde_json::Value::String(
                n.clone(),
            ))
            .ok()
        })
        .collect();
    adults(camp).any(|c| c.traits.iter().any(|t| wanted.contains(t)))
}

/// No direction runs and the last one ended at least `rest_days` ago.
pub fn free_to_ask(camp: &Camp, rest_days: u32, now: u64) -> bool {
    camp.asks.direction.is_none()
        && camp
            .asks
            .direction_ended
            .is_none_or(|t| now.saturating_sub(t) >= u64::from(rest_days) * DAY)
}

/// Notes what the colony went through, so a question can follow it: raids, deaths and hunger.
pub fn observe(camp: &mut Camp, now: u64) {
    let raid = camp
        .chronicle
        .iter()
        .filter(|e| e.what == What::Raid)
        .map(|e| e.at)
        .max();
    let death = camp.memorials.iter().map(|m| m.died).max();
    let hunger = adults(camp).any(|c| c.hunger < STARVING).then_some(now);
    for (event, at) in [("raid", raid), ("death", death), ("hunger", hunger)] {
        if let Some(at) = at {
            let seen = camp.asks.seen.entry(event.to_owned()).or_insert(0);
            *seen = (*seen).max(at);
        }
    }
}

fn mood_of(camp: &mut Camp, people: &[Work], thought: &ThoughtDef, now: u64) {
    for c in camp.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
        if people
            .iter()
            .any(|w| c.hired == Some(*w) || c.priorities.get(*w) == Some(1))
        {
            c.thoughts.add(thought, now, &c.traits);
        }
    }
}

/// A way was not chosen or not heard: its people mind, and louder each time.
pub fn upset(camp: &mut Camp, way: &str, now: u64) {
    let Some(def) = directions().get(way) else {
        return;
    };
    let times = camp.asks.ignored.entry(way.to_owned()).or_insert(0);
    *times += 1;
    let loud = *times >= def.speak_up_after;
    let people = works(&def.people);
    mood_of(camp, &people, &LOST, now);
    if loud {
        mood_of(camp, &people, &IGNORED, now);
    }
}

/// Starts `way` unless one runs already; the ways in `lost` are not chosen. Returns whether it started.
pub fn start(camp: &mut Camp, way: &str, lost: &[String], now: u64) -> bool {
    let Some(def) = directions().get(way) else {
        return false;
    };
    if camp.asks.direction.is_some() {
        return false;
    }
    camp.asks.direction = Some(Active {
        id: way.to_owned(),
        started: now,
        until: now + u64::from(def.days) * DAY,
    });
    camp.asks.ignored.remove(way);
    for other in lost {
        upset(camp, other, now);
    }
    true
}

fn end(camp: &mut Camp, now: u64) {
    camp.asks.direction = None;
    camp.asks.direction_ended = Some(now);
}

/// Ends the running direction before its time; the people who stood for it are upset.
pub fn end_early(camp: &mut Camp, player: u128, now: u64) -> Result<(), RequestError> {
    if !super::run::may_answer(camp, player) {
        return Err(RequestError::NotAllowed);
    }
    let def = active_def(&camp.asks).ok_or(RequestError::NothingToChange)?;
    let people = works(&def.people);
    mood_of(camp, &people, &CUT, now);
    end(camp, now);
    Ok(())
}

/// Each pass: a direction ends when its days are over.
pub fn step(camp: &mut Camp, now: u64) {
    observe(camp, now);
    if camp.asks.direction.as_ref().is_some_and(|d| now >= d.until) {
        end(camp, now);
    }
}

/// The refusal of a kind: the asker's way goes unheard.
pub fn ignore(camp: &mut Camp, way: &str, now: u64) {
    upset(camp, way, now);
}

/// A work priority one step higher (smaller) while a direction boosts the work.
pub fn boost(camp: &Camp, work: Work, priority: u8) -> u8 {
    match active_def(&camp.asks) {
        Some(def) if priority > 1 && works(&def.boost).contains(&work) => priority - 1,
        _ => priority,
    }
}

/// Work speed factor of the running direction.
pub fn work_speed(camp: &Camp, work: Work) -> f32 {
    let Some(def) = active_def(&camp.asks) else {
        return 1.0;
    };
    def.work_pct
        .iter()
        .find(|(name, _)| Work::parse(name) == Some(work))
        .map_or(1.0, |(_, pct)| *pct as f32 / 100.0)
}

/// Research speed in percent.
pub fn research_pct(camp: &Camp) -> u64 {
    active_def(&camp.asks).map_or(100, |d| u64::from(d.research_pct))
}

/// Weight factor of an event category.
pub fn event_scale(camp: &Camp, category: &str) -> f64 {
    active_def(&camp.asks)
        .and_then(|d| d.event_pct.get(category))
        .map_or(1.0, |pct| f64::from(*pct) / 100.0)
}

/// Weight factor of a request kind: the running direction's wish, and louder when the asker's way is ignored.
pub fn request_scale(camp: &Camp, def: &RequestDef) -> f64 {
    let wish = active_def(&camp.asks)
        .and_then(|d| d.request_pct.get(def.short_id()))
        .map_or(1.0, |pct| f64::from(*pct) / 100.0);
    let ignored = asker_way(def)
        .and_then(|w| camp.asks.ignored.get(w))
        .copied()
        .unwrap_or(0)
        .min(4);
    wish * (1.0 + 0.5 * f64::from(ignored))
}
