//! Training and decay (spec 5.8). H5.

use super::data::{self, AnimalDef, DEFAULT_FOOD, Trainability};
use super::{AnimalData, Owner, Trainable, bond, tame};
use crate::core::camp::{Camp, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Creature, Pos, Reason, Work, World};

/// Cooldown between training attempts on the same animal (spec 5.8: 6000 ticks [F]).
pub const TRAIN_COOLDOWN: u64 = 6_000;

/// Handling XP for a train attempt (spec 5.1: 6 XP).
pub const XP_TRAIN: u32 = 6;

/// Dwell ticks for the `TrainAnimal` stage.
const TRAIN_DWELL: u32 = 20;

/// Base decay interval at wildness 0.0 (12 days = 288 000 ticks [CS]).
pub const DECAY_BASE: f32 = 288_000.0;

/// Wildness reduction to the decay interval (6 days at wildness 1.0 [CS]).
pub const DECAY_WILD_SCALE: f32 = 144_000.0;

/// Animals with wildness at or below this never lose tameness from decay (spec 5.8).
pub const DECAY_WILDNESS_FLOOR: f32 = 0.101;

/// Minimum `body_size` for `Rescue` (spec 5.8 [F]).
pub const MIN_SIZE_RESCUE: f32 = 0.6;

/// Minimum `body_size` for `Haul` (spec 5.8 [F]).
pub const MIN_SIZE_HAUL: f32 = 0.4;

/// Steps a trainable takes (spec 5.8 [F]).
pub fn steps(trainable: Trainable) -> u8 {
    match trainable {
        Trainable::Obedience => 3,
        Trainable::Release => 5,
        Trainable::Rescue => 5,
        Trainable::Haul => 7,
    }
}

/// Whether it has learnt `trainable` (read by R2, H6, J1).
pub fn learnt(data: &AnimalData, trainable: Trainable) -> bool {
    data.training[trainable.index()] >= steps(trainable)
}

/// Whether this animal can learn `trainable` (trainability, body_size, prerequisite) (spec 5.8).
/// `None` and `Simple` learn none of these (`Simple` only keeps tameness).
pub fn can_learn(def: &AnimalDef, data: &AnimalData, trainable: Trainable) -> bool {
    let tr = def.trainability();
    let size = def.body_size();
    match trainable {
        Trainable::Obedience => tr >= Trainability::Intermediate,
        Trainable::Release => tr >= Trainability::Intermediate && learnt(data, Trainable::Obedience),
        Trainable::Rescue => tr >= Trainability::Advanced && size >= MIN_SIZE_RESCUE && learnt(data, Trainable::Obedience),
        Trainable::Haul => tr >= Trainability::Advanced && size >= MIN_SIZE_HAUL && learnt(data, Trainable::Obedience),
    }
}

/// Chance of one training attempt (spec 5.8 [CS]):
/// `p = (0.10 + 0.05 * s) * (1.5 - wildness)`, x5 when bonded to the trainer, clamped 0..1.
pub fn chance(s: u32, wildness: f32, bonded: bool) -> f32 {
    let w = wildness.clamp(0.0, 1.0);
    let base = (0.10 + 0.05 * (s.min(20) as f32)) * (1.5 - w);
    let mult = if bonded { 5.0 } else { 1.0 };
    (base * mult).clamp(0.0, 1.0)
}

/// Ticks between decay steps for `def`: `288000 - 144000 * wildness` (12 to 6 days) (spec 5.8 [CS]).
pub fn decay_interval(def: &AnimalDef) -> u64 {
    let w = def.wildness().clamp(0.0, 1.0);
    (DECAY_BASE - DECAY_WILD_SCALE * w).round().max(1.0) as u64
}

