//! Request kinds as data files (`data/<ns>/foundry_requests/*.json`): the condition, who asks, the answers and their effects.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

pub const SHIPPED: [(&str, &str); 16] = [
    ("foundry_settlements:wood_inside", include_str!("../../../data/foundry_settlements/foundry_requests/wood_inside.json")),
    ("foundry_settlements:wood_outside", include_str!("../../../data/foundry_settlements/foundry_requests/wood_outside.json")),
    ("foundry_settlements:mine", include_str!("../../../data/foundry_settlements/foundry_requests/mine.json")),
    ("foundry_settlements:haul_hut", include_str!("../../../data/foundry_settlements/foundry_requests/haul_hut.json")),
    ("foundry_settlements:stop_food_tired", include_str!("../../../data/foundry_settlements/foundry_requests/stop_food_tired.json")),
    ("foundry_settlements:stop_food_sick", include_str!("../../../data/foundry_settlements/foundry_requests/stop_food_sick.json")),
    ("foundry_settlements:stop_food_raw", include_str!("../../../data/foundry_settlements/foundry_requests/stop_food_raw.json")),
    ("foundry_settlements:food_source", include_str!("../../../data/foundry_settlements/foundry_requests/food_source.json")),
    ("foundry_settlements:cook_hut", include_str!("../../../data/foundry_settlements/foundry_requests/cook_hut.json")),
    ("foundry_settlements:second_forge", include_str!("../../../data/foundry_settlements/foundry_requests/second_forge.json")),
    ("foundry_settlements:second_workshop", include_str!("../../../data/foundry_settlements/foundry_requests/second_workshop.json")),
    ("foundry_settlements:second_tailor", include_str!("../../../data/foundry_settlements/foundry_requests/second_tailor.json")),
    ("foundry_settlements:more_beds", include_str!("../../../data/foundry_settlements/foundry_requests/more_beds.json")),
    ("foundry_settlements:hospital_bed", include_str!("../../../data/foundry_settlements/foundry_requests/hospital_bed.json")),
    ("foundry_settlements:bigger_store", include_str!("../../../data/foundry_settlements/foundry_requests/bigger_store.json")),
    ("foundry_settlements:craft_template", include_str!("../../../data/foundry_settlements/foundry_requests/craft_template.json")),
];

