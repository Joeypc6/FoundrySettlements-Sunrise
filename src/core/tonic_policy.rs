//! DRUGS3 (#901): a settlement's named rules for who takes which tonic, and when.

use super::camp::{Camp, Colonist};
use super::timing::MC_DAY;
use super::tonics::{Class, Tonic, TonicState};
use super::{ColonistId, Line};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_POLICIES: usize = 12;
pub const MAX_NAME: usize = 24;
/// The longest "every N days".
pub const MAX_EVERY: u8 = 9;
pub const MAX_CARRY: u8 = 5;
/// The step of the mood and rest limits, in percent.
const LIMIT_STEP: u8 = 5;
/// Recreation (percent) under which a colonist takes something for fun, and one drawn to tonics does.
const DULL: f32 = 60.0;
const DRAWN: f32 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// A dependent colonist may take it before withdrawal sets in.
    pub dependence: bool,
    pub recreation: bool,
    /// Taken every so many days; 0: not on a schedule.
    pub every: u8,
    /// The schedule holds only while mood and rest are under these percentages; 100: always.
    pub mood_below: u8,
    pub rest_below: u8,
    /// Doses kept in the pack.
    pub carry: u8,
}

impl Default for Rule {
    fn default() -> Self {
        Rule { dependence: false, recreation: false, every: 0, mood_below: 100, rest_below: 100, carry: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    NoTonics,
    SocialOnly,
    Scheduled,
    PreventiveOnly,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::NoTonics, Preset::SocialOnly, Preset::Scheduled, Preset::PreventiveOnly];

    pub fn word(self) -> &'static str {
        match self {
            Preset::NoTonics => "no_tonics",
            Preset::SocialOnly => "social_only",
            Preset::Scheduled => "scheduled",
            Preset::PreventiveOnly => "preventive_only",
        }
    }

    fn line(self) -> Line {
        match self {
            Preset::NoTonics => line!("tonic.foundry_settlements.policy_none", "No Tonics"),
            Preset::SocialOnly => line!("tonic.foundry_settlements.policy_social", "Social Only"),
            Preset::Scheduled => line!("tonic.foundry_settlements.policy_scheduled", "Scheduled"),
            Preset::PreventiveOnly => line!("tonic.foundry_settlements.policy_preventive", "Preventive Only"),
        }
    }

    fn rules(self) -> BTreeMap<Tonic, Rule> {
        let mut rules: BTreeMap<Tonic, Rule> = BTreeMap::new();
        let feverbane = Rule { every: 2, ..Rule::default() };
        match self {
            Preset::NoTonics => {}
            Preset::SocialOnly => {
                for kind in Tonic::ALL.into_iter().filter(|k| k.class() == Class::Social) {
                    rules.insert(kind, Rule { dependence: true, recreation: true, ..Rule::default() });
                }
            }
            Preset::Scheduled => {
                rules.insert(Tonic::HearthAle, Rule { dependence: true, every: 1, ..Rule::default() });
                rules.insert(Tonic::BrimleafTea, Rule { dependence: true, every: 1, mood_below: 45, ..Rule::default() });
                rules.insert(Tonic::HazeRoll, Rule { dependence: true, every: 2, mood_below: 35, ..Rule::default() });
                rules.insert(Tonic::Feverbane, feverbane);
            }
            Preset::PreventiveOnly => {
                rules.insert(Tonic::Feverbane, feverbane);
            }
        }
        rules
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
    /// The players' name for a policy of their own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub rules: BTreeMap<Tonic, Rule>,
}

/// Why a colonist takes a dose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Dependence,
    Schedule,
    Recreation,
}

/// What a policy looks at.
pub struct Look<'a> {
    pub child: bool,
    pub abstains: bool,
    /// Drawn to tonics by a trait.
    pub drawn: bool,
    /// Percentages.
    pub mood: u8,
    pub rest: u8,
    pub fun: f32,
    /// An hour planned for work: nothing is taken for fun.
    pub working: bool,
    pub state: &'a TonicState,
    pub now: u64,
}

impl Policy {
    fn of_preset(id: u32, preset: Preset) -> Policy {
        Policy { id, preset: Some(preset), name: String::new(), rules: preset.rules() }
    }