/// Applies one successful training step, sets the cooldown, and restarts the decay clock (spec 5.8).
pub fn apply_step(data: &mut AnimalData, def: &AnimalDef, trainable: Trainable, now: u64) -> bool {
    if !can_learn(def, data, trainable) || learnt(data, trainable) {
        return false;
    }
    let done = data.training[trainable.index()];
    let needed = crate::core::mobs::pets::training_steps(steps(trainable), def, data.breed);
    let gain = if done == 0 { steps(trainable).saturating_sub(needed) + 1 } else { 1 };
    data.training[trainable.index()] = done.saturating_add(gain).min(steps(trainable));
    data.next_train = now.saturating_add(TRAIN_COOLDOWN);
    if !def.pen() {
        data.decay_at = now.saturating_add(decay_interval(def));
    }
    true
}

/// First wanted trainable that is not yet learnt and whose gates are currently met.
pub fn next_wanted(def: &AnimalDef, data: &AnimalData) -> Option<Trainable> {
    Trainable::ALL
        .into_iter()
        .find(|&t| data.train_want[t.index()] && !learnt(data, t) && can_learn(def, data, t))
}

/// The decay clock (spec 5.8 [CS]):
/// - `pen` kinds never decay.
/// - Every `decay_interval(def)` ticks, one step is lost, highest trainable first (`Haul` -> `Rescue` -> `Release` -> `Obedience`).
/// - With no steps left, the next decay removes tameness only when `wildness > 0.101`, returning `true`.
pub fn decay(data: &mut AnimalData, def: &AnimalDef, now: u64) -> bool {
    if def.pen() || data.owner.is_none() || data.corpse.is_some() {
        return false;
    }
    let interval = decay_interval(def);
    if data.decay_at == 0 {
        data.decay_at = now.saturating_add(interval);
        return false;
    }
    while now >= data.decay_at {
        data.decay_at = data.decay_at.saturating_add(interval);
        if let Some(t) = Trainable::ALL.into_iter().rev().find(|&t| data.training[t.index()] > 0) {
            data.training[t.index()] -= 1;
        } else if def.wildness() > DECAY_WILDNESS_FLOOR {
            tame::apply_release(data);
            return true;
        } else {
            // Low-wildness non-pen animals never lose tameness; advance clock past `now` and stop.
            if data.decay_at <= now {
                let behind = now - data.decay_at;
                let skips = (behind / interval) + 1;
                data.decay_at = data.decay_at.saturating_add(skips.saturating_mul(interval));
            }
            break;
        }
    }
    false
}

fn concrete_foods(kind: &str, def: &AnimalDef) -> Vec<String> {
    let mut out = Vec::new();
    for f in def.foods() {
        if !f.starts_with('#') && !out.contains(&f) {
            out.push(f);
        }
    }
    if out.is_empty() {
        if let Some(fallback) = data::breed_food(kind, Some(def)) {
            out.push(fallback);
        } else {
            out.push(DEFAULT_FOOD.to_owned());
        }
    }
    out
}

fn pick_train_food(camp: &Camp, w: &dyn World, kind: &str, def: &AnimalDef) -> String {
    let candidates = concrete_foods(kind, def);
    candidates
        .iter()
        .find(|item| camp.stock(w, item) > 0)
        .cloned()
        .unwrap_or_else(|| candidates.into_iter().next().unwrap_or_else(|| DEFAULT_FOOD.to_owned()))
}

fn find_creature(camp: &Camp, w: &dyn World, handle: u64) -> Option<Creature> {
    if let Some(c) = super::seen(camp, handle) {
        return Some(c.clone());
    }
    let r = camp.radius.min(32);
    w.creatures(camp.center, r).into_iter().find(|c| c.handle == handle)
}

