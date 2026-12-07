use crate::core::camp::{Camp, Colonist};
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Line, Pos, Reason, World};
use crate::line;

pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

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
    Err(Reason::Refused("cure not implemented".into()))
}

pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

pub(crate) fn permitted(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    true
}

pub(crate) fn describe(_job: &Job) -> Line {
    line!("job.foundry_settlements.cure_zombie", "Cure a zombie villager")
}

pub fn should_hold(_free_hospital_beds: usize) -> bool {
    false
}
