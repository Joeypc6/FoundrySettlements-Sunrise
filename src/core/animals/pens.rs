//! Pens, roping, slaughter, hunting (spec 5.6, 5.7). H3.

use crate::core::camp::Camp;
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Pos, Reason, World};

/// Filled by H3.
pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

/// Filled by H3.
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

/// Filled by H3.
pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

/// The camp tick's pen pass: restrictions and auto-slaughter marks. Filled by H3.
pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

/// The pasture zone an animal belongs in (read by N1 and U1). Filled by H3.
pub fn pen_of(_camp: &Camp, _uuid: u128) -> Option<u32> {
    None
}
