//! #706: campfire cooking. A campfire has no container: food is laid on it by use and pops off cooked.

use super::jobs::Requester;
use super::run::MachineRun;
use crate::core::camp::{Camp, block_of, standable};
use crate::core::jobs::{Action, Stage};
use crate::core::{Counts, Face, Pos, Reason, Vec3, World, dist2};

pub(crate) const CAMPFIRE: &str = "minecraft:campfire";
/// Food slots of one campfire.
pub(super) const SLOTS: u64 = 4;
const POLL_TICKS: u32 = 20;
/// How far from the fire its cooked food is looked for.
const REACH: i32 = 2;

pub(crate) fn lit(w: &dyn World, at: Pos) -> bool {
    w.block(at).id().is_some_and(|id| super::machines::of(w).runs(CAMPFIRE, id)) && w.property(at, "lit").as_deref() != Some("false")
}

impl MachineRun {
    /// Whether everything the batch cooks or smelts is in its machine.
    pub(super) fn all_in(&self) -> bool {
        self.batch.machine != CAMPFIRE || self.batch.inputs.iter().all(|(_, n)| self.laid >= *n)
    }
}

impl Camp {
    /// Whether a campfire batch near `at` is waiting for `item` to pop off.
    pub(crate) fn cooking_for_order(&self, at: Pos, item: &str) -> bool {
        self.machine_runs.iter().any(|r| {
            r.batch.machine == CAMPFIRE
                && r.laid > 0
                && r.at
                    .is_some_and(|p| (0..3).all(|i| (p[i] - at[i]).abs() <= REACH))
                && r.batch.outputs.iter().any(|(out, _)| out == item)
        })
    }

    /// Whether `run` is a batch on a campfire.
    pub(crate) fn campfire_run(&self, run: u32) -> bool {
        self.machine_runs
            .iter()
            .any(|r| r.id == run && r.batch.machine == CAMPFIRE)
    }

    /// Sends the cook to food that popped out of reach: its own cell, or beside the fire nearest it.
    fn walk_to_food(&mut self, w: &dyn World, i: usize, at: Pos, food: Vec3, now: u64) {
        let cell = block_of(food);
        let target = Some(cell)
            .filter(|&c| c != at && standable(w, c))
            .or_else(|| {
                [[1, 0], [-1, 0], [0, 1], [0, -1]]
                    .map(|[x, z]| [at[0] + x, at[1], at[2] + z])
                    .into_iter()
                    .filter(|&p| standable(w, p))
                    .min_by(|&a, &b| dist2(food, a).total_cmp(&dist2(food, b)))
            });
        let Some(task) = self.colonists[i].task.as_mut() else {
            return;
        };
        if let (Some(target), Some(stage)) = (target, task.stages.front_mut()) {
            if stage.at != target {
                stage.at = target;
                task.best = f64::INFINITY;
                task.since = now;
            }
        }
    }

    /// Cancels the order whose cooked food disappeared and tells its player.
    fn craft_food_lost(&mut self, run: u32, item: &str) {
        let owner = self
            .craft_job_of_run(run)
            .and_then(|id| self.craft_jobs.iter().find(|j| j.id == id));
        if let Some(Requester::Player(who)) = owner.map(|j| j.requester) {
            let line = crate::line!(
                "message.foundry_settlements.craft_job_lost",
                "The cooked %s disappeared from the campfire, so the order is cancelled.",
                item.to_owned()
            );
            self.rt.craft_answers.push((who, line));
        }
        self.craft_run_cancelled(run);
    }

