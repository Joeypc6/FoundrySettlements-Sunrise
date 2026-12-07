//! Butcher job and colonist carrying (spec 3.3, 5.4). A3.

use crate::core::camp::Camp;
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Pos, Reason, World};

/// Filled by A3.
pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

/// Filled by A3.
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

/// Filled by A3.
pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

/// Share of the drops a cook of `level` gets. Filled by A3.
pub fn efficiency(_level: u32) -> f32 {
    1.0
}
