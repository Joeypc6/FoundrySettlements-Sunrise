//! Handler job planning and the Tame job (spec 5.1-5.3). H1.

use super::data::{self, AnimalDef, DEFAULT_FOOD};
use super::{Owner, tame};
use crate::core::building;
use crate::core::camp::{Camp, Colonist, TaskKind, Workplace, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Creature, Pos, Reason, Work, World};

/// Handling XP for a tame or train attempt (spec 5.1).
pub const XP_TAME: u32 = 6;

/// Dwell ticks for the `TameAnimal` stage.
const TAME_DWELL: u32 = 20;

/// Whether `workplace` is the herder hut named by an animal's `herd` field (normalizing aliases such as `cowboy` -> `ranch`).
pub fn hut_matches(workplace: &Workplace, herd: &str) -> bool {
    if workplace.work != Work::Ranch {
        return false;
    }
    match (building::canonical(workplace.building_id()), building::canonical(herd)) {
        (Some(a), Some(b)) => a == b,
        _ => workplace.building_id().eq_ignore_ascii_case(herd),
    }
}

/// Highest tier among built herder huts matching `herd` (0 when none is built).
pub fn hut_level(camp: &Camp, herd: &str) -> u8 {
    camp.workplaces
        .iter()
        .filter(|wp| hut_matches(wp, herd))
        .map(|wp| wp.tier)
        .max()
        .unwrap_or(0)
}

/// Whether `c` is a hired herder-hut worker whose hut owns the kind of `job` (spec 5.2).
/// Hut workers take gathering, feeding, roping, breeding, shearing and slaughter for their hut's kinds first.
pub fn prefers_job(camp: &Camp, c: &Colonist, w: &dyn World, job: &Job) -> bool {
    if c.hired != Some(Work::Ranch) {
        return false;
    }
    let Some(wp_id) = c.workplace else { return false };
    let Some(wp) = camp.workplaces.iter().find(|wp| wp.id == wp_id && wp.work == Work::Ranch) else {
        return false;
    };
    let kind: Option<&str> = match (&job.key, &job.detail) {
        (JobKey::Breed { kind, .. }, _) => Some(kind.as_str()),
        (JobKey::Shear { target }, _) => super::seen(camp, *target).map(|a| a.kind.as_str()),
        (
            JobKey::Gather { .. } | JobKey::FeedAnimal { .. } | JobKey::Rope { .. } | JobKey::Slaughter { .. },
            Detail::Gather { kind, .. }
            | Detail::FeedAnimal { kind, .. }
            | Detail::Rope { kind, .. }
            | Detail::Slaughter { kind },
        ) => Some(kind.as_str()),
        _ => None,
    };
    let Some(kind) = kind else { return false };
    let Some(def) = w.animal_def(kind) else { return false };
    let Some(herd) = def.herd.as_deref() else { return false };
    hut_matches(wp, herd)
}

/// Concrete item IDs accepted for taming `kind`, skipping `#tag` entries with vanilla/default fallback.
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

/// Picks a taming food item for `kind`: prefers the first accepted concrete item currently in stock,
/// else returns the first accepted concrete item so staging reports `Reason::WaitingFor(food)`.
fn pick_tame_food(camp: &Camp, w: &dyn World, kind: &str, def: &AnimalDef) -> String {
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

/// Plans `JobKey::Tame` for loaded wild animals marked `tame` in `camp.herd` (spec 5.3).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.taming {
        return;
    }
    let now = w.time();
    for row in &camp.herd {
        if !row.marks.tame || row.data.owner.is_some() || row.data.corpse.is_some() {
            continue;
        }
        let handle = super::handle_of(row.uuid);
        let Some(creature) = find_creature(camp, w, handle) else {
            continue;
        };
        if creature.tamed || creature.corpse {
            continue;
        }
        let Some(def) = w.animal_def(&creature.kind) else {
            continue;
        };
        let data = w.animal_data(handle).unwrap_or_else(|| row.data.clone());
        if !tame::may_attempt(&def, &data, creature.downed, &camp.rt.animal_rules, now) {
            continue;
        }
        let food = pick_tame_food(camp, w, &creature.kind, &def);
        board.push(Job {
            key: JobKey::Tame { target: handle },
            at: block_of(creature.pos),
            urgent: false,
            detail: Detail::Tame { kind: creature.kind, food },
        });
    }
}

