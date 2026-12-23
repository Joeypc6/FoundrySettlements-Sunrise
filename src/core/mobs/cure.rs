use crate::core::camp::{Camp, Colonist, TaskKind, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Line, Pos, Reason, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Treatment {
    pub zombie: u128,
    pub bed: Pos,
    pub started: u64,
    pub progress: u64,
}

const APPLE: &str = "minecraft:golden_apple";
pub const CURE_TICKS: u64 = 6000;
const REFUSAL_NO_BED: &str = "cure:no_bed";
const REFUSAL_NO_APPLE: &str = "cure:no_apple";

pub(crate) fn refusal_line(why: &str) -> Option<Line> {
    match why {
        REFUSAL_NO_BED => Some(line!("message.foundry_settlements.mobs_cure_no_bed", "No free hospital bed")),
        REFUSAL_NO_APPLE => Some(line!("message.foundry_settlements.mobs_cure_no_apple", "Waiting for a golden apple")),
        "cure:no_doctor" => Some(line!("message.foundry_settlements.mobs_cure_no_doctor", "No doctor able to cure")),
        _ => None,
    }
}

pub(crate) fn plan(camp: &mut Camp, w: &dyn World, board: &mut Vec<Job>) {
    let claim = crate::core::claims::Claim::of(camp);
    let mut patients = w.cure_patients_in_claim(&claim);
    for animal in &camp.rt.downed_animals {
        if !patients.iter().any(|p| p.handle == animal.handle) {
            patients.push(animal.clone());
        }
    }
    camp.rt.cure_candidates = patients.iter().filter_map(|a| {
        if a.kind != "minecraft:zombie_villager" || !a.downed || a.corpse
            || !a.pos.iter().all(|v| v.is_finite()) || !claim.holds(block_of(a.pos))
            || !w.cure_patient_in_claim(a.handle, &claim) {
            return None;
        }
        w.cure_target_uuid(a.handle).map(|uuid| (a.handle, uuid))
    }).collect();
    let has_doctor = camp.colonists.iter().any(|c| c.skill(Work::Doctor) >= 3);
    let has_patient = !camp.rt.cure_candidates.is_empty();
    let no_doctor = has_patient && !has_doctor;
    if no_doctor && !camp.rt.cure_no_doctor_notified {
        camp.rt.notices.push(line!("message.foundry_settlements.mobs_cure_no_doctor", "No doctor able to cure"));
    }
    camp.rt.cure_no_doctor_notified = no_doctor;
    if !has_doctor {
        return;
    }
    let mut chosen = Vec::new();
    for a in &patients {
        if a.kind != "minecraft:zombie_villager"
            || !a.downed
            || a.corpse
            || !claim.holds(block_of(a.pos))
            || !w.cure_patient_in_claim(a.handle, &claim)
        {
            continue;
        }
        let Some(uuid) = w.cure_target_uuid(a.handle) else {
            continue;
        };
        let bed = camp
            .cures
            .iter()
            .find(|t| t.zombie == uuid)
            .map(|t| t.bed)
            .or_else(|| {
                camp.hospital_beds()
                    .into_iter()
                    .find(|bed| !chosen.contains(bed) && free_bed_for(camp, *bed, Some(a.handle)))
            });
        let Some(bed) = bed else { continue };
        chosen.push(bed);
        board.push(Job {
            key: JobKey::Cure { target: a.handle },
            at: block_of(a.pos),
            urgent: true,
            detail: Detail::Cure {
                kind: a.kind.clone(),
                bed,
            },
        });
    }
}

pub(crate) fn free_bed_for(camp: &Camp, bed: Pos, except: Option<u64>) -> bool {
    camp.hospital_beds().contains(&bed)
        && !camp.colonists.iter().any(|c| c.sickbed == Some(bed))
        && !camp.cures.iter().any(|t| t.bed == bed)
        && !camp.rt.downed_animals.iter().any(|a| Some(a.handle) != except && a.downed && crate::core::animals::rescue::is_on_bed(a.pos, bed))
        && !camp.colonists.iter().filter_map(|c| c.task.as_ref()).any(|task| {
            matches!(&task.kind, TaskKind::Job(JobKey::Cure { target }) if Some(*target) != except)
                && task.stages.iter().any(|s| matches!(s.action, Action::CureMob { bed: b, .. } if b == bed))
        })
        && !camp.burning_near(bed)
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let (JobKey::Cure { target }, Detail::Cure { bed, .. }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("not a cure".into()));
    };
    let uuid = w.cure_target_uuid(*target).ok_or(Reason::Unloaded)?;
    let ongoing = camp.cures.iter().any(|t| t.zombie == uuid && t.bed == *bed);
    if !ongoing && !free_bed_for(camp, *bed, Some(*target)) {
        return Err(Reason::Refused(REFUSAL_NO_BED.into()));
    }
    if !ongoing {
        camp.fetch(w, APPLE, 1, job.at, cargo, stages, reserved)
            .map_err(|reason| match reason {
                Reason::WaitingFor(item) if item == APPLE => Reason::Refused(REFUSAL_NO_APPLE.into()),
                other => other,
            })?;
        let medicine = crate::core::work::MEDICINES
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| *id != APPLE)
            .find(|id| {
                cargo.get(*id).copied().unwrap_or(0) > 0
                    || camp.source(w, id, job.at, &[]).is_some()
            })
            .ok_or_else(|| {
                camp.hid_any("medicine", |item| item != APPLE && crate::core::work::MEDICINES.iter().any(|(id, _)| *id == item));
                Reason::WaitingFor("medicine".into())
            })?;
        camp.fetch(w, medicine, 1, job.at, cargo, stages, reserved)?;
    }
    if !ongoing {
        stages.push(Stage::timed(
            job.at,
            Action::CarryAnimal {
                target: *target,
                to: *bed,
            },
            crate::core::animals::butcher::CARRY_LIFT_TICKS,
        ));
        stages.push(Stage::new(
            *bed,
            Action::CarryAnimal {
                target: *target,
                to: *bed,
            },
        ));
    }
    stages.push(Stage::new(
        *bed,
        Action::CureMob {
            target: *target,
            bed: *bed,
        },
    ));
    Ok(())
}