    /// The dependent always get what they would die without.
    pub fn rule(&self, kind: Tonic) -> Rule {
        let rule = self.rules.get(&kind).copied().unwrap_or_default();
        Rule { dependence: rule.dependence || kind.permanent(), ..rule }
    }

    pub fn line(&self) -> Line {
        match self.preset {
            Some(p) => p.line(),
            None => line!("tonic.foundry_settlements.policy_named", "%s", self.name.clone()),
        }
    }

    /// The word a command names it by.
    pub fn word(&self) -> &str {
        match self.preset {
            Some(p) => p.word(),
            None => &self.name,
        }
    }

    /// Whether, and why, a colonist following it takes `kind` now.
    pub fn wants(&self, kind: Tonic, look: &Look) -> Option<Why> {
        let (rule, def, state) = (self.rule(kind), kind.def(), look.state);
        if kind.class() != Class::Medical && (look.child || look.abstains) {
            return None;
        }
        let since = state.since(kind, look.now);
        if rule.dependence && state.habit(kind).is_some_and(|h| h.dependent) && since.is_none_or(|t| t >= def.need / 10 * 9) {
            return Some(Why::Dependence);
        }
        if state.active(kind, look.now) {
            return None;
        }
        let due = rule.every > 0 && since.is_none_or(|t| t >= u64::from(rule.every) * MC_DAY);
        let low = |value: u8, limit: u8| limit >= 100 || value < limit;
        if due && low(look.mood, rule.mood_below) && low(look.rest, rule.rest_below) {
            return Some(Why::Schedule);
        }
        let dull = look.fun < if look.drawn { DRAWN } else { DULL };
        let sober = !state.doses.iter().any(|d| look.now < d.until && d.kind.class() == Class::Social);
        let rested = def.safe.is_some_and(|gap| since.is_none_or(|t| t >= gap));
        (rule.recreation && kind.class() == Class::Social && dull && sober && rested && !look.working).then_some(Why::Recreation)
    }
}

/// A settlement's policies: the presets, which can be changed and reset, then the players' own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyBook {
    pub list: Vec<Policy>,
    /// What a colonist without a policy of its own follows.
    pub default: u32,
    pub next: u32,
}

impl Default for PolicyBook {
    fn default() -> Self {
        let list: Vec<Policy> = (1..).zip(Preset::ALL).map(|(id, p)| Policy::of_preset(id, p)).collect();
        PolicyBook { next: list.len() as u32 + 1, list, default: 2 }
    }
}

impl PolicyBook {
    pub fn is_stock(&self) -> bool {
        *self == PolicyBook::default()
    }

    pub fn get(&self, id: u32) -> Option<&Policy> {
        self.list.iter().find(|p| p.id == id)
    }

    pub fn find(&self, word: &str) -> Option<&Policy> {
        self.list.iter().find(|p| p.word().eq_ignore_ascii_case(word))
    }

    /// Adds a copy of the default policy; `None` for a name that is taken or not a plain word, or a full book.
    pub fn add(&mut self, name: &str) -> Option<u32> {
        let plain = (1..=MAX_NAME).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
        if !plain || name.eq_ignore_ascii_case("default") || self.find(name).is_some() || self.list.len() >= MAX_POLICIES {
            return None;
        }
        let id = self.next;
        self.next += 1;
        let rules = self.get(self.default).map(|p| p.rules.clone()).unwrap_or_default();
        self.list.push(Policy { id, preset: None, name: name.to_owned(), rules });
        Some(id)
    }

    fn free_name(&self) -> String {
        (1..).map(|n| format!("custom_{n}")).find(|n| self.find(n).is_none()).unwrap_or_default()
    }

    fn after(&self, id: u32, back: bool) -> Option<u32> {
        let at = self.list.iter().position(|p| p.id == id)?;
        let next = if back { at.checked_sub(1)? } else { at + 1 };
        self.list.get(next).map(|p| p.id)
    }
}

/// One setting of one rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Dependence,
    Recreation,
    Every,
    MoodBelow,
    RestBelow,
    Carry,
}

impl Field {
    pub const ALL: [Field; 6] = [Field::Dependence, Field::Recreation, Field::Every, Field::MoodBelow, Field::RestBelow, Field::Carry];

