pub mod apiary;
pub mod beasts;
pub mod boss;
pub mod constructs;
pub mod cure;
pub mod dangers;
pub mod enderman;
pub mod events;
pub mod golems;
pub mod guano;
pub mod herds;
pub mod illagers;
pub mod pack;
pub mod pets;
pub mod phantom;
pub mod piglins;
pub mod predator;
pub mod risen;
pub mod seller;
pub mod traits;
pub mod ui_golems;
pub mod ui_pack;
pub mod undead_night;
pub mod water;
pub mod witch;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod mobs_tests;

use super::camp::{Camp, Colonist};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::{Counts, Line, Pos, Reason, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TAG_MAD: &str = "foundry.mad";
pub const TAG_HIVE: &str = "foundry.hive";
pub const TAG_HIVE_LOCKED: &str = "foundry.hive_locked";
pub const TAG_HELD: &str = "foundry.held";
pub const TAG_RISEN: &str = "foundry.risen";
pub const TAG_VISITOR: &str = "foundry.visitor";
pub const TAG_NEUTRAL: &str = "foundry.neutral";
pub const TAG_HOSTILE: &str = "foundry.hostile";
pub const TAG_LOOT: &str = "foundry.loot";
pub const TAG_OVERWORLD: &str = "foundry.overworld";
pub const TAG_PASSING: &str = "foundry.passing";
pub const TAG_NIGHTMARE: &str = "foundry.nightmare";
pub const TAG_EVENT: &str = "foundry.event";
/// An animal of a frenzied pack (the rampage event), until the frenzy passes.
pub const TAG_FRENZY: &str = "foundry.frenzy";
pub const TAG_RAID: &str = "foundry_raid";
pub const GUANO: &str = "foundry_settlements:guano";
pub const BOSS_REMAINS: &str = "foundry_settlements:boss_remains";
pub const WATER_LIFE_MAP: &str = "foundry_settlements:water_life";

pub const PET_CAT: ThoughtDef = ThoughtDef {
    key: "pet_cat",
    lang: "thought.foundry_settlements.pet_cat",
    en: "Cat about",
    raw: 2,
    span: 400,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const PET_PARROT: ThoughtDef = ThoughtDef {
    key: "pet_parrot",
    lang: "thought.foundry_settlements.pet_parrot",
    en: "Parrot company",
    raw: 1,
    span: 400,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const SAW_RISEN_FRIEND: ThoughtDef = ThoughtDef {
    key: "saw_risen_friend",
    lang: "thought.foundry_settlements.saw_risen_friend",
    en: "Saw a risen friend",
    raw: -6,
    span: 6 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const SLEEPLESS: ThoughtDef = ThoughtDef {
    key: "sleepless",
    lang: "thought.foundry_settlements.sleepless",
    en: "Sleepless",
    raw: -5,
    span: 400,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const OLD_DANGER_CLEARED: ThoughtDef = ThoughtDef {
    key: "old_danger_cleared",
    lang: "thought.foundry_settlements.old_danger_cleared",
    en: "Old danger cleared",
    raw: 4,
    span: 10 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const GREAT_BEAST_SLAIN: ThoughtDef = ThoughtDef {
    key: "great_beast_slain",
    lang: "thought.foundry_settlements.great_beast_slain",
    en: "Great beast slain",
    raw: 8,
    span: 10 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaterLife {
    School,
    Ink,
    Helper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GolemKind {
    Iron,
    Snow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GolemOrder {
    pub id: u32,
    pub kind: GolemKind,
    pub pos: Pos,
    pub done: bool,
}

impl Default for GolemOrder {
    fn default() -> Self {
        GolemOrder { id: 0, kind: GolemKind::Iron, pos: [0, 0, 0], done: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobEventKind {
    Rampage,
    Insanity,
    Migration,
    Sniffer,
    Undead,
}

impl MobEventKind {
    pub const ALL: [MobEventKind; 5] = [
        MobEventKind::Rampage,
        MobEventKind::Insanity,
        MobEventKind::Migration,
        MobEventKind::Sniffer,
        MobEventKind::Undead,
    ];

    pub fn key(self) -> &'static str {
        match self {
            MobEventKind::Rampage => "rampage",
            MobEventKind::Insanity => "insanity",
            MobEventKind::Migration => "migration",
            MobEventKind::Sniffer => "sniffer",
            MobEventKind::Undead => "undead",
        }
    }

    pub fn parse(s: &str) -> Option<MobEventKind> {
        MobEventKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActiveEventMob {
    pub uuid: u128,
    pub kind: MobEventKind,
    pub started: u64,
    pub until: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest: Option<Pos>,
    pub saw_night: bool,
}

impl Default for ActiveEventMob {
    fn default() -> Self {
        ActiveEventMob { uuid: 0, kind: MobEventKind::Rampage, started: 0, until: 0, dest: None, saw_night: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobEventClock {
    pub next_at: u64,
    pub count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forced: Option<MobEventKind>,
    /// A debug command asks for one pick now.
    #[serde(skip)]
    pub due: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<MobEventKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forced_raid_culture: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub last: BTreeMap<String, u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub active: Vec<ActiveEventMob>,
}

impl MobEventClock {
    pub fn is_empty(&self) -> bool {
        self.next_at == 0
            && self.count == 0
            && self.forced.is_none()
            && self.pending.is_none()
            && self.forced_raid_culture.is_none()
            && self.last.is_empty()
            && self.active.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DangerKind {
    Monument,
    TrialChambers,
    AncientCity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Danger {
    pub id: u32,
    pub kind: DangerKind,
    pub pos: Pos,
    pub cleared: bool,
    pub warned: bool,
}

impl Default for Danger {
    fn default() -> Self {
        Danger { id: 0, kind: DangerKind::Monument, pos: [0, 0, 0], cleared: false, warned: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub pack_animals: bool,
    pub caravan_animals: bool,
    pub predators: bool,
    pub fox_theft: bool,
    pub overworld_hoglins: bool,
    pub bat_guano: bool,
    pub fisher_water_life: bool,
    pub undead_rise: bool,
    pub undead_rise_percent: i32,
    pub undead_rise_after_hours: i32,
    pub undead_rise_cap: i32,
    pub sleepless_phantoms: bool,
    pub phantom_after_days: i32,
    pub enderman_theft_percent: i32,
    pub witch_trader: bool,
    pub golem_cap: i32,
    pub snow_golem_melts: bool,
    pub mob_events: bool,
    pub event_rampage: bool,
    pub event_insanity: bool,
    pub event_migration: bool,
    pub event_sniffer: bool,
    pub event_undead: bool,
    pub mob_event_days: i32,
    pub piglin_faction: bool,
    pub illager_raids: bool,
    pub old_dangers: bool,
    pub boss_remains: bool,
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Settings {
        Settings {
            pack_animals: r.pack_animals,
            caravan_animals: r.caravan_animals,
            predators: r.predators,
            fox_theft: r.fox_theft,
            overworld_hoglins: r.overworld_hoglins,
            bat_guano: r.bat_guano,
            fisher_water_life: r.fisher_water_life,
            undead_rise: r.undead_rise,
            undead_rise_percent: r.undead_rise_percent,
            undead_rise_after_hours: r.undead_rise_after_hours,
            undead_rise_cap: r.undead_rise_cap,
            sleepless_phantoms: r.sleepless_phantoms,
            phantom_after_days: r.phantom_after_days,
            enderman_theft_percent: r.enderman_theft_percent,
            witch_trader: r.witch_trader,
            golem_cap: r.golem_cap,
            snow_golem_melts: r.snow_golem_melts,
            mob_events: r.mob_events,
            event_rampage: r.event_rampage,
            event_insanity: r.event_insanity,
            event_migration: r.event_migration,
            event_sniffer: r.event_sniffer,
            event_undead: r.event_undead,
            mob_event_days: r.mob_event_days,
            piglin_faction: r.piglin_faction,
            illager_raids: r.illager_raids,
            old_dangers: r.old_dangers,
            boss_remains: r.boss_remains,
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&super::rules::Rules::default())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MobClick {
    OrderGolem { kind: GolemKind, pos: Pos },
    CancelGolem { id: u32 },
    PackLoad { uuid: u128, slot: u32, item: String },
    PackUnload { uuid: u128, slot: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    PumpkinPlaced { player: u128, pos: Pos, tick: u64 },
    BossKilled { kind: String, pos: Pos, killer: Option<u128>, killer_name: String },
    RisenDied { uuid: u128, pos: Pos },
    BlockStolen { pos: Pos, block: String },
    WitchProvoked { entity: u32 },
    PiglinKilled { killer: u128, brute: bool },
}

/// Whether a check that saves something from Peaceful runs on this tick. Sunrise asks mods about a despawn
/// before a mob's turn and then removes it in that turn all the same, so on Peaceful every tick counts.
pub fn peaceful_due(peaceful: bool, now: u64, every: u64) -> bool {
    peaceful || now % every == 0
}

pub(crate) fn plan(camp: &mut Camp, w: &dyn World, board: &mut Vec<Job>) {
    pack::plan(camp, w, board);
    apiary::plan(camp, w, board);
    guano::plan(camp, w, board);
    cure::plan(camp, w, board);
    golems::plan(camp, w, board);
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    pets::tick(camp, w, now);
    guano::tick(camp, w, now);
    beasts::tick(camp, w, now);
    risen::tick(camp, w, now);
    cure::tick(camp, w, now);
    phantom::tick(camp, w, now);
    golems::tick(camp, w, now);
    events::tick(camp, w, now);
    illagers::tick(camp, w, now);
    dangers::tick(camp, w, now);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    match &job.detail {
        Detail::PackHaul { .. } => pack::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::HiveHarvest { .. } => apiary::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::Cure { .. } => cure::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::RepairGolem { .. } | Detail::BuildGolem { .. } => golems::stage(camp, i, job, w, cargo, stages, reserved),
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::PackLoad { .. } | Action::PackUnload { .. } => pack::act(camp, i, w, action, now),
        Action::HiveHarvest { .. } | Action::BreedBees { .. } => apiary::act(camp, i, w, action, now),
        Action::CureMob { .. } => cure::act(camp, i, w, action, now),
        Action::RepairGolem { .. } | Action::BuildGolem { .. } => golems::act(camp, i, w, action, now),
        _ => Ok(true),
    }
}

pub fn action_target(action: &Action) -> Option<u64> {
    // Not the pack stages: they are done at the source and the store, with the animal led along.
    match action {
        Action::CureMob { target, .. } | Action::RepairGolem { target } => Some(*target),
        Action::BreedBees { pair, .. } => Some(pair[0]),
        _ => None,
    }
}

pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    match &job.key {
        JobKey::PackHaul { .. } => pack::permitted(camp, c, job),
        JobKey::HiveHarvest { .. } => apiary::permitted(camp, c, job),
        JobKey::Cure { .. } => cure::permitted(camp, c, job),
        JobKey::RepairGolem { .. } | JobKey::BuildGolem { .. } => golems::permitted(camp, c, job),
        _ => true,
    }
}

pub(crate) fn describe(job: &Job) -> Line {
    match &job.detail {
        Detail::PackHaul { .. } => pack::describe(job),
        Detail::HiveHarvest { .. } => apiary::describe(job),
        Detail::Cure { .. } => cure::describe(job),
        Detail::RepairGolem { .. } | Detail::BuildGolem { .. } => golems::describe(job),
        _ => Line::lit("?"),
    }
}

pub(crate) fn in_danger(camp: &Camp, p: Pos) -> bool {
    dangers::in_danger(camp, p)
}
