use super::GolemKind;
use crate::core::camp::{Camp, Colonist};
use crate::core::jobs::{Action, Detail, Job, Stage};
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
    Err(Reason::Refused("golems not implemented".into()))
}

pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}

pub(crate) fn permitted(_camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    true
}

pub(crate) fn describe(job: &Job) -> Line {
    match &job.detail {
        Detail::RepairGolem { .. } => line!("job.foundry_settlements.repair_golem", "Repair an iron golem"),
        Detail::BuildGolem { kind: GolemKind::Snow, .. } => line!("job.foundry_settlements.build_snow_golem", "Build a snow golem"),
        _ => line!("job.foundry_settlements.build_iron_golem", "Build an iron golem"),
    }
}

pub fn can_order(_camp: &Camp, _kind: GolemKind, _living_golems: usize) -> bool {
    false
}

pub fn needs_repair(_health: f32, _max_health: f32) -> bool {
    false
}
