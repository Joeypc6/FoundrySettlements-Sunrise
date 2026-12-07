//! Training and decay (spec 5.8). H5.

use super::data::AnimalDef;
use super::{AnimalData, Trainable};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Pos, Reason, World};

/// Filled by H5.
pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

/// Filled by H5.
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

/// Filled by H5.
pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

/// Steps a trainable takes. Filled by H5.
pub fn steps(_trainable: Trainable) -> u8 {
    0
}

/// Whether this animal can learn it (trainability, size, requirement). Filled by H5.
pub fn can_learn(_def: &AnimalDef, _data: &AnimalData, _trainable: Trainable) -> bool {
    false
}

/// Whether it has learnt it (read by R2, H6, J1). Filled by H5.
pub fn learnt(_data: &AnimalData, _trainable: Trainable) -> bool {
    false
}

/// Chance of one attempt. Filled by H5.
pub fn chance(_s: u32, _wildness: f32, _bonded: bool) -> f32 {
    0.0
}

/// The decay clock; `true` when tameness is lost. Filled by H5.
pub fn decay(_data: &mut AnimalData, _def: &AnimalDef, _now: u64) -> bool {
    false
}
