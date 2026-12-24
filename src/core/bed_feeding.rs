//! Feeding a patient (the colony sim's "feed patient"): a downed colonist cannot get their own meal, so a
//! doctor (else anyone with free time) brings one and they eat it where they lie: in a bed, or on the
//! ground while no rescue to a bed is possible, or once they are starving there. A
//! prepared meal goes first, then raw food from the stockpile; rotten food is never brought. The job
//! outranks normal work, not rescue, tending or an operation.

use super::camp::{Camp, HUNGRY, STARVING, TaskKind, block_of, describe};
use super::jobs::{Action, Detail, Job, JobKey};
use super::people::{Standing, standing};
use super::{ColonistId, Pos, Work, World, manhattan, nutrition};
use crate::line;

/// Ticks a patient waits with no food anywhere before the camp is told.
pub const NO_FOOD_NOTE: u64 = 600;

/// A friend brings a resting patient a meal while their hunger is below this.
pub const FRIEND_MEAL_BELOW: f32 = 70.0;
/// Ticks after a friend's meal before the same patient is brought another.
pub const FRIEND_MEAL_EVERY: u64 = 12_000;

/// A meal to bring: where it is taken from (None = already carried) and the item.
pub(crate) type MealAt = (Option<Pos>, String);

/// Food that needs no more work (cooked, baked, a stew), as against raw produce.
pub fn is_prepared(item: &str) -> bool {
    super::food::is_prepared(item)
}

impl Camp {
    /// Whether colonist `p` cannot walk and is hungry, so someone has to bring the meal: always in a
    /// bed; on the ground only while they can't be carried to one (`rescue_possible`) or are starving.
    /// Not while they are being carried: they are fed once laid down.
    pub(crate) fn needs_feeding(&self, w: &dyn World, p: usize) -> bool {
        let c = &self.colonists[p];
        if c.prisoner.is_some() || c.hunger >= HUNGRY || !self.rt.downed.contains(&c.id) || self.carried(c.id) {
            return false;
        }
        c.asleep || c.hunger < STARVING || w.colonist_pos(c.id).is_some_and(|v| !self.rescue_possible(c, block_of(v)))
    }

    /// Resting in bed to recover, able to get up: not downed (that is `needs_feeding`) or a prisoner.
    fn recovering(&self, p: usize) -> bool {
        let c = &self.colonists[p];
        c.sick && c.asleep && c.prisoner.is_none() && !self.rt.downed.contains(&c.id)
    }

    /// Whether colonist `i`, a friend of the recovering `patient`, may take them a meal now. A starving
    /// patient gets up to eat, and one meal is on its way at a time.
    pub(crate) fn friend_meal_due(&self, w: &dyn World, i: usize, patient: ColonistId, now: u64) -> bool {
        let Some(p) = self.index(patient) else { return false };
        let (c, patient_c) = (&self.colonists[i], &self.colonists[p]);
        if i == p || !self.recovering(p) || !(STARVING..FRIEND_MEAL_BELOW).contains(&patient_c.hunger) || c.hunger < HUNGRY || c.recreation.breakdown.is_some() {
            return false;
        }
        let friend = matches!(standing(c.bonds.colonist(patient.0)), Standing::Friendly | Standing::Friend);
        let coming = self.colonists.iter().any(|o| o.task.as_ref().is_some_and(|t| t.stages.iter().any(|s| matches!(&s.action, Action::Feed { patient: q, .. } if *q == patient.0))));
        if !friend || coming || self.rt.meal_retry.get(&patient).is_some_and(|&until| now < until) {
            return false;
        }
        w.colonist_pos(patient).is_some_and(|at| self.patient_meal(w, Some(c.id), block_of(at), now).is_some())
    }

    fn carried(&self, id: ColonistId) -> bool {
        self.rt.carrying.iter().any(|(patient, _)| *patient == id)
    }

