use crate::core::camp::{Camp, Colonist};
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Line, Pos, Reason, World};
use crate::line;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HarvestMode {
    #[default]
    Both,
    Comb,
    Honey,
}

impl HarvestMode {
    pub fn parse(s: &str) -> HarvestMode {
        match s {
            "comb" => HarvestMode::Comb,
            "honey" => HarvestMode::Honey,
            _ => HarvestMode::Both,
        }
    }

    pub fn tool(self, has_shears: bool, has_bottle: bool) -> Option<&'static str> {
        match self {
            HarvestMode::Comb if has_shears => Some("minecraft:shears"),
            HarvestMode::Honey if has_bottle => Some("minecraft:glass_bottle"),
            HarvestMode::Both if has_shears => Some("minecraft:shears"),
            HarvestMode::Both if has_bottle => Some("minecraft:glass_bottle"),
            _ => None,
        }
    }
}

pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    _camp: &mut Camp,
    _i: usize,
    _job: &Job,
    _w: &dyn World,
    _cargo: &Counts,
    _stages: &mut Vec<Stage>,
    _reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    Err(Reason::Refused("apiary harvest not implemented".into()))
}

pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

pub(crate) fn permitted(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    true
}

pub(crate) fn describe(_job: &Job) -> Line {
    line!("job.foundry_settlements.hive_harvest", "Harvest a beehive")
}

pub fn max_hives(level: u8) -> usize {
    usize::from(level).min(6)
}
