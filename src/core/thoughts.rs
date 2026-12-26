//! Timed mood thoughts (B-1): the colony sim's thought list on Foundry's mood scale. A thought is a mood
//! number with an expiry; same-key thoughts stack up to a limit, each stack worth a bit less; some
//! traits nullify a thought. Numbers are stored raw (as the wiki prints them) and multiplied by
//! [`SCALE`] where they are summed (-100..100 against the colony sim's 0..100).

use super::passions::Passion;
use super::people::Trait;
use super::rules::Rules;
use super::Line;
use serde::{Deserialize, Serialize};

/// Foundry mood is the colony sim's doubled (O1).
pub const SCALE: i32 = 2;
/// A the colony sim day is 60 000 ticks, a Foundry day 24 000.
pub const RW_TICKS: f32 = 0.4;
/// One Foundry day in ticks.
pub const DAY: u64 = 24_000;
/// Most thoughts a colonist keeps.
pub const MAX_THOUGHTS: usize = 64;
/// Stack multiplier of a def that names none [unsourced for the Thoughts page; the Social page's
/// opinion stack multiplier, colony-sim wiki "Social"].
pub const DEFAULT_MULT: f32 = 0.9;

/// What a thought is. `key` is the thought's name and `lang` its lang key
/// (`thought.foundry_settlements.<key>`).
pub struct ThoughtDef {
    pub key: &'static str,
    pub lang: &'static str,
    pub en: &'static str,
    /// The colony sim mood points (not yet scaled).
    pub raw: i32,
    /// Foundry ticks it lasts.
    pub span: u64,
    pub stack_limit: u8,
    pub stack_mult: f32,
    pub nullified_by: &'static [Trait],
}

/// Catharsis after a break: +40 for 3 days, stacking to 5 with diminishing returns
/// (colony-sim wiki "Thoughts": stack 5, multiplier 0.75). Totals 80/140/185/219/244.
pub const CATHARSIS: ThoughtDef = ThoughtDef {
    key: "catharsis",
    lang: "thought.foundry_settlements.catharsis",
    en: "Catharsis",
    raw: 40,
    span: 3 * DAY,
    stack_limit: 5,
    stack_mult: 0.75,
    nullified_by: &[],
};