    /// Whether the setting means anything for `kind`.
    pub fn fits(self, kind: Tonic) -> bool {
        match self {
            Field::Dependence => kind.class() != Class::Medical,
            Field::Recreation => kind.class() == Class::Social,
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TonicClick {
    /// The colonist's next policy, or following the default.
    Policy { id: ColonistId },
    /// Take a dose now.
    Take { id: ColonistId, kind: Tonic },
    Default { policy: u32 },
    Add,
    Delete { policy: u32 },
    Reset { policy: u32 },
    Rule { policy: u32, kind: Tonic, field: Field },
}

fn step(value: u8, by: u8, max: u8, back: bool) -> u8 {
    if back { value.saturating_sub(by) } else { value.saturating_add(by).min(max) }
}

impl Camp {
    pub fn tonic_policy_of(&self, c: &Colonist) -> &Policy {
        let book = &self.tonic_policies;
        c.tonics.policy.and_then(|id| book.get(id)).or_else(|| book.get(book.default)).unwrap_or(&book.list[0])
    }

    /// Gives a colonist a policy of its own; `None`: it follows the default.
    pub fn set_tonic_policy(&mut self, id: ColonistId, policy: Option<u32>) -> bool {
        if policy.is_some_and(|p| self.tonic_policies.get(p).is_none()) {
            return false;
        }
        let Some(i) = self.index(id) else { return false };
        self.colonists[i].tonics.policy = policy;
        true
    }

    pub fn set_default_tonic_policy(&mut self, policy: u32) -> bool {
        let known = self.tonic_policies.get(policy).is_some();
        if known {
            self.tonic_policies.default = policy;
        }
        known
    }

    pub fn delete_tonic_policy(&mut self, policy: u32) -> bool {
        let book = &mut self.tonic_policies;
        let before = book.list.len();
        book.list.retain(|p| p.id != policy || p.preset.is_some());
        if book.list.len() == before {
            return false;
        }
        if book.default == policy {
            book.default = PolicyBook::default().default;
        }
        for c in self.colonists.iter_mut().filter(|c| c.tonics.policy == Some(policy)) {
            c.tonics.policy = None;
        }
        true
    }

    /// Does what a click asks; a policy added is returned.
    pub fn click_tonic(&mut self, click: &TonicClick, back: bool) -> Option<u32> {
        match *click {
            TonicClick::Policy { id } => {
                let at = self.index(id)?;
                let book = &self.tonic_policies;
                let next = match self.colonists[at].tonics.policy {
                    None if back => book.list.last().map(|p| p.id),
                    None => book.list.first().map(|p| p.id),
                    Some(p) => book.after(p, back),
                };
                self.set_tonic_policy(id, next);
            }
            TonicClick::Take { id, kind } => {
                let now = self.rt.last_tick.unwrap_or(0);
                if let Err(why) = self.order_tonic(id, kind, now) {
                    self.rt.click_reply = Some(why.line());
                }
            }
            TonicClick::Default { policy } => {
                self.set_default_tonic_policy(policy);
            }
            TonicClick::Add => {
                let name = self.tonic_policies.free_name();
                return self.tonic_policies.add(&name);
            }
            TonicClick::Delete { policy } => {
                self.delete_tonic_policy(policy);
            }
            TonicClick::Reset { policy } => {
                let p = self.tonic_policies.list.iter_mut().find(|p| p.id == policy)?;
                p.rules = p.preset?.rules();
            }
            TonicClick::Rule { kind, field: Field::Dependence, .. } if kind.permanent() => {}
            TonicClick::Rule { policy, kind, field } => {
                let p = self.tonic_policies.list.iter_mut().find(|p| p.id == policy)?;
                let rule = p.rules.entry(kind).or_default();
                match field {
                    Field::Dependence => rule.dependence = !rule.dependence,
                    Field::Recreation => rule.recreation = !rule.recreation,
                    Field::Every => rule.every = step(rule.every, 1, MAX_EVERY, back),
                    Field::MoodBelow => rule.mood_below = step(rule.mood_below, LIMIT_STEP, 100, back),
                    Field::RestBelow => rule.rest_below = step(rule.rest_below, LIMIT_STEP, 100, back),
                    Field::Carry => rule.carry = step(rule.carry, 1, MAX_CARRY, back),
                }
            }
        }
        None
    }
}