pub const KNOWN_CONDITIONS: [&str; 11] = ["signal", "colonists_at_least", "building_below", "all", "seen", "wealth_at_least", "skilled", "trait_among", "no_direction", "can_hire", "can_upgrade"];
pub const KNOWN_EFFECTS: [&str; 13] = ["mood", "set_wood", "set_mine", "mine_spot", "set_direction", "ignore_way", "forbid_food", "allow_food", "open_build", "prioritize", "hire", "upgrade", "set_craft"];
pub const KNOWN_GOALS: [&str; 7] = ["building_count", "colonists_at_least", "staffed_building", "building_tier", "workers", "beds", "storage"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// A planner elsewhere in the colony raised this named reason lately.
    Signal { name: String },
    ColonistsAtLeast { n: u32 },
    BuildingBelow { building: String, count: u32 },
    All { of: Vec<Condition> },
    /// A raid, a death or hunger happened within the days (`direction::EVENTS`).
    Seen { event: String, within_days: u32 },
    WealthAtLeast { n: u32 },
    /// Some adult has this work at the level.
    Skilled { work: String, level: u32 },
    /// Some adult has one of these traits.
    TraitAmong { traits: Vec<String> },
    /// No direction runs and the last one ended `rest_days` ago.
    NoDirection { rest_days: u32 },
    /// A free adult could take a post of `work` in a hut with room.
    CanHire { work: String },
    /// A hut of `building` could be upgraded now.
    CanUpgrade { building: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    #[default]
    Asker,
    All,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// A thought from `thoughts::KNOWN` for the asker or every colonist.
    Mood { thought: String, #[serde(default)] who: Who },
    SetWood { scope: String, answer: String },
    SetMine { answer: String },
    /// Opens the mine-zone tool for the answering player.
    MineSpot {},
    /// Starts a direction; the `lost` ways are not chosen and their people mind.
    SetDirection { direction: String, #[serde(default)] lost: Vec<String> },
    /// The way of the asker goes unheard.
    IgnoreWay { direction: String },
    /// Takes the food the request is about off the colony's eating list.
    ForbidFood {},
    /// Puts it back.
    AllowFood {},
    /// Opens the build tool on a build menu entry (`hut:smith`, `block:minecraft:chest`) for the answering player.
    OpenBuild { entry: String },
    /// Open and future orders of the building go first until the promise ends.
    Prioritize { building: String },
    /// The best free colonist takes a post of `work`.
    Hire { work: String },
    /// Orders the next level of the lowest hut of `building`.
    Upgrade { building: String },
    /// Remembers or revokes permission to craft the request's subject item.
    SetCraft { answer: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Goal {
    /// `extra` more huts of the building than stood when the promise was made.
    BuildingCount { building: String, extra: u32 },
    ColonistsAtLeast { n: u32 },
    /// `extra` more huts of the building that have a worker.
    StaffedBuilding { building: String, extra: u32 },
    /// The highest hut of the building gains `extra` levels.
    BuildingTier { building: String, extra: u8 },
    /// `extra` more colonists hired for the work.
    Workers { work: String, extra: u32 },
    /// `extra` more beds colonists sleep in.
    Beds { extra: u32 },
    /// `extra` more chests or barrels in the stockpile.
    Storage { extra: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseDef {
    pub goal: Goal,
    pub days: u32,
    pub text_key: String,
    #[serde(default)]
    pub kept: Vec<Effect>,
    #[serde(default)]
    pub broken: Vec<Effect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    Accept,
    Later,
    Never,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerDef {
    pub id: String,
    pub kind: AnswerKind,
    pub label_key: String,
    pub outcome_key: String,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub promise: Option<PromiseDef>,
    /// The answer is offered only while this holds (another way to meet the need).
    #[serde(default)]
    pub when: Option<Condition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asker {
    /// Work keys whose hired colonists ask first.
    #[serde(default)]
    pub works: Vec<String>,
    /// Anyone may ask when none of those works is staffed.
    #[serde(default = "yes")]
    pub fallback_any: bool,
}

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestFile {
    pub asker: Asker,
    pub condition: Condition,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default)]
    pub cooldown_days: u32,
    /// An open request goes away by itself once its condition no longer holds.
    #[serde(default)]
    pub ends_when_gone: bool,
    pub text_key: String,
    pub reason_key: String,
    pub answers: Vec<AnswerDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestDef {
    pub id: String,
    pub file: RequestFile,
}

impl RequestDef {
    pub fn short_id(&self) -> &str {
        self.id.strip_prefix("foundry_settlements:").unwrap_or(&self.id)
    }

    pub fn answer(&self, id: &str) -> Option<&AnswerDef> {
        self.file.answers.iter().find(|a| a.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    InvalidJson { id: String, detail: String },
    UnknownCondition { id: String, name: String },
    UnknownEffect { id: String, name: String },
    UnknownGoal { id: String, name: String },
    Validation { id: String, detail: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::InvalidJson { id, detail } => write!(f, "request '{id}': invalid JSON: {detail}"),
            LoadError::UnknownCondition { id, name } => write!(f, "request '{id}': unknown condition '{name}' (known: {})", KNOWN_CONDITIONS.join(", ")),
            LoadError::UnknownEffect { id, name } => write!(f, "request '{id}': unknown effect '{name}' (known: {})", KNOWN_EFFECTS.join(", ")),
            LoadError::UnknownGoal { id, name } => write!(f, "request '{id}': unknown goal '{name}' (known: {})", KNOWN_GOALS.join(", ")),
            LoadError::Validation { id, detail } => write!(f, "request '{id}': {detail}"),
        }
    }
}

impl std::error::Error for LoadError {}

fn type_names(value: &serde_json::Value, key: &str, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(name) = map.get(key).and_then(|v| v.as_str()) {
                out.push(name.to_owned());
            }
            map.values().for_each(|v| type_names(v, key, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| type_names(v, key, out)),
        _ => {}
    }
}

/// Every `type` under `effects`, `promise.goal` and `condition`, so each unknown name is reported by what it is.
fn check_names(id: &str, raw: &serde_json::Value) -> Result<(), LoadError> {
    let mut conditions = Vec::new();
    if let Some(c) = raw.get("condition") {
        type_names(c, "type", &mut conditions);
    }
    if let Some(name) = conditions.into_iter().find(|n| !KNOWN_CONDITIONS.contains(&n.as_str())) {
        return Err(LoadError::UnknownCondition { id: id.to_owned(), name });
    }
    for answer in raw.get("answers").and_then(|a| a.as_array()).into_iter().flatten() {
        let mut whens = Vec::new();
        if let Some(when) = answer.get("when") {
            type_names(when, "type", &mut whens);
        }
        if let Some(name) = whens.into_iter().find(|n| !KNOWN_CONDITIONS.contains(&n.as_str())) {
            return Err(LoadError::UnknownCondition { id: id.to_owned(), name });
        }
        let mut effects = Vec::new();
        let mut goals = Vec::new();
        if let Some(list) = answer.get("effects") {
            type_names(list, "type", &mut effects);
        }
        if let Some(promise) = answer.get("promise") {
            for list in ["kept", "broken"].iter().filter_map(|k| promise.get(*k)) {
                type_names(list, "type", &mut effects);
            }
            if let Some(goal) = promise.get("goal") {
                type_names(goal, "type", &mut goals);
            }
        }
        if let Some(name) = effects.into_iter().find(|n| !KNOWN_EFFECTS.contains(&n.as_str())) {
            return Err(LoadError::UnknownEffect { id: id.to_owned(), name });
        }
        if let Some(name) = goals.into_iter().find(|n| !KNOWN_GOALS.contains(&n.as_str())) {
            return Err(LoadError::UnknownGoal { id: id.to_owned(), name });
        }
    }
    Ok(())
}

fn validate_effect(effect: &Effect) -> Result<(), String> {
    use crate::core::wood_permission as wood;
    match effect {
        Effect::Mood { thought, .. } if crate::core::thoughts::find(thought).is_none() => Err(format!("unknown thought '{thought}'")),
        Effect::SetWood { scope, answer } => {
            wood::Scope::parse(scope).ok_or_else(|| format!("unknown wood scope '{scope}'"))?;
            wood::Answer::parse(answer).map(drop).ok_or_else(|| format!("unknown wood answer '{answer}'"))
        }
        Effect::SetMine { answer } => crate::core::mine_ask::Answer::parse(answer).map(drop).ok_or_else(|| format!("unknown mine answer '{answer}'")),
        Effect::Hire { work } if crate::core::Work::parse(work).is_none() => Err(format!("unknown work '{work}'")),
        Effect::OpenBuild { entry } if entry.trim().is_empty() => Err("open_build needs an entry".into()),
        Effect::SetCraft { answer } if !matches!(answer.as_str(), "allow" | "deny" | "revoke") => Err(format!("unknown craft answer '{answer}'")),
        other => super::direction::validate_effect(other),
    }
}

pub fn parse(id: &str, json: &str) -> Result<RequestDef, LoadError> {
    let bad = |detail: String| LoadError::Validation { id: id.to_owned(), detail };
    if id.trim().is_empty() {
        return Err(bad("request id must not be empty".into()));
    }
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| LoadError::InvalidJson { id: id.to_owned(), detail: e.to_string() })?;
    check_names(id, &raw)?;
    let file: RequestFile = serde_json::from_value(raw).map_err(|e| LoadError::InvalidJson { id: id.to_owned(), detail: e.to_string() })?;
    if !file.weight.is_finite() || file.weight < 0.0 {
        return Err(bad("weight must be finite and >= 0".into()));
    }
    for key in [&file.text_key, &file.reason_key] {
        if key.trim().is_empty() {
            return Err(bad("text_key and reason_key must not be empty".into()));
        }
    }
    super::direction::validate_condition(&file.condition).map_err(bad)?;
    for work in &file.asker.works {
        if crate::core::Work::parse(work).is_none() {
            return Err(bad(format!("asker work '{work}' is unknown")));
        }
    }
    if file.answers.is_empty() {
        return Err(bad("answers must not be empty".into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for answer in &file.answers {
        if answer.id.trim().is_empty() || !seen.insert(answer.id.as_str()) {
            return Err(bad(format!("answer id '{}' is empty or repeated", answer.id)));
        }
        if answer.promise.is_some() && answer.kind != AnswerKind::Accept {
            return Err(bad(format!("answer '{}': only an accept answer may start a promise", answer.id)));
        }
        let promise_effects = answer.promise.iter().flat_map(|p| p.kept.iter().chain(&p.broken));
        for effect in answer.effects.iter().chain(promise_effects) {
            validate_effect(effect).map_err(|d| bad(format!("answer '{}': {d}", answer.id)))?;
        }
        if answer.promise.as_ref().is_some_and(|p| p.days == 0) {
            return Err(bad(format!("answer '{}': promise days must be at least 1", answer.id)));
        }
    }
    for kind in [AnswerKind::Accept, AnswerKind::Later, AnswerKind::Never] {
        if !file.answers.iter().any(|a| a.kind == kind) {
            return Err(bad(format!("answers need one of kind {kind:?}")));
        }
    }
    Ok(RequestDef { id: id.to_owned(), file })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Registry {
    defs: BTreeMap<String, RequestDef>,
}

impl Registry {
    pub fn shipped() -> Registry {
        let mut reg = Registry::default();
        for (id, json) in SHIPPED.into_iter().chain(super::direction::REQUESTS) {
            reg.insert(parse(id, json).expect("shipped request JSON must be valid"));
        }
        reg
    }

    pub fn insert(&mut self, def: RequestDef) {
        self.defs.insert(def.id.clone(), def);
    }

    pub fn add_craft_item(&mut self, item: &str) -> Option<String> {
        let template = self.get("foundry_settlements:craft_template")?.clone();
        let id = craft_kind(item);
        let mut def = template;
        def.id = id.clone();
        def.file.weight = 1.0;
        def.file.condition = Condition::Signal { name: id.clone() };
        self.insert(def);
        Some(id)
    }

    pub fn load_json(&mut self, id: &str, json: &str) -> Result<(), LoadError> {
        self.insert(parse(id, json)?);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&RequestDef> {
        self.defs.get(id).or_else(|| {
            let bare = id.strip_prefix("minecraft:").unwrap_or(id);
            self.defs.values().find(|d| d.short_id().eq_ignore_ascii_case(bare))
        })
    }

    pub fn all(&self) -> impl Iterator<Item = &RequestDef> {
        self.defs.values()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

pub fn craft_kind(item: &str) -> String {
    let encoded = item.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!("foundry_settlements:craft_{encoded}")
}

pub fn craft_item(kind: &str) -> Option<String> {
    let encoded = kind.strip_prefix("foundry_settlements:craft_")?;
    if encoded.is_empty() || encoded.len() % 2 != 0 {
        return None;
    }
    let bytes = (0..encoded.len()).step_by(2).map(|i| u8::from_str_radix(&encoded[i..i + 2], 16).ok()).collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok().filter(|item| item.contains(':'))
}

/// `mymod:foundry_requests/forge.json` becomes `mymod:forge`.
pub fn resource_to_id(namespace: &str, path: &str) -> Option<String> {
    let trimmed = path.strip_prefix("foundry_requests/")?.strip_suffix(".json")?;
    (!trimmed.is_empty()).then(|| format!("{namespace}:{trimmed}"))
}