pub(crate) fn act(
    camp: &mut Camp,
    i: usize,
    w: &mut dyn World,
    action: &Action,
    now: u64,
) -> Result<bool, Reason> {
    let Action::CureMob { target, bed } = action else {
        return Ok(true);
    };
    let Some(uuid) = w.cure_target_uuid(*target) else {
        return Ok(true);
    };
    if !camp.hospital_beds().contains(bed) {
        return Err(Reason::Refused(REFUSAL_NO_BED.into()));
    }
    if !w.cure_patient_at_bed(*target, *bed) {
        return Err(Reason::Refused("patient is not in bed".into()));
    }
    if let Some(t) = camp.cures.iter_mut().find(|t| t.zombie == uuid) {
        t.progress = t.progress.saturating_add(1).min(CURE_TICKS);
        return Ok(false);
    }
    if !free_bed_for(camp, *bed, Some(*target)) {
        return Err(Reason::Refused(REFUSAL_NO_BED.into()));
    }
    let id = camp.colonists[i].id;
    let cargo = w.cargo(id);
    let medicine = crate::core::work::MEDICINES
        .iter()
        .map(|(id, _)| *id)
        .find(|item| *item != APPLE && cargo.get(*item).copied().unwrap_or(0) > 0)
        .ok_or_else(|| Reason::WaitingFor("medicine".into()))?;
    w.consume_cure_items(id, medicine).map_err(|reason| match reason {
        Reason::WaitingFor(item) if item == APPLE => Reason::Refused(REFUSAL_NO_APPLE.into()),
        other => other,
    })?;
    camp.cures.push(Treatment {
        zombie: uuid,
        bed: *bed,
        started: now,
        progress: 0,
    });
    Ok(false)
}

pub(crate) fn permitted(_camp: &Camp, c: &Colonist, _job: &Job) -> bool {
    c.skill(Work::Doctor) >= 3
}

pub(crate) fn describe(_job: &Job) -> Line {
    line!(
        "job.foundry_settlements.cure_zombie",
        "Cure a zombie villager"
    )
}

pub fn should_hold(free_hospital_beds: usize) -> bool {
    free_hospital_beds > 0
}
