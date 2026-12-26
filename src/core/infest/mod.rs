//! Infestations (specs/INFESTATION.md): shared save types and dispatch into one file per slice (I0).

pub mod clear;
pub mod event;
pub mod hive;
pub mod insects;
pub mod jelly;
pub mod sites;
pub mod spot;
pub mod ui;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use super::camp::{Camp, Colonist};
use super::jobs::{Action, Detail, Job, Stage};
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::{ColonistId, Counts, Line, Pos, Reason, World, short};
use crate::line;
use serde::{Deserialize, Serialize};

pub const HIVE_BLOCK: &str = "foundry_settlements:hive";
pub const HIVE_JELLY: &str = "foundry_settlements:hive_jelly";
pub const TAG_HIVE: &str = "foundry.hive";
pub const TAG_HIVE_LOCKED: &str = "foundry.hive_locked";
pub const INSECTS: [&str; 3] = ["minecraft:spider", "minecraft:cave_spider", "minecraft:silverfish"];
pub const NEST_MAX_CELLS: usize = 32;
pub const KEEP_OUT_RADIUS: i32 = 12;

pub const DEFEATED_INFESTATION: ThoughtDef = ThoughtDef {
    key: "defeated_infestation",
    lang: "thought.foundry_settlements.defeated_infestation",
    en: "Defeated an insect infestation",
    raw: 4,
    span: 10 * DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiteKind {
    #[default]
    Hive,
    Spawner,
    Nest,
}

impl SiteKind {
    pub fn line(self) -> Line {
        match self {
            SiteKind::Hive => line!("screen.foundry_settlements.infest_site_hive", "Hive"),
            SiteKind::Spawner => line!("screen.foundry_settlements.infest_site_spawner", "Spawner"),
            SiteKind::Nest => line!("screen.foundry_settlements.infest_site_nest", "Nest"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub id: u32,
    pub kind: SiteKind,
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Pos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbreak: Option<u32>,
    #[serde(default)]
    pub clear: bool,
    /// The player chose Leave: no automatic clearing either.
    #[serde(default)]
    pub left: bool,
    #[serde(default)]
    pub party: [Option<ColonistId>; 2],
    #[serde(default)]
    pub gathered: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hive {
    pub born: u64,
    pub next_insect: u64,
    pub next_spread: u64,
    pub next_jelly: u64,
    pub outbreak: u32,
    /// The settlement it was last seen on (0: nobody's) and how long that one had stood still by then. `None` in
    /// a hive saved before settlements could stand still.
    pub held: Option<(u32, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InfestState {
    pub last_outbreak: u64,
    pub next_site: u32,
    pub outbreaks: u32,
    pub last_mining: u64,
    /// Day of the last daily check, plus one (0: never).
    pub checked_day: u64,
    pub search_left: u32,
    #[serde(skip)]
    pub search: event::Search,
    /// A miner woke this many insects here; not saved, the adapter spawns them next tick.
    #[serde(skip)]
    pub wake: Option<(Pos, u32)>,
    /// Outbreaks with hives that have not been rewarded yet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<Open>,
}

/// The box an outbreak's hives have covered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    pub outbreak: u32,
    pub min: Pos,
    pub max: Pos,
}

impl InfestState {
    pub fn is_empty(&self) -> bool {
        self.last_outbreak == 0 && self.next_site == 0 && self.outbreaks == 0 && self.last_mining == 0 && self.checked_day == 0 && self.search_left == 0 && self.open.is_empty()
    }

    pub fn note_hive(&mut self, outbreak: u32, pos: Pos) {
        if outbreak == 0 {
            return;
        }
        match self.open.iter_mut().find(|o| o.outbreak == outbreak) {
            Some(o) => {
                for k in 0..3 {
                    o.min[k] = o.min[k].min(pos[k]);
                    o.max[k] = o.max[k].max(pos[k]);
                }
            }
            None => self.open.push(Open { outbreak, min: pos, max: pos }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    pub first_day: i32,
    pub days: i32,
    pub max_hives: i32,
    pub insect_cap: i32,
    pub roof_depth: i32,
    pub max_light: i32,
    pub spread: bool,
    pub mining_permille: i32,
    pub sites: bool,
    pub auto_clear: bool,
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Settings {
        Settings {
            enabled: r.infestations,
            first_day: r.infestation_first_day,
            days: r.infestation_days,
            max_hives: r.infestation_max_hives,
            insect_cap: r.infestation_insect_cap,
            roof_depth: r.infestation_roof_depth,
            max_light: r.infestation_max_light,
            spread: r.infestation_spread,
            mining_permille: r.infestation_mining_permille,
            sites: r.infestation_sites,
            auto_clear: r.infestation_auto_clear,
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&super::rules::Rules::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfestClick {
    SetClear { site: u32, clear: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    HivePlaced { pos: Pos },
    HiveBroken { pos: Pos, burnt: bool },
    BlockMined { pos: Pos, block: String, by_colonist: bool },
}

pub fn is_insect(kind: &str) -> bool {
    INSECTS.contains(&kind)
}

pub fn is_infested_block(id: &str) -> bool {
    short(id).starts_with("infested_")
}

pub fn drop_site_at(camp: &mut Camp, pos: Pos) -> bool {
    let before = camp.infest_sites.len();
    let mut changed = false;
    camp.infest_sites.retain_mut(|s| {
        if s.kind == SiteKind::Nest {
            let n = s.cells.len();
            s.cells.retain(|&c| c != pos);
            if s.cells.len() != n {
                changed = true;
            }
            if s.pos == pos {
                if let Some(&first) = s.cells.first() {
                    s.pos = first;
                } else {
                    changed = true;
                    return false;
                }
            }
            !s.cells.is_empty()
        } else {
            s.pos != pos
        }
    });
    changed || camp.infest_sites.len() != before
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    event::tick(camp, w, now);
    clear::tick(camp, w, now);
}

pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    clear::plan(camp, w, board);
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
        Detail::ClearSite { .. } => clear::stage(camp, i, job, w, cargo, stages, reserved),
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::Smash { .. } => clear::act(camp, i, w, action, now),
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    clear::permitted(camp, c, job)
}

pub(crate) fn describe(job: &Job) -> Line {
    clear::describe(job)
}

pub(crate) fn civilian_keep_out(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    let out = |at| if crate::core::areas::anywhere(camp, &job.key) { clear::hive_keeps_out(camp, c, at) } else { keeps_out(camp, c, at) };
    out(job.at) || matches!(job.detail, Detail::Rescue { to } if out(to))
}

pub(crate) use clear::{barred, civil_walk, forbids, hive_barred, hive_free, hive_keeps_out, lacking, near_hive, shortage};

pub(crate) fn keeps_out(camp: &Camp, c: &Colonist, at: Pos) -> bool {
    clear::keeps_out(camp, c, at)
}

pub(crate) fn hive_insect(camp: &Camp, t: &crate::core::Creature) -> bool {
    clear::hive_insect(camp, t)
}

pub(crate) fn miner_skip_nest(camp: &Camp, pos: Pos, block: &str) -> bool {
    sites::miner_skip(camp, pos, block)
}