    pub(crate) fn plan_feeding(&self, w: &dyn World, board: &mut Vec<Job>) {
        for (p, c) in self.colonists.iter().enumerate() {
            if !self.needs_feeding(w, p) {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            board.push(Job { key: JobKey::FeedPatient { patient: c.id.0 }, at: block_of(pos), urgent: true, detail: Detail::FeedPatient { name: c.name.clone() } });
        }
    }

    /// Whether the rot ledger says some of `item` in the container at `pos` has gone off. Taking takes
    /// the oldest first, so such a container is left alone for that item.
    fn rotten_in(&self, pos: Pos, item: &str, now: u64) -> bool {
        let Some(days) = super::perish::rot_days(item) else { return false };
        let Some(b) = self.ledger.at(pos) else { return false };
        // The ledger is advanced in passes: count the time since this box's last one.
        let since = super::perish::rate(b.temp) * now.saturating_sub(b.last) as f32 / (days * super::perish::DAY);
        b.lots.get(item).is_some_and(|lots| lots.iter().any(|l| l.rot + since >= 1.0))
    }

    /// The meal to bring to a patient lying at `near`: a cook's output still in its station first, then
    /// prepared food carried or stored, then raw food; the nearest of each. Never a rotten one. A
    /// container the carrier lately failed to walk to goes last, but is still food the camp has: they
    /// try again rather than let the patient starve.
    pub(crate) fn patient_meal(&self, w: &dyn World, carrier: Option<ColonistId>, near: Pos, now: u64) -> Option<MealAt> {
        let mut found: Vec<((bool, bool, u8, u32, u32), MealAt)> = Vec::new();
        let rank = |blocked: bool, item: &str, place: u8, d: u32| (blocked, !is_prepared(item), place, d, u32::MAX - nutrition(item).unwrap_or(0));
        let boxes = self.rt.stations.iter().map(|&p| (p, true)).chain(self.food_supply_containers(w).into_iter().map(|p| (p, false)));
        for (pos, station) in boxes {
            let blocked = carrier.is_some_and(|c| self.rt.no_path.contains_key(&(c, pos)));
            for item in w.container(pos).unwrap_or_default().into_keys() {
                // A station's raw items are its input.
                let edible = nutrition(&item).is_some() && (!station || is_prepared(&item));
                if edible && self.available(w, pos, &item) > 0 && self.seed_spare(w, &item) > 0 && !self.rotten_in(pos, &item, now) {
                    if carrier.and_then(|c| self.index(c)).is_some_and(|i| super::infest::forbids(self, &self.colonists[i], pos)) {
                        self.rt.hive_hid.borrow_mut().insert(item.clone());
                        continue;
                    }
                    found.push((rank(blocked, &item, if station { 0 } else if self.rt.stockpiles.contains(&pos) { 2 } else { 3 }, manhattan(pos, near)), (Some(pos), item)));
                }
            }
        }
        if let Some(who) = carrier {
            let gone = |item: &str| self.rt.carry.get(&who).and_then(|held| held.get(item)).is_some_and(|lots| lots.iter().any(|l| l.rot >= 1.0));
            for item in w.cargo(who).into_keys().filter(|k| nutrition(k).is_some() && !gone(k)) {
                found.push((rank(false, &item, 1, 0), (None, item)));
            }
        }
        found.into_iter().min().map(|(_, meal)| meal)
    }

    /// Who brings a meal to `patient`: the nearest doctor not busy with a rescue, tending or surgery
    /// (they drop other work), else the nearest colonist with free time. A starving patient is worth
    /// leaving other work, or bed, for. One who lately failed to walk to all the food comes after all.
    fn feeder_for(&self, w: &dyn World, patient: usize, at: Pos, now: u64) -> Option<usize> {
        let id = self.colonists[patient].id;
        let starving = self.colonists[patient].hunger < STARVING;
        // A wound or an operation waiting for a doctor comes before a meal (their own is not theirs to do).
        let tending_waits = |doctor: ColonistId| {
            self.rt.board.iter().any(|j| matches!(j.key, JobKey::Treat { patient: p } | JobKey::Operate { patient: p, .. } if p != doctor.0) && !self.rt.claims.contains_key(&j.key) && !self.rt.backoff.contains_key(&j.key))
        };
        (0..self.colonists.len())
            .filter_map(|i| {
                let c = &self.colonists[i];
                if c.id == id || super::infest::keeps_out(self, c, at) || c.sick || c.prisoner.is_some() || c.leaving.is_some() || c.mind.active.is_some() || self.off_board(i) || self.rt.downed.contains(&c.id) {
                    return None;
                }
                let doctor = c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor) == Some(1);
                if doctor && tending_waits(c.id) {
                    return None;
                }
                let free = match c.task.as_ref().map(|t| &t.kind) {
                    None | Some(TaskKind::Recreate { .. }) => true,
                    Some(TaskKind::Order | TaskKind::Flee | TaskKind::Eat) => return None,
                    Some(TaskKind::Job(JobKey::Defend { .. } | JobKey::Rescue { .. } | JobKey::Treat { .. } | JobKey::Operate { .. } | JobKey::FeedPatient { .. })) => return None,
                    _ => false,
                };
                let free = free && !c.asleep;
                if !(free || starving || doctor && !c.asleep) {
                    return None;
                }
                let here = block_of(w.colonist_pos(c.id)?);
                // Stuck: no meal they may fetch past a hive, or only one they lately failed to walk to.
                let stuck = match self.patient_meal(w, Some(c.id), at, now) {
                    Some((src, _)) => src.is_some_and(|src| self.rt.no_path.contains_key(&(c.id, src))),
                    None => !self.infest_sites.is_empty(),
                };
                Some(((stuck, !doctor, c.asleep, !free, manhattan(here, at)), i))
            })
            .min()
            .map(|(_, i)| i)
    }