/// Plans `JobKey::Train` for loaded colony animals with a wanted trainable due (spec 5.3, 5.8).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.training {
        return;
    }
    let now = w.time();
    for row in &camp.herd {
        if !matches!(row.data.owner, Some(Owner::Colony(_))) || row.data.corpse.is_some() || row.marks.slaughter || row.marks.release {
            continue;
        }
        let handle = super::handle_of(row.uuid);
        let Some(creature) = find_creature(camp, w, handle) else {
            continue;
        };
        if !creature.tamed || creature.downed || creature.corpse {
            continue;
        }
        let Some(def) = w.animal_def(&creature.kind) else {
            continue;
        };
        let data = w.animal_data(handle).unwrap_or_else(|| row.data.clone());
        if data.corpse.is_some() || now < data.next_train {
            continue;
        }
        let Some(trainable) = next_wanted(&def, &data) else {
            continue;
        };
        let food = pick_train_food(camp, w, &creature.kind, &def);
        board.push(Job {
            key: JobKey::Train { target: handle },
            at: block_of(creature.pos),
            urgent: false,
            detail: Detail::Train { kind: creature.kind, food, trainable },
        });
    }
}

/// Stages a `Train` job: fetches one food item and queues `Action::TrainAnimal` (spec 5.3, 5.8).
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
    let (JobKey::Train { target }, Detail::Train { food, trainable, .. }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("unknown job".into()));
    };
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.training {
        return Err(Reason::Refused("training disabled".into()));
    }
    camp.fetch(w, food, 1, job.at, cargo, stages, reserved)?;
    stages.push(Stage::timed(
        job.at,
        Action::TrainAnimal { target: *target, item: food.clone(), trainable: *trainable },
        TRAIN_DWELL,
    ));
    Ok(())
}

/// Executes `Action::TrainAnimal`: runs the world training attempt, awards Handling XP, and syncs the herd row.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let Action::TrainAnimal { target, item, trainable } = action else {
        return Ok(true);
    };
    let c = camp.colonists[i].id;
    let won = w.train_animal(c, *target, item, *trainable)?;
    camp.gain(i, Work::Ranch, XP_TRAIN, now);

    if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
        if let Some(data) = w.animal_data(*target) {
            row.data = data;
        } else if won {
            if let Some(def) = w.animal_def(&row.kind) {
                apply_step(&mut row.data, &def, *trainable, now);
            } else {
                let idx = trainable.index();
                row.data.training[idx] = row.data.training[idx].saturating_add(1).min(steps(*trainable));
                row.data.next_train = now.saturating_add(TRAIN_COOLDOWN);
            }
        } else {
            row.data.next_train = now.saturating_add(TRAIN_COOLDOWN);
        }
    }
    Ok(true)
}

/// Camp tick decay pass for colony animals (spec 5.8).
pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.training {
        return;
    }
    let mut lost_bonds: Vec<AnimalData> = Vec::new();
    let mut released_handles: Vec<u64> = Vec::new();
    let mut i = 0;
    while i < camp.herd.len() {
        let Some(Owner::Colony(_)) = camp.herd[i].data.owner else {
            i += 1;
            continue;
        };
        // One with a caravan does not go wild on the way.
        if camp.animal_on_caravan(camp.herd[i].uuid) {
            i += 1;
            continue;
        }
        if camp.herd[i].data.corpse.is_some() {
            i += 1;
            continue;
        }
        let Some(def) = w.animal_def(&camp.herd[i].kind) else {
            i += 1;
            continue;
        };
        let handle = super::handle_of(camp.herd[i].uuid);
        let before = camp.herd[i].data.clone();
        let gone_wild = decay(&mut camp.herd[i].data, &def, now);
        if gone_wild {
            if before.bonded.is_some() {
                lost_bonds.push(before);
            }
            released_handles.push(handle);
            camp.herd.remove(i);
            continue;
        }
        if camp.herd[i].data != before {
            let updated = camp.herd[i].data.clone();
            w.set_animal_data(handle, &updated);
        }
        i += 1;
    }
    for handle in released_handles {
        w.release_animal(handle);
    }
    for data in &lost_bonds {
        bond::lost(camp, data, false, now);
    }
}