/// Stages a `Tame` job: checks skill, fetches one food item, and queues `Action::TameAnimal`.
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
    let (JobKey::Tame { target }, Detail::Tame { kind, food }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("unknown job".into()));
    };
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.taming {
        return Err(Reason::Refused("taming disabled".into()));
    }
    if let Some(def) = w.animal_def(kind) {
        let s = skill(camp.colonists[i].skill(Work::Ranch));
        if !tame::colonist_may(&def, s) {
            return Err(Reason::Refused("handling skill too low".into()));
        }
    }
    camp.fetch(w, food, 1, job.at, cargo, stages, reserved)?;
    stages.push(Stage::timed(job.at, Action::TameAnimal { target: *target, item: food.clone() }, TAME_DWELL));
    Ok(())
}

/// Credits `hunter` for killing `victim` on its Hunt job, now: the job may be dropped before its stage runs again.
/// Known gap: the kill is confirmed on the next level tick, so a Hunt dropped in between (a draft, or the hunter
/// leaving the hunt while its arrow is still in flight) gets no credit, since it was no longer "on that Hunt".
/// The credit itself is the persistent `animals_hunted` counter; `Fates::hunt_kills` is transient (`serde(skip)`)
/// and only stops a repeated death report from counting twice.
pub(crate) fn confirm_hunt_kill(camp: &mut Camp, hunter: u128, victim: u64, day: u64) -> bool {
    let Some(id) = camp.by_uuid(hunter) else { return false };
    let Some(i) = camp.index(id) else { return false };
    let task = camp.colonists[i].task.as_ref().map(|t| &t.kind);
    if !matches!(task, Some(TaskKind::Job(JobKey::Hunt { target })) if *target == victim) {
        return false;
    }
    if camp.raid_ai.fates.hunt_kills.insert(id, victim) == Some(victim) {
        return false;
    }
    camp.colonists[i].title_progress.record("animals_hunted", 1, day);
    true
}

/// Executes `Action::TameAnimal`: runs the world taming attempt, awards Handling XP, and updates the herd row.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let Action::TameAnimal { target, item } = action else {
        return Ok(true);
    };
    let c = camp.colonists[i].id;
    let sure = camp.colonists[i].inspired(crate::core::inspirations::Kind::InspiredTaming, now);
    let won = w.tame_animal(c, *target, item, sure)?;
    if won && sure {
        camp.spend_inspiration(i);
    }
    if won { camp.colonists[i].title_progress.record("animals_tamed", 1, now / 24_000); }
    camp.gain(i, Work::Ranch, XP_TAME, now);

    let colony_id = camp.colony_id;
    if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
        if won {
            row.marks.tame = false;
            if let Some(data) = w.animal_data(*target) {
                row.data = data;
            } else if row.data.owner.is_none() {
                row.data.owner = Some(Owner::Colony(colony_id));
            }
        } else if let Some(data) = w.animal_data(*target) {
            row.data = data;
        } else {
            row.data.next_tame = now.saturating_add(tame::TAME_COOLDOWN);
        }
    }
    Ok(true)
}

/// Skill and rule gates of animal jobs (spec 5.2, 5.3).
pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    if !camp.rt.animal_rules.animals {
        return false;
    }
    match &job.key {
        JobKey::Tame { .. } => {
            if !camp.rt.animal_rules.taming {
                return false;
            }
            let Detail::Tame { kind, .. } = &job.detail else {
                return false;
            };
            let min = camp.rt.animal_min_handling.get(kind).copied().unwrap_or(0);
            skill(c.skill(Work::Ranch)) >= u32::from(min)
        }
        JobKey::Train { .. } => camp.rt.animal_rules.training,
        JobKey::Butcher { .. } => camp.rt.animal_rules.corpses,
        JobKey::FeedAnimal { .. }
        | JobKey::FillTrough { .. }
        | JobKey::DropFeed { .. }
        | JobKey::Gather { .. }
        | JobKey::Rope { .. }
        | JobKey::Slaughter { .. }
        | JobKey::RescueAnimal { .. } => true,
        _ => true,
    }
}

/// The colony sim's skill of a Foundry level (spec: s = 2 x level).
pub fn skill(level: u32) -> u32 {
    2 * level
}