    pub(super) fn stage_campfire(
        &mut self,
        w: &dyn World,
        (i, k): (usize, usize),
        dest: Pos,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let run = self.machine_runs[k].clone();
        let at = run.at.ok_or(Reason::NoStation)?;
        if !run.cancelled {
            for (item, n) in &run.batch.inputs {
                let raw = n.saturating_sub(run.laid);
                if raw > 0 {
                    self.fetch(w, item, raw, at, cargo, stages, reserved)?;
                }
            }
        }
        // Beside the fire, never in it.
        let stand = self.stand_spot(w, at, [at[0] + 2, at[1], at[2]], i);
        stages.push(Stage::timed(
            stand,
            Action::MachineRun { run: run.id },
            POLL_TICKS,
        ));
        for (item, n) in run.batch.outputs.iter().chain(run.batch.inputs.iter()) {
            let put = Action::Put {
                to: dest,
                face: Face::Up,
                item: item.clone(),
                count: *n,
            };
            stages.push(Stage::new(dest, put));
        }
        Ok(())
    }

    /// One visit to the fire: collect what popped off, lay what is still raw, else wait.
    pub(super) fn work_campfire(
        &mut self,
        i: usize,
        w: &mut dyn World,
        k: usize,
        now: u64,
    ) -> Result<bool, Reason> {
        let who = self.colonists[i].id;
        let mut run = self.machine_runs[k].clone();
        let first = |list: &[(String, u32)]| list.first().map(|(item, _)| item.clone());
        let (Some(raw), Some(cooked)) = (first(&run.batch.inputs), first(&run.batch.outputs))
        else {
            self.machine_runs.remove(k);
            return Ok(true);
        };
        // What is already on the fire pops off and is collected like any dropped food.
        if run.cancelled {
            self.machine_runs.remove(k);
            return Ok(true);
        }
        let at = run.at.ok_or(Reason::NoStation)?;
        let mut taken = 0;
        let mut out_of_reach = None;
        for loose in w.items(at, REACH) {
            if loose.item == cooked && taken < run.laid {
                match w.pick_up(who, loose.handle) {
                    Ok(got) => taken += got,
                    Err(Reason::NoPath) => out_of_reach = Some(loose.pos),
                    // Gone: a collector took it.
                    Err(Reason::Refused(_)) => {}
                    Err(reason) => return Err(reason),
                }
            }
        }
        if let Some(food) = out_of_reach {
            self.walk_to_food(w, i, at, food, now);
        }
        // Long past its time with nothing to show: the food is gone, so the order was not filled.
        if taken == 0 && run.laid > 0 && now.saturating_sub(run.since) >= run.batch.patience() {
            self.craft_food_lost(run.id, &cooked);
            self.machine_runs.retain(|r| r.id != run.id);
            return Ok(true);
        }
        let done = taken.min(run.laid);
        if done > 0 {
            run.laid -= done;
            run.since = now;
            for (_, n) in run
                .batch
                .inputs
                .iter_mut()
                .chain(run.batch.outputs.iter_mut())
            {
                *n = n.saturating_sub(done);
            }
            if run.batch.outputs.iter().all(|(_, n)| *n == 0) {
                self.machine_runs.remove(k);
                return Ok(true);
            }
        }
        let to_cook = run.batch.inputs.first().map_or(0, |(_, n)| *n);
        let mut refused = None;
        while run.laid < to_cook && w.cargo(who).get(&raw).is_some_and(|&n| n > 0) {
            if !lit(w, at) {
                refused = Some(Reason::Refused("the campfire is out".into()));
                break;
            }
            let held = w.cargo(who).get(&raw).copied().unwrap_or(0);
            if let Err(reason) = w.use_on(who, at, &raw) {
                refused = Some(reason);
                break;
            }
            // A full campfire takes the click and leaves the food in the hand.
            if w.cargo(who).get(&raw).copied().unwrap_or(0) >= held {
                refused = Some(Reason::Refused("the campfire takes no more".into()));
                break;
            }
            run.laid += 1;
            run.since = now;
        }
        run.loaded = run.laid > 0;
        let idle = !run.loaded;
        self.machine_runs[k] = run;
        if idle {
            return Err(refused.unwrap_or(Reason::WaitingFor(raw)));
        }
        Ok(false)
    }
}