    /// Sends someone to each hungry patient. Returns those the camp has no food for, with who would
    /// have brought it.
    pub(crate) fn send_feeders(&mut self, w: &mut dyn World, now: u64) -> Vec<(ColonistId, Option<ColonistId>)> {
        let mut unfed = Vec::new();
        let jobs: Vec<Job> = self.rt.board.iter().filter(|j| matches!(j.key, JobKey::FeedPatient { .. }) && !self.rt.claims.contains_key(&j.key) && !self.rt.backoff.contains_key(&j.key)).cloned().collect();
        for job in jobs {
            let JobKey::FeedPatient { patient } = job.key else { continue };
            let Some(p) = self.index(ColonistId(patient)) else { continue };
            if !self.needs_feeding(&*w, p) {
                continue;
            }
            let feeder = self.feeder_for(w, p, job.at, now);
            let carrier = feeder.map(|i| self.colonists[i].id);
            self.rt.acting = carrier;
            if self.patient_meal(w, carrier, job.at, now).is_none() {
                unfed.push((ColonistId(patient), carrier));
            } else if let Some(i) = feeder {
                match self.stage_job(i, &job, &*w, now) {
                    Ok(task) => {
                        self.abort(i);
                        if std::mem::take(&mut self.colonists[i].asleep) {
                            let _ = w.sleep(self.colonists[i].id, None);
                        }
                        self.rt.claims.insert(job.key.clone(), self.colonists[i].id);
                        self.colonists[i].status = describe(&job);
                        self.colonists[i].task = Some(task);
                    }
                    Err(reason) => {
                        self.rt.backoff.insert(job.key.clone(), (now + super::camp::BACKOFF_TICKS, reason));
                    }
                }
            }
            self.rt.acting = None;
        }
        unfed
    }

