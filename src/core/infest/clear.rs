//! I5: clearing job, guard party coordination, civilian keep-out and reward (specs/INFESTATION.md 6).

use super::{Settings, SiteKind};
use crate::core::camp::{Camp, Colonist};
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Line, Pos, Reason, World};
use crate::line;

pub fn slots_needed(_kind: SiteKind) -> usize {
    0
}

pub fn auto_clear(_kind: SiteKind, _rules: &Settings) -> bool {
    false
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
    Err(Reason::Refused("unknown job".into()))
}

pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

pub(crate) fn permitted(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    false
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub(crate) fn civilian_keep_out(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    false
}

pub(crate) fn describe(job: &Job) -> Line {
    let at = format!("{} {} {}", job.at[0], job.at[1], job.at[2]);
    line!("job.foundry_settlements.clear_site", "Clear hive site at %s", at)
}
