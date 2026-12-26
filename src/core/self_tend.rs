//! #346: a wounded colonist with no doctor at hand treats itself, or only bandages below the skill gate.

use super::body::{Body, Wound};
use super::camp::{Camp, Task, TaskKind, block_of};
use super::jobs::{Action, JobKey, Stage};
use super::medicine_pack::choose_pack_first;
use super::{Work, World, manhattan};

/// A doctor this close is waited for, even a busy one.
pub(crate) const DOCTOR_NEAR: u32 = 16;

/// The untended wounds someone can work on alone: no sickness and no heart attack.
pub(crate) fn own_wounds(body: &Body) -> Vec<Wound> {
    let mut wounds = body.needing_tend();
    wounds.retain(|w| {
        w.injury != super::disease_outbreak::SICKNESS && w.injury != super::heart_attack::CARDIAC
    });
    wounds
}

impl Camp {
    pub(crate) fn tends_self(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Treat { patient })) if *patient == c.id.0)
    }

    /// What colonist `i` can treat on themself: all from the skill gate up; below it, a doctor still keeps up the care of
    /// their own conditions, which may have nobody else.
    pub(crate) fn own_care(&self, i: usize, now: u64) -> Vec<Wound> {
        let c = &self.colonists[i];
        let mut care = own_wounds(&c.body);
        if c.skill(Work::Doctor) < self.rt.rules.self_tend_min_skill.max(0) as u32 {
            care.retain(|w| super::chronic::condition_of(w).is_some() && self.is_able_doctor(i, now));
        }
        care
    }

    fn doctor_at_hand(&self, patient: usize, w: &dyn World, at: super::Pos, now: u64) -> bool {
        self.colonists.iter().enumerate().any(|(j, c)| {
            j != patient
                && !super::infest::keeps_out(self, c, at)
                && (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor).is_some())
                && c.prisoner.is_none()
                && !c.sick
                && !c.asleep
                && c.mind.active.is_none()
                && !self.off_board(j)
                && !self.rt.downed.contains(&c.id)
                && !c.is_child(now)
                && w.colonist_pos(c.id)
                    .is_some_and(|p| c.task.is_none() || manhattan(block_of(p), at) <= DOCTOR_NEAR)
        })
    }

    pub(crate) fn send_self_tenders(&mut self, w: &mut dyn World, now: u64) {
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            let key = JobKey::Treat { patient: c.id.0 };
            if c.body.death().is_some()
                || c.body.capacities().is_downed()
                || c.prisoner.is_some()
                || c.drafted
                || c.order.is_some()
                || c.mind.active.is_some()
                || c.is_child(now)
                || self.off_board(i)
                || self.rt.claims.contains_key(&key)
                || matches!(
                    c.task.as_ref().map(|t| &t.kind),
                    Some(
                        TaskKind::Order
                            | TaskKind::Flee
                            | TaskKind::Job(
                                JobKey::Defend { .. }
                                    | JobKey::Rescue { .. }
                                    | JobKey::Treat { .. }
                                    | JobKey::Operate { .. }
                            )
                    )
                )
            {
                continue;
            }
            let care = self.own_care(i, now);
            if care.is_empty() && c.body.bleed_rate() <= 0.0 {
                continue;
            }
            // The care of conditions can wait for the morning.
            if c.asleep && c.body.bleed_rate() <= 0.0 && care.iter().all(|w| super::chronic::condition_of(w).is_some()) {
                continue;
            }
            let id = c.id;
            let Some(at) = w.colonist_pos(id).map(block_of) else {
                continue;
            };
            let cargo = w.cargo(id);
            let Some(pick) = choose_pack_first(&c.body, self.medicine_policy_of(c), &cargo, &|_| 0) else {
                continue;
            };
            if super::infest::hive_keeps_out(self, c, at) || self.doctor_at_hand(i, &*w, at, now) {
                continue;
            }
            let item = if care.is_empty() {
                ""
            } else {
                pick.item.unwrap_or_default()
            };
            let of = care.len().clamp(1, 255) as u8;
            let stages = (0..of)
                .map(|step| {
                    Stage::timed(
                        at,
                        Action::Treat {
                            patient: id.0,
                            item: item.to_owned(),
                            step,
                            of,
                        },
                        30,
                    )
                })
                .collect();
            self.abort(i);
            if std::mem::take(&mut self.colonists[i].asleep) {
                let _ = w.sleep(id, None);
            }
            w.stop(id);
            self.rt.claims.insert(key.clone(), id);
            self.colonists[i].task = Some(Task::new(TaskKind::Job(key), stages, vec![], now));
        }
    }
}