    /// Says why a patient goes hungry: on them, on the one who would feed them (unless busy with other
    /// work), and to the camp once when it lasts.
    pub(crate) fn report_unfed(&mut self, unfed: &[(ColonistId, Option<ColonistId>)], now: u64) {
        // Fed, up again, or food found: the reason goes.
        self.rt.unfed.retain(|id, _| unfed.iter().any(|u| u.0 == *id));
        for &(patient, feeder) in unfed {
            let Some(p) = self.index(patient) else { continue };
            let name = self.colonists[p].name.clone();
            let abed = self.colonists[p].asleep;
            self.colonists[p].status = if abed {
                line!("status.foundry_settlements.no_food_in_bed", "Hungry in bed: no food")
            } else {
                line!("status.foundry_settlements.no_food_on_ground", "Hungry on the ground: no food")
            };
            if let Some(i) = feeder.and_then(|id| self.index(id)) {
                if matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), None | Some(TaskKind::Recreate { .. })) {
                    self.colonists[i].status = line!("status.foundry_settlements.no_patient_food", "No food for %s", name.clone());
                }
            }
            let (since, told) = self.rt.unfed.entry(patient).or_insert((now, false));
            if !*told && now >= *since + NO_FOOD_NOTE {
                *told = true;
                self.rt.jail.notes.push(if abed {
                    line!("message.foundry_settlements.patient_no_food", "%s lies hungry in bed and the camp has no food to bring.", name)
                } else {
                    line!("message.foundry_settlements.patient_no_food_ground", "%s lies hungry on the ground and the camp has no food to bring.", name)
                });
            }
        }
    }

    /// Stages: take the meal (unless carried), carry it to the patient's side and serve it.
    pub(crate) fn stage_feeding(&self, w: &dyn World, i: usize, patient: u32, stages: &mut Vec<super::jobs::Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), super::Reason> {
        use super::jobs::Stage;
        let lies = w.colonist_pos(ColonistId(patient)).map(block_of).ok_or(super::Reason::Unloaded)?;
        let id = self.colonists[i].id;
        let (src, item) = self.patient_meal(w, Some(id), lies, w.time()).ok_or(super::Reason::NoFood)?;
        if let Some(src) = src {
            // A cooking station gives its output from below.
            let face = if self.rt.stations.contains(&src) { super::Face::Down } else { super::Face::Up };
            stages.push(if face == super::Face::Down { Stage::new(src, Action::Take { from: src, face, item: item.clone(), count: 1, plain: false }) } else { self.supply_take_stage(w, src, item.clone(), 1) });
            reserved.push((src, item.clone(), 1));
        }
        let from = w.colonist_pos(id).map_or(lies, block_of);
        stages.push(Stage::timed(super::work::tending_spot(w, lies, from), Action::Feed { patient, item }, 20));
        Ok(())
    }

    /// The meal reaches the patient: the patient eats it out of the feeder's hands.
    pub(crate) fn serve_meal(&mut self, i: usize, w: &mut dyn World, patient: ColonistId, item: &str, now: u64) -> Result<bool, super::Reason> {
        let id = self.colonists[i].id;
        // Up and about again (or gone): the meal stays with the feeder, to be stored.
        // So it does when they are on someone's shoulders just now.
        let waiting = |p: usize| {
            self.rt.downed.contains(&patient) && !self.carried(patient) || self.recovering(p) && self.colonists[p].hunger < FRIEND_MEAL_BELOW
        };
        let Some(p) = self.index(patient).filter(|&p| waiting(p)) else { return Ok(true) };
        w.consume(id, item)?;
        if !self.rt.downed.contains(&patient) {
            self.rt.meal_retry.insert(patient, now + FRIEND_MEAL_EVERY);
        }
        let sat = super::research_effects::saturation_mult(self);
        let gain = super::food::colonist_nutrition(item, self.rt.rules.food_rebalance)
            .map_or_else(|| nutrition(item).unwrap_or(1) as f32 * 5.0 * sat, |n| n * 5.0 * sat);
        self.ate_from(i, p, item, now);
        let c = &mut self.colonists[p];
        c.hunger = (c.hunger + gain).min(super::camp::FULL);
        self.bond(id, patient, 3, super::people::CauseKind::Care, now);
        Ok(true)
    }
}