/// Debug thought for `/foundry thought <name> slept_outside` ([Foundry choice]: raw -4, one day).
pub const SLEPT_OUTSIDE: ThoughtDef = ThoughtDef {
    key: "slept_outside",
    lang: "thought.foundry_settlements.slept_outside",
    en: "Slept outside",
    raw: -4,
    span: DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// How long a thermal thought is held between exposure checks (two social passes).
pub const THERMAL_SPAN: u64 = 400;

/// TS1-comfort: Cold ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const COLD: ThoughtDef = ThoughtDef {
    key: "cold",
    lang: "thought.foundry_settlements.cold",
    en: "Cold",
    raw: -2,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// TS1-comfort: Hot ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const HOT: ThoughtDef = ThoughtDef {
    key: "hot",
    lang: "thought.foundry_settlements.hot",
    en: "Hot",
    raw: -2,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// TS1-comfort: Freezing ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const FREEZING: ThoughtDef = ThoughtDef {
    key: "freezing",
    lang: "thought.foundry_settlements.freezing",
    en: "Freezing",
    raw: -10,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// TS1-comfort: Overheated ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const OVERHEATED: ThoughtDef = ThoughtDef {
    key: "overheated",
    lang: "thought.foundry_settlements.overheated",
    en: "Overheated",
    raw: -10,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// TS1-comfort: Slept in the cold ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const SLEPT_COLD: ThoughtDef = ThoughtDef {
    key: "slept_cold",
    lang: "thought.foundry_settlements.slept_cold",
    en: "Slept in the cold",
    raw: -2,
    span: DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// TS1-comfort: Slept in the heat ([Foundry choice]: magnitude computed from the degrees beyond comfort).
pub const SLEPT_HOT: ThoughtDef = ThoughtDef {
    key: "slept_hot",
    lang: "thought.foundry_settlements.slept_hot",
    en: "Slept in the heat",
    raw: -2,
    span: DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// LIGHT1: awake colonist in darkness (< light level 4) without a carried light.
pub const IN_DARKNESS: ThoughtDef = ThoughtDef {
    key: "in_darkness",
    lang: "thought.foundry_settlements.in_darkness",
    en: "In darkness",
    raw: -5,
    span: super::lights::DARKNESS_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const BROWNOUT_DARKNESS: ThoughtDef = ThoughtDef {
    key: "brownout_darkness",
    lang: "thought.foundry_settlements.brownout_darkness",
    en: "Power brownout (darkness)",
    raw: -4,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const BROWNOUT_FOOD_RISK: ThoughtDef = ThoughtDef {
    key: "brownout_food_risk",
    lang: "thought.foundry_settlements.brownout_food_risk",
    en: "Power brownout (food spoiling)",
    raw: -6,
    span: THERMAL_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// PASS2: how long a work mood lasts after confirmed work (one in-game hour).
pub const WORK_SPAN: u64 = DAY / 24;
/// A longer break than this between dull jobs ends the streak.
pub const DULL_GAP: u64 = 2 * WORK_SPAN;

pub const PASSION_INTERESTED: ThoughtDef = ThoughtDef {
    key: "passion_interested",
    lang: "thought.foundry_settlements.passion_interested",
    en: "Enjoying the work",
    raw: 2,
    span: WORK_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const PASSION_BURNING: ThoughtDef = ThoughtDef {
    key: "passion_burning",
    lang: "thought.foundry_settlements.passion_burning",
    en: "Burning passion at work",
    raw: 4,
    span: WORK_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const DULL_WORK: ThoughtDef = ThoughtDef {
    key: "dull_work",
    lang: "thought.foundry_settlements.dull_work",
    en: "Long hours of dull work",
    raw: -2,
    span: WORK_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const ASH_OUTDOORS: ThoughtDef = ThoughtDef {
    key: "ash_outdoors",
    lang: "thought.foundry_settlements.ash_outdoors",
    en: "Out in the toxic ash",
    raw: -5,
    span: super::camp::SOCIAL_EVERY * 2,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const ASH_SICKNESS: ThoughtDef = ThoughtDef {
    key: "ash_sickness",
    lang: "thought.foundry_settlements.ash_sickness",
    en: "Sick from breathing ash",
    raw: -4,
    span: super::camp::SOCIAL_EVERY * 2,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const CURSED: ThoughtDef = ThoughtDef {
    key: "cursed",
    lang: "thought.foundry_settlements.cursed",
    en: "Under a curse",
    raw: -5,
    span: DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const WAR_MACHINE_DREAD: ThoughtDef = ThoughtDef {
    key: "war_machine_dread",
    lang: "thought.foundry_settlements.war_machine_dread",
    en: "A Dread Spire drones nearby",
    raw: -5,
    span: DAY / 4,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// Every def the engine can name by key (lanes add theirs here).
pub const KNOWN: &[&ThoughtDef] = &[
    &CATHARSIS,
    &SLEPT_OUTSIDE,
    &super::icebox::NO_ICE,
    &super::icebox::REMAINS,
    &COLD,
    &HOT,
    &FREEZING,
    &OVERHEATED,
    &SLEPT_COLD,
    &SLEPT_HOT,
    &ASH_OUTDOORS,
    &ASH_SICKNESS,
    &CURSED,
    &WAR_MACHINE_DREAD,
    &super::quests::MAST_DREAD,
    &IN_DARKNESS,
    &BROWNOUT_DARKNESS,
    &BROWNOUT_FOOD_RISK,
    &PASSION_INTERESTED,
    &PASSION_BURNING,
    &DULL_WORK,
    &super::jail::EXECUTED_GUILTY,
    &super::jail::EXECUTED_INNOCENT,
    &super::jail::COLONIST_EXECUTED,
    &super::jail::PRISONER_SOLD,
    &super::jail::PRISONER_RELEASED,
    &super::jail::WAS_IMPRISONED,
    &super::jail::COLONIST_ESCAPED,
    &super::jail::TRAVELER_ARRESTED,
    &super::death_thoughts::COLONIST_DIED,
    &super::death_thoughts::WITNESSED_ALLY_DEATH,
    &super::death_thoughts::WITNESSED_OUTSIDER_DEATH,
    &super::death_thoughts::WITNESSED_FAMILY_DEATH,
    &super::death_thoughts::MY_FRIEND_DIED,
    &super::death_thoughts::MY_RIVAL_DIED,
    &super::death_thoughts::MY_LOVER_DIED,
    &super::death_thoughts::MY_FAMILY_DIED,
    &super::death_thoughts::TRAVELER_DIED,
    &super::death_thoughts::COLONIST_LOST,
    &super::death_thoughts::RESCUED,
    &super::death_thoughts::MY_FRIEND_LOST,
    &super::death_thoughts::MY_RIVAL_LOST,
    &super::death_thoughts::COLONIST_BANISHED,
    &super::death_thoughts::ORGAN_HARVESTED_COLONY,
    &super::death_thoughts::ORGAN_HARVESTED_MINE,
    &super::death_thoughts::ENJOYED_OPERATION,
    &super::death_thoughts::HELD_OFF_RAID,
    &super::death_thoughts::RAIDERS_BROKE_US,
    &super::death_thoughts::RAID_PAID_OFF,
    &super::death_thoughts::RAID_FAILED,
    &super::kidnap::KIDNAPPED_COLONIST,
    &super::kidnap::KIDNAPPED_FRIEND,
    &super::kidnap::HOME_COLONIST,
    &super::kidnap::HOME_FRIEND,
    &super::captive_thoughts::KIDNAPPED_FAMILY,
    &super::captive_thoughts::KIDNAPPED_LOVER,
    &super::captive_thoughts::HOME_FAMILY,
    &super::captive_thoughts::HOME_LOVER,
    &super::captive_thoughts::RESCUED_FROM_CAPTIVITY,
    &super::captive_thoughts::TURNED_COLONIST,
    &super::captive_thoughts::TURNED_FRIEND,
    &super::captive_thoughts::TURNED_FAMILY,
    &super::captive_thoughts::TURNED_LOVER,
    &super::corpses::OBSERVED_CORPSE,
    &super::corpses::OBSERVED_ROTTING_CORPSE,
    &super::corpses::AWFUL_ROT_STINK,
    &super::part_spoil::CARRYING_ROT,
    &super::part_spoil::ROT_STINK,
    &super::infest::DEFEATED_INFESTATION,
    &super::mobs::PET_CAT,
    &super::mobs::PET_PARROT,
    &super::mobs::SAW_RISEN_FRIEND,
    &super::mobs::SLEEPLESS,
    &super::mobs::OLD_DANGER_CLEARED,
    &super::mobs::GREAT_BEAST_SLAIN,
    &super::kinship::BROKE_UP,
    &super::social_events::ENGAGED,
    &super::social_events::PROPOSAL_REFUSED,
    &super::social_events::JUST_MARRIED,
    &super::social_events::WEDDING_GUEST,
    &super::social_events::PARTY_GUEST,
    &super::social_events::FAREWELL,
    &super::social_events::TENDER_NIGHT,
    &super::social_events::BETRAYED,
    &super::social_events::DIVORCED,
    &super::social_events::WON_BRAWL,
    &super::social_events::LOST_BRAWL,
    &super::revival::BACK_FROM_THE_DEAD,
    &super::revival::REVIVED_LOVED_ONE,
    &super::food::ATE_RAW_FOOD,
    &super::animals::bond::BONDED_MASTER,
    &super::animals::bond::BONDED_NOT_MASTER,
    &super::animals::bond::BONDED_ANIMAL_DIED,
    &super::animals::bond::BONDED_ANIMAL_LOST,
    &super::animals::bond::NUZZLED,
    &super::colonist_requests::run::KEPT,
    &super::colonist_requests::run::BROKEN,
    &super::colonist_requests::run::REFUSED,
    super::colonist_requests::direction::THOUGHTS[0],
    super::colonist_requests::direction::THOUGHTS[1],
    super::colonist_requests::direction::THOUGHTS[2],
    &super::diet::ATE_FORBIDDEN,
];

pub fn find(key: &str) -> Option<&'static ThoughtDef> {
    KNOWN.iter().copied().find(|d| d.key == key)
}

/// Shipped thoughts that events hand out by name, with their own strength and length: only the name is kept here.
const NAMED: [(&str, &str, &str); 6] = [
    ("saw_night_lights", "thought.foundry_settlements.saw_night_lights", "Saw the night lights"),
    ("attended_feast", "thought.foundry_settlements.attended_feast", "Attended colony feast"),
    ("crafted_masterwork", "thought.foundry_settlements.crafted_masterwork", "Crafted a masterwork"),
    ("colony_milestone", "thought.foundry_settlements.colony_milestone", "Colony milestone"),
    ("eerie_hum", "thought.foundry_settlements.eerie_hum", "Dread hum"),
    ("calm_wind", "thought.foundry_settlements.calm_wind", "Soothing hum"),
];

fn default_mult() -> f32 {
    DEFAULT_MULT
}

/// One thought a colonist has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thought {
    pub key: String,
    pub raw: i32,
    /// It no longer counts from this tick on.
    pub until: u64,
    /// Whoever it is about (a colonist id).
    #[serde(default)]
    pub source: Option<u32>,
    /// What each further stack of its key is worth relative to the one before.
    #[serde(default = "default_mult")]
    pub mult: f32,
}

impl Thought {
    pub(crate) fn active(&self, now: u64) -> bool {
        self.until > now
    }
}

/// First and latest job of an unbroken run without a passion.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DullStreak {
    pub since: u64,
    pub last: u64,
}

/// A colonist's thoughts, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThoughtBook {
    #[serde(default)]
    pub list: Vec<Thought>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dull: Option<DullStreak>,
}

fn nullified(def_traits: &[Trait], traits: &[Trait]) -> bool {
    def_traits.iter().any(|n| traits.iter().any(|t| t.canonical() == n.canonical()))
}

impl ThoughtBook {
    /// Adds a def's thought unless one of the colonist's traits nullifies it. Returns whether it was added.
    pub fn add(&mut self, def: &ThoughtDef, now: u64, traits: &[Trait]) -> bool {
        self.add_def(def, def.raw, now, traits, None)
    }

    /// Like [`add`](Self::add) with a value of the caller's and a person it is about.
    pub fn add_def(&mut self, def: &ThoughtDef, raw: i32, now: u64, traits: &[Trait], source: Option<u32>) -> bool {
        if nullified(def.nullified_by, traits) {
            return false;
        }
        self.add_raw(def.key, raw, def.span, def.stack_limit, def.stack_mult, now, source);
        true
    }

    /// A thought with a computed value (room impressiveness and the like).
    #[allow(clippy::too_many_arguments)]
    pub fn add_raw(&mut self, key: &str, raw: i32, span: u64, stack_limit: u8, stack_mult: f32, now: u64, source: Option<u32>) {
        self.list.push(Thought { key: key.to_owned(), raw, until: now + span, source, mult: stack_mult });
        // Past the limit the oldest of the key falls off (expired ones first).
        let limit = usize::from(stack_limit.max(1));
        loop {
            let same: Vec<usize> = (0..self.list.len()).filter(|&i| self.list[i].key == key).collect();
            if same.len() <= limit {
                break;
            }
            let drop = same.iter().copied().find(|&i| !self.list[i].active(now)).unwrap_or(same[0]);
            self.list.remove(drop);
        }
        while self.list.len() > MAX_THOUGHTS {
            let drop = self.list.iter().position(|t| !t.active(now)).unwrap_or(0);
            self.list.remove(drop);
        }
    }

    /// PASS2: the mood of one confirmed job, by the colonist's passion for its skill.
    pub fn on_work(&mut self, passion: Passion, rules: &Rules, now: u64, traits: &[Trait]) {
        let (def, raw) = match passion {
            Passion::Interested => (&PASSION_INTERESTED, rules.mood_passion_interested),
            Passion::Burning => (&PASSION_BURNING, rules.mood_passion_burning),
            Passion::None => {
                let since = self.dull.filter(|d| now.saturating_sub(d.last) <= DULL_GAP).map_or(now, |d| d.since);
                self.dull = Some(DullStreak { since, last: now });
                let after = rules.passion_dull_after_hours.max(0) as u64 * (DAY / 24);
                if after > 0 && rules.mood_dull_work != 0 && now.saturating_sub(since) >= after {
                    self.add_def(&DULL_WORK, rules.mood_dull_work, now, traits, None);
                }
                return;
            }
        };
        self.dull = None;
        self.list.retain(|t| ![PASSION_INTERESTED.key, PASSION_BURNING.key, DULL_WORK.key].contains(&t.key.as_str()));
        if raw != 0 {
            self.add_def(def, raw, now, traits, None);
        }
    }

    /// Drops what has expired.
    pub fn prune(&mut self, now: u64) {
        self.list.retain(|t| t.active(now));
    }

    /// Foundry mood points: per key the n-th active stack is worth `raw x mult^(n-1)`; the sum is
    /// multiplied by [`SCALE`]. A trait that nullifies a thought's key also removes it here.
    pub fn total(&self, now: u64, traits: &[Trait]) -> i32 {
        let mut sum = 0.0f32;
        for (i, t) in self.list.iter().enumerate().filter(|(_, t)| t.active(now)) {
            if find(&t.key).is_some_and(|d| nullified(d.nullified_by, traits)) {
                continue;
            }
            let n = self.list[..i].iter().filter(|o| o.key == t.key && o.active(now)).count();
            sum += t.raw as f32 * t.mult.powi(n as i32);
        }
        (sum * SCALE as f32).round() as i32
    }

    /// One info line per active thought, with its Foundry points ("Slept outside: -8").
    pub fn lines(&self, now: u64) -> Vec<(Line, i32)> {
        self.list
            .iter()
            .enumerate()
            .filter(|(_, t)| t.active(now))
            .map(|(i, t)| {
                let n = self.list[..i].iter().filter(|o| o.key == t.key && o.active(now)).count();
                let value = (t.raw as f32 * t.mult.powi(n as i32) * SCALE as f32).round() as i32;
                let name = match find(&t.key) {
                    Some(d) => Line::new(d.lang, d.en),
                    None => NAMED
                        .iter()
                        .find(|n| n.0 == t.key)
                        .map_or_else(|| Line::lit(t.key.clone()), |n| Line::new(n.1, n.2)),
                };
                (name, value)
            })
            .collect()
    }
}

#[cfg(test)]
mod named_tests {
    use super::*;

    #[test]
    fn thoughts_handed_out_by_events_are_named_not_shown_as_ids() {
        for (key, lang, _) in NAMED {
            let mut book = ThoughtBook::default();
            book.add_raw(key, 4, DAY, 1, DEFAULT_MULT, 0, None);
            assert_eq!(book.lines(0)[0].0.key, lang);
        }
    }
}
