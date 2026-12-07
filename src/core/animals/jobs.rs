//! Handler job planning and the Tame job (spec 5.3). H1.

use crate::core::camp::{Camp, Colonist};
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Pos, Reason, World};

/// Filled by H1.
pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

/// Filled by H1.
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

/// Filled by H1.
pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

/// Skill and hut gates of animal jobs. Filled by H1.
pub(crate) fn permitted(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    true
}

/// The colony sim's skill of a Foundry level (spec: s = 2 x level).
pub fn skill(level: u32) -> u32 {
    2 * level
}
