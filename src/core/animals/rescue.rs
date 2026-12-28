//! Animal bed and rescue (spec 5.5). H4.

use super::big_beds::{self, LARGE_BED, MEDIUM_BED};
use super::butcher::CARRY_LIFT_TICKS;
use super::{ANIMAL_BED, ANIMAL_SLEEPING_SPOT, Order, Owner};
use crate::core::camp::{Camp, TaskKind, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Pos, Reason, Vec3, Work, World, manhattan};

pub const RESCUE_XP: u32 = 3;

pub fn is_on_bed(pos: Vec3, bed: Pos) -> bool {
    let at = block_of(pos);
    at == bed || [at[0], at[1] - 1, at[2]] == bed
}

/// A patient on a two-block bed for people: where in the bed's cell (x, z) they are put, and the yaw that lays them
/// along it, head to the pillow. The lying pose turns a body across the way it faces, head at (cos yaw, sin yaw).
pub fn lie_along(facing: &str, part: &str) -> Option<([f64; 2], f32)> {
    let (dx, dz, yaw) = match facing {
        "south" => (0.0, 1.0, 90.0),
        "north" => (0.0, -1.0, -90.0),
        "east" => (1.0, 0.0, 0.0),
        "west" => (-1.0, 0.0, 180.0),
        _ => return None,
    };
    // Toward the other half, as far as the cell still counts as the bed's.
    let toward_other = match part {
        "head" => -0.45,
        "foot" => 0.45,
        _ => return None,
    };
    Some(([0.5 + dx * toward_other, 0.5 + dz * toward_other], yaw))
}

/// Recovery multiplier of the block an animal rests on; `None` if it is no resting place.
pub fn rest_bonus(block: &str) -> Option<f32> {
    match block {
        ANIMAL_BED | MEDIUM_BED | LARGE_BED => Some(2.0),
        ANIMAL_SLEEPING_SPOT => Some(1.5),
        _ => None,
    }
}

/// Sizes of animal beds, smallest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BedSize {
    Small,
    Medium,
    Large,
}

impl BedSize {
    /// The fitting size for an animal's own hitbox (babies have a smaller one).
    pub fn for_hitbox(width: f32, height: f32) -> Self {
        if width > 1.6 {
            Self::Large
        } else if width < 0.9 && height <= 1.5 {
            Self::Small
        } else {
            Self::Medium
        }
    }
}

/// The free bed for an animal: the fitting size, then a larger one, and a smaller one only when nothing
/// else is free; the nearest within a size. One position stands for a whole bed.
pub fn choose_bed(fit: BedSize, from: Pos, beds: &[(Pos, BedSize)], taken: &[Pos]) -> Option<Pos> {
    beds.iter()
        .filter(|(bed, _)| !taken.contains(bed))
        .min_by_key(|(bed, size)| (*size < fit, (*size as i32 - fit as i32).abs(), manhattan(from, *bed), *bed))
        .map(|(bed, _)| *bed)
}

/// Every animal bed and sleeping spot of the camp, beds first.
pub fn rest_places(camp: &Camp) -> impl Iterator<Item = Pos> + '_ {
    camp.rt.animal_beds.iter().chain(&camp.rt.animal_spots).copied()
}

fn has_bed(camp: &Camp, w: &dyn World, bed: Pos) -> bool {
    w.block(bed).id().and_then(rest_bonus).is_some() || rest_places(camp).any(|p| p == bed)
}

pub fn bed_occupied(camp: &Camp, bed: Pos, exclude_handle: Option<u64>) -> bool {
    let animal_on = camp.rt.downed_animals.iter().any(|c| {
        Some(c.handle) != exclude_handle && c.downed && !c.corpse && big_beds::lies_on(camp, c.pos, bed)
    });
    if animal_on {
        return true;
    }
    let claimed = camp.rt.claims.keys().any(|k| {
        matches!(k, JobKey::RescueAnimal { target, bed: b } if *b == bed && Some(*target) != exclude_handle)
    });
    if claimed {
        return true;
    }
    camp.colonists.iter().any(|c| {
        c.task.as_ref().is_some_and(|t| {
            matches!(&t.kind, TaskKind::Job(JobKey::RescueAnimal { target, bed: b }) if *b == bed && Some(*target) != exclude_handle)
        })
    })
}

