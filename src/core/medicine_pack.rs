//! #345: doctors and colonists working outside the border carry medicine in their packs.

use super::body::{ADVANCED_MEDICINE, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use super::camp::{Camp, block_of};
use super::claims::Claim;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::work::{MEDICINES, choose_medicine_for};
use super::{ColonistId, Counts, Pos, Work, World};

pub const DOCTOR_PACK: u32 = 3;
pub const TRAVEL_PACK: u32 = 1;

/// Only Foundry's own medicines are packed: the vanilla fallbacks are food and treasure.
fn is_pack_medicine(item: &str) -> bool {
    matches!(item, HERBAL_MEDICINE | INDUSTRIAL_MEDICINE | ADVANCED_MEDICINE)
}

impl Camp {
    fn pack_doctor(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor) == Some(1)
    }

    /// Takes the pack's share of medicine out of what `i` would put away.
    pub(crate) fn keep_pack_medicine(&self, i: usize, cargo: &mut Counts) {
        let mut room = if self.pack_doctor(i) { DOCTOR_PACK } else { TRAVEL_PACK };
        for (item, _) in MEDICINES.iter().filter(|m| is_pack_medicine(m.0)) {
            let Some(n) = cargo.get_mut(*item) else { continue };
            let kept = room.min(*n);
            *n -= kept;
            room -= kept;
        }
        cargo.retain(|_, n| *n > 0);
    }

    /// Puts a restock stop in front of `job` when a doctor, or anyone leaving the border, has no medicine.
    pub(crate) fn restock_medicine(&self, i: usize, w: &dyn World, job: &Job, cargo: &mut Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>, job_stages: &[Stage]) {
        // A fight cannot wait, and a patient's meal may only be taken from food storage.
        if matches!(job.detail, Detail::Defend { .. }) || matches!(job.key, JobKey::FeedPatient { .. }) {
            return;
        }
        let want = if self.pack_doctor(i) {
            DOCTOR_PACK
        } else if !Claim::of(self).holds(job.at) {
            TRAVEL_PACK
        } else {
            return;
        };
        let c = &self.colonists[i];
        if c.prisoner.is_some() || cargo.keys().any(|k| is_pack_medicine(k)) {
            return;
        }
        // The restock never takes a slot the job needs, nor the last one.
        let claimed = job_stages.iter().filter(|s| matches!(s.action, Action::Take { .. } | Action::PickUp { .. })).count();
        let mut slots = w.cargo_free_slots(c.id).saturating_sub(claimed.saturating_add(1));
        if slots == 0 {
            return;
        }
        let near = w.colonist_pos(c.id).map(block_of).unwrap_or(self.center);
        // One of each grade before a second of any, so a minor wound does not leave the doctor with only the best.
        let found = [INDUSTRIAL_MEDICINE, HERBAL_MEDICINE, ADVANCED_MEDICINE].map(|item| (item, self.source(w, item, near, &[])));
        let mut takes = [0u32; 3];
        let mut left = want;
        for round in 0..want {
            for (take, (item, source)) in takes.iter_mut().zip(&found) {
                let free = |(from, have): (Pos, u32)| have.saturating_sub(reserved.iter().filter(|r| r.0 == from && r.1 == *item).map(|r| r.2).sum());
                if left > 0 && source.is_some_and(|s| free(s) > round) && (*take > 0 || slots > 0) {
                    if *take == 0 {
                        slots -= 1;
                    }
                    *take += 1;
                    left -= 1;
                }
            }
        }
        for (n, (item, source)) in takes.into_iter().zip(found) {
            let Some((from, _)) = source.filter(|_| n > 0) else { continue };
            stages.push(Stage { optional: true, ..self.supply_take_stage(w, from, item.to_owned(), n) });
            reserved.push((from, item.to_owned(), n));
            cargo.insert(item.to_owned(), n);
        }
    }

    /// The medicine doctor `i` tends `patient` with: its pack, plus stock while it is at home.
    pub(crate) fn tending_medicine(&self, i: usize, patient: u32, w: &dyn World, cargo: &Counts) -> Option<&'static str> {
        let p = &self.colonists[self.index(ColonistId(patient))?];
        let home = w.colonist_pos(self.colonists[i].id).is_none_or(|pos| Claim::of(self).holds(block_of(pos)));
        // A full pack cannot fetch: tend with what it holds, else bare hands.
        let room = w.cargo_free_slots(self.colonists[i].id) > 0;
        let have = |m: &str| cargo.get(m).copied().unwrap_or(0) + if home && room { self.stock(w, m) } else { 0 };
        choose_medicine_for(&p.body, self.medicine_policy_of(p), &have)?.item
    }
}