/// The free bed or sleeping spot for an animal of size `fit`; a bed goes before any spot.
pub fn free_bed(camp: &Camp, from: Pos, fit: BedSize, exclude_handle: Option<u64>, extra_taken: &[Pos]) -> Option<Pos> {
    let free = |bed: &Pos| !extra_taken.contains(bed) && !bed_occupied(camp, *bed, exclude_handle);
    let beds: Vec<_> = camp.rt.animal_beds.iter().copied().filter(free).map(|bed| (bed, big_beds::size_of(camp, bed))).collect();
    choose_bed(fit, from, &beds, &[]).or_else(|| camp.rt.animal_spots.iter().copied().filter(free).min_by_key(|bed| (manhattan(from, *bed), *bed)))
}

/// The bed size the animal `handle` needs; the smallest when the world cannot tell its hitbox.
pub fn fit_of(w: &dyn World, handle: u64) -> BedSize {
    w.animal_hitbox(handle).map_or(BedSize::Small, |[width, height]| BedSize::for_hitbox(width, height))
}

fn belongs_to_camp(camp: &Camp, w: &dyn World, handle: u64) -> bool {
    match w.animal_data(handle).and_then(|d| d.owner) {
        Some(Owner::Colony(cid)) => cid == camp.colony_id,
        Some(Owner::Player(_)) | None => true,
    }
}

pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.downed || rest_places(camp).next().is_none() {
        return;
    }
    let mut reserved_beds = Vec::new();
    for animal in &camp.rt.downed_animals {
        if !animal.downed || !animal.tamed || animal.corpse {
            continue;
        }
        if !belongs_to_camp(camp, w, animal.handle) {
            continue;
        }
        if camp.rt.carried_animal.contains_key(&animal.handle) {
            continue;
        }
        if rest_places(camp).any(|bed| big_beds::lies_on(camp, animal.pos, bed)) {
            continue;
        }
        let at = block_of(animal.pos);
        let Some(bed) = free_bed(camp, at, fit_of(w, animal.handle), Some(animal.handle), &reserved_beds) else {
            continue;
        };
        reserved_beds.push(bed);
        board.push(Job {
            key: JobKey::RescueAnimal { target: animal.handle, bed },
            at,
            urgent: true,
            detail: Detail::RescueAnimal { kind: animal.kind.clone(), to: bed },
        });
    }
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
    let (JobKey::RescueAnimal { target, bed }, Detail::RescueAnimal { .. }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("unknown job".into()));
    };
    if !has_bed(camp, w, *bed) || bed_occupied(camp, *bed, Some(*target)) {
        return Err(Reason::NoBed);
    }
    let carrier = camp.colonists[i].id;
    if camp.rt.carried_animal.get(target).is_some_and(|&by| by != carrier) {
        return Err(Reason::Refused("carried by someone else".into()));
    }
    if let Some(seen) = super::seen(camp, *target) {
        if !seen.downed || seen.corpse {
            return Err(Reason::Refused("not downed".into()));
        }
    }
    let from = super::seen(camp, *target).map(|c| block_of(c.pos)).unwrap_or(job.at);
    super::tend::fetch(camp, w, *target, job.at, cargo, stages, reserved);
    stages.push(Stage::timed(from, Action::CarryAnimal { target: *target, to: *bed }, CARRY_LIFT_TICKS));
    stages.push(Stage::new(*bed, Action::LayAnimal { target: *target, to: *bed }));
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let Action::LayAnimal { target, to } = action else {
        return Ok(true);
    };
    let c = camp.colonists[i].id;
    if camp.rt.carried_animal.get(target).is_some_and(|&by| by != c) {
        return Err(Reason::Refused("carried by someone else".into()));
    }
    if !has_bed(camp, w, *to) {
        if camp.rt.carried_animal.remove(target).is_some() {
            let drop_at = w.colonist_pos(c).map(block_of).unwrap_or(*to);
            let _ = w.carry_animal(c, *target, Some(drop_at));
        }
        return Err(Reason::NoBed);
    }
    w.carry_animal(c, *target, Some(*to))?;
    camp.rt.carried_animal.remove(target);
    if let Some(mut data) = w.animal_data(*target) {
        data.order = Order::Free;
        super::tend::apply(camp, i, w, &mut data);
        let _ = w.set_animal_data(*target, &data);
    }
    if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
        row.data.order = Order::Free;
    }
    camp.gain(i, Work::Ranch, RESCUE_XP, now);
    Ok(true)
}
