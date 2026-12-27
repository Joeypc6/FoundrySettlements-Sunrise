//! BP2: the camp's side of surgery. Bills on a patient, the Operate job's planning and action, the
//! mood an organ harvest costs, and the aging of part items in the stockpile.
//!
//! The rules (chances, gates, numbers) are `surgery.rs`; the part item data is `part_items.rs`. This
//! file is the glue to the camp, kept out of `camp.rs` and `work.rs` so those stay small.

use super::body::{HERBAL_MEDICINE, Kind, Medicine, PartItem, Rng, State, Storage};
use super::camp::{Camp, block_of};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::medical_policy::MedicinePolicy;
use super::part_items;
use super::part_spoil;
use super::people::EventKind;
use super::surgery::{self, Bed, MAX_BILLS, OpBill, OpKind, Patient, PartRef, Refusal, Setting};
use super::work::MEDICINES;
use super::{ColonistId, Counts, Face, Pos, Reason, Work, World, manhattan};
use crate::line;

/// Why a bill could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillError {
    /// The patient already has [`MAX_BILLS`] open bills.
    Full,
    NoPatient,
    /// A Harvest bill is for a living prisoner.
    NotPrisoner,
    /// An Install bill must name an item.
    NoItem,
    /// The same bill is already open.
    Duplicate,
    /// The research node (id) needed to fit the part is not done.
    NeedsResearch(&'static str),
    Refused(Refusal),
}

/// The best medicine item in `have` (an item and its grade), highest potency first.
pub fn best_medicine(have: &dyn Fn(&str) -> u32) -> Option<(&'static str, Medicine)> {
    best_medicine_for(MedicinePolicy::Advanced, have)
}

/// The best medicine item in `have` allowed for surgery under `policy`, highest potency first
/// (prefers dedicated Foundry items over vanilla fallbacks of equal potency).
pub fn best_medicine_for(policy: MedicinePolicy, have: &dyn Fn(&str) -> u32) -> Option<(&'static str, Medicine)> {
    let mut best: Option<(&'static str, Medicine)> = None;
    for (m, _) in MEDICINES {
        let g = Medicine::of_item(m);
        if policy.allows_surgery(g) && have(m) > 0 && best.is_none_or(|(_, bg)| g.potency() > bg.potency()) {
            best = Some((m, g));
        }
    }
    best
}

/// The patient kind a colonist is on the table.
pub fn patient_kind(is_prisoner: bool) -> Patient {
    if is_prisoner { Patient::Prisoner } else { Patient::Colonist }
}

impl Camp {
    // ------------------------------------------------------------------------------- bills

    /// Whether colonist `i` has open bills (it keeps to its bed while it does).
    pub(crate) fn has_open_bills(&self, i: usize) -> bool {
        self.colonists.get(i).is_some_and(|c| !c.ops.is_empty())
    }

    /// Checks a bill against the body without changing anything: the refusals that do not depend on luck.
    pub fn check_bill(&self, id: ColonistId, part: PartRef, op: OpKind, item: Option<&str>) -> Result<(), BillError> {
        let c = self.colonists.get(self.index(id).ok_or(BillError::NoPatient)?).ok_or(BillError::NoPatient)?;
        if op == OpKind::Harvest && c.prisoner.is_none() {
            return Err(BillError::NotPrisoner);
        }
        let idx = part.resolve(&c.body).ok_or(BillError::Refused(Refusal::NoSuchPart))?;
        let mut probe = c.body.clone();
        let mut rng = Rng::new(1);
        let set = Setting::good(10);
        let patient = patient_kind(c.prisoner.is_some());
        let r = match op {
            OpKind::Remove | OpKind::Harvest => surgery::remove(&mut probe, &mut rng, idx, &set, patient).map(|_| ()),
            OpKind::Install => {
                let item = item.ok_or(BillError::NoItem)?;
                if let Some(node) = super::bionics::def(item).and_then(|d| d.install_research()) {
                    // A part for the wrong slot is left to `install` to refuse (the page hides it).
                    if !self.research.has(node) && super::bionics::def(item).is_some_and(|d| d.slot == part.kind) {
                        return Err(BillError::NeedsResearch(node));
                    }
                }
                surgery::install(&mut probe, &mut rng, idx, &PartItem::artificial(item, 1.0), &set).map(|_| ())
            }
        };
        r.map_err(BillError::Refused)
    }

    /// Adds a bill to a patient; the id it got.
    pub fn add_bill(&mut self, id: ColonistId, part: PartRef, op: OpKind, item: Option<String>) -> Result<u32, BillError> {
        let i = self.index(id).ok_or(BillError::NoPatient)?;
        if self.colonists[i].ops.len() >= MAX_BILLS {
            return Err(BillError::Full);
        }
        if op == OpKind::Install && item.is_none() {
            return Err(BillError::NoItem);
        }
        if self.colonists[i].ops.iter().any(|b| b.part == part && b.op == op && b.item == item) {
            return Err(BillError::Duplicate);
        }
        self.check_bill(id, part, op, item.as_deref())?;
        let bill = self.colonists[i].ops.iter().map(|b| b.id).max().map_or(1, |m| m + 1);
        self.colonists[i].ops.push(OpBill { id: bill, part, op, item });
        Ok(bill)
    }

    /// Takes a bill off a patient.
    pub fn remove_bill(&mut self, id: ColonistId, bill: u32) -> bool {
        let Some(i) = self.index(id) else { return false };
        let before = self.colonists[i].ops.len();
        self.colonists[i].ops.retain(|b| b.id != bill);
        before != self.colonists[i].ops.len()
    }

    /// What a bill's operation stands on: a prisoner lies at its cot; a colonist in the bed it sleeps in.
    fn table_of(&self, p: usize) -> Option<(Pos, Bed)> {
        let c = &self.colonists[p];
        let hospital = self.hospital_beds();
        if let Some(b) = c.sickbed.filter(|b| hospital.contains(b)) {
            return Some((b, Bed::Hospital));
        }
        if let Some(pr) = &c.prisoner {
            return Some((pr.cot, Bed::Bed));
        }
        c.sickbed.or_else(|| super::bed_convert::sleep_bed(c).filter(|_| c.asleep)).or(c.bed).map(|b| (b, Bed::Bed))
    }

    /// The conditions of an operation by colonist `doctor` on colonist `patient` with `medicine`.
    pub(crate) fn operation_setting(&self, doctor: usize, patient: usize, medicine: Medicine, w: &dyn World) -> Setting {
        let caps = self.colonists[doctor].body.capacities();
        let table = self.table_of(patient);
        let pos = table.map(|t| t.0);
        let in_bed = self.colonists[patient].asleep || self.colonists[patient].prisoner.is_some();
        let bed = match table {
            Some((_, b)) if in_bed => b,
            _ => Bed::None,
        };
        let cleanliness = pos.and_then(|p| self.rt.rooms.room_at(p)).map(|r| r.stats.cleanliness);
        let light = pos.and_then(|p| self.effective_light_at(w, p)).unwrap_or(1.0);
        Setting {
            skill: self.colonists[doctor].skill(Work::Doctor),
            manipulation: caps.manipulation.min(1.0),
            sight: caps.sight.min(1.0),
            bed,
            cleanliness,
            light,
            medicine,
        }
    }

    /// The success chance a bill's operation has with the best available doctor and medicine (the
    /// Operations page's number): `stock` is what the stockpile holds.
    pub fn predicted_chance(&self, id: ColonistId, part: PartRef, op: OpKind, item: Option<&str>, stock: &Counts) -> Option<f32> {
        let p = self.index(id)?;
        let c = &self.colonists[p];
        let idx = part.resolve(&c.body)?;
        let need = surgery::required_skill(op, item);
        let doctor = self
            .colonists
            .iter()
            .filter(|d| d.id != id && d.prisoner.is_none() && !d.incapable(Work::Doctor) && d.skill(Work::Doctor) >= need)
            .max_by_key(|d| d.skill(Work::Doctor))?;
        let medicine = best_medicine_for(self.medicine_policy_of(c), &|m| stock.get(m).copied().unwrap_or(0)).map_or(Medicine::None, |m| m.1);
        let hospital = !self.hospital_beds().is_empty();
        let room = self.rt.rooms.rooms.iter().find(|r| r.role == super::rooms::Role::Hospital);
        let caps = doctor.body.capacities();
        let set = Setting {
            skill: doctor.skill(Work::Doctor),
            manipulation: caps.manipulation.min(1.0),
            sight: caps.sight.min(1.0),
            bed: if hospital { Bed::Hospital } else { Bed::Bed },
            cleanliness: room.map(|r| r.stats.cleanliness).or(Some(0.0)),
            light: 1.0,
            medicine,
        };
        let op = match op {
            OpKind::Remove | OpKind::Harvest => surgery::Op::Remove(c.body.parts[idx].kind),
            OpKind::Install => match item.and_then(super::bionics::def) {
                Some(d) => surgery::Op::InstallProsthetic(d.tier),
                None => surgery::Op::InstallNatural(super::body::Condition::Fresh),
            },
        };
        Some(surgery::success_chance(&set, op))
    }

    // ------------------------------------------------------------------------------- planning

    /// Drops bills that can no longer be done (the part is gone, the slot is taken ...).
    fn prune_bills(&mut self) {
        for i in 0..self.colonists.len() {
            if self.colonists[i].ops.is_empty() {
                continue;
            }
            let prisoner = self.colonists[i].prisoner.is_some();
            let body = self.colonists[i].body.clone();
            self.colonists[i].ops.retain(|b| {
                let Some(idx) = b.part.resolve(&body) else { return false };
                let mut probe = body.clone();
                let set = Setting::good(10);
                let patient = patient_kind(prisoner);
                match b.op {
                    OpKind::Remove | OpKind::Harvest => surgery::remove(&mut probe, &mut Rng::new(1), idx, &set, patient).is_ok(),
                    OpKind::Install => b.item.as_deref().is_some_and(|it| surgery::install(&mut probe, &mut Rng::new(1), idx, &PartItem::artificial(it, 1.0), &set).is_ok()),
                }
            });
        }
    }

    /// Operate jobs: patients with open bills lie down in a bed (a free hospital bed first), and every
    /// patient in bed with a bill gets one job for the first bill that can be done.
    pub(crate) fn plan_operations(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        if self.colonists.iter().all(|c| c.ops.is_empty()) {
            return;
        }
        let now = self.rt.last_tick.unwrap_or(0);
        self.prune_bills();
        self.rt.op_gaps.clear();
        let mut gaps: Vec<((u32, u32), Reason)> = Vec::new();
        for i in 0..self.colonists.len() {
            if self.colonists[i].ops.is_empty() || self.colonists[i].prisoner.is_some() {
                continue;
            }
            let c = &self.colonists[i];
            let lying = c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Sleep));
            let busy = matches!(c.task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Flee | super::camp::TaskKind::Eat | super::camp::TaskKind::Job(JobKey::Defend { .. })));
            if lying || busy || c.drafted || c.duty.is_some() || c.leaving.is_some() {
                continue;
            }
            if let Some(task) = self.plan_sickbed(i, now) {
                self.abort(i);
                self.colonists[i].task = Some(task);
                self.colonists[i].sick = true;
                self.colonists[i].status = line!("status.foundry_settlements.to_operation", "Going to a bed for an operation");
            }
        }
        for p in 0..self.colonists.len() {
            let c = &self.colonists[p];
            let in_bed = c.prisoner.is_some() || (c.asleep && self.table_of(p).is_some());
            if c.ops.is_empty() || !in_bed {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            for b in &c.ops {
                let item = b.item.clone();
                let have_item = item.as_deref().is_none_or(|it| self.have_part_item(w, c.id.0, it));
                if !have_item {
                    if let Some(g) = item.as_deref().and_then(|it| self.part_gap(w, it)) {
                        gaps.push(((c.id.0, b.id), g));
                    }
                    continue;
                }
                if !self.medicine_policy_of(c).allows_surgery(Medicine::Herbal) {
                    gaps.push(((c.id.0, b.id), Reason::Refused("medicine policy forbids surgery".into())));
                    continue;
                }
                let medicine = best_medicine_for(self.medicine_policy_of(c), &|m| self.stock(w, m)).map_or(HERBAL_MEDICINE, |m| m.0);
                board.push(Job {
                    key: JobKey::Operate { patient: c.id.0, bill: b.id },
                    at: block_of(pos),
                    urgent: false,
                    detail: Detail::Operate { bill: b.id, item, medicine: medicine.to_owned() },
                });
                break;
            }
        }
        self.rt.op_gaps.extend(gaps);
    }

    /// Why the part item is not to be had: nothing of the kind anywhere (`MissingPart`), or only rotten
    /// ones (`PartRotten`). `None` when one is in reach.
    pub(crate) fn part_gap(&self, w: &dyn World, item: &str) -> Option<Reason> {
        if self.have_part_item(w, 0, item) {
            return None;
        }
        if !part_spoil::is_loose_part(item) {
            return Some(Reason::WaitingFor(item.to_owned()));
        }
        let rotten = w.placed_parts().iter().any(|p| p.item == item) || self.colonists.iter().any(|c| c.hand.as_ref().is_some_and(|h| h.item == item));
        Some(if rotten { Reason::PartRotten(item.to_owned()) } else { Reason::MissingPart(item.to_owned()) })
    }

    /// The stages of an operation: fetch the item and the medicine, walk to the bed, operate, then carry
    /// what came out to the stockpile.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stage_operation(
        &self,
        w: &dyn World,
        patient: u32,
        bill: u32,
        item: Option<&str>,
        medicine: &str,
        near: Pos,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let pid = ColonistId(patient);
        let p = self.index(pid).ok_or(Reason::Unloaded)?;
        let b = self.colonists[p].ops.iter().find(|b| b.id == bill).cloned().ok_or_else(|| Reason::Refused("no such bill".into()))?;
        let surgeon_hand = |camp: &Camp| camp.colonists.iter().any(|c| c.hand.as_ref().is_some_and(|h| item == Some(h.item.as_str())) && c.task.as_ref().is_some_and(|t| matches!(&t.kind, super::camp::TaskKind::Job(JobKey::Operate { patient: pp, bill: bb }) if *pp == patient && *bb == bill)));
        match item {
            // A natural part is picked up from a block (the freshest) unless the surgeon already holds it.
            Some(it) if part_spoil::is_loose_part(it) => {
                if !surgeon_hand(self) {
                    let part = self.free_parts(w, it, part_spoil::INSTALL_MAX_ROT).into_iter().min_by(|a, b| a.rot.total_cmp(&b.rot)).ok_or_else(|| self.part_gap(w, it).unwrap_or_else(|| Reason::MissingPart(it.to_owned())))?;
                    stages.push(Stage::new(part.pos, Action::TakePart { pos: part.pos }));
                }
            }
            Some(it) => self.fetch(w, it, 1, near, cargo, stages, reserved)?,
            None => {}
        }
        self.fetch(w, medicine, surgery::medicine_needed(b.op, b.item.as_deref()), near, cargo, stages, reserved)?;
        let at = w.colonist_pos(pid).map(block_of).ok_or(Reason::Unloaded)?;
        let ticks = surgery::work_secs(b.op, b.item.as_deref()) * 20;
        stages.push(Stage::timed(at, Action::Operate { patient, bill }, ticks));
        // What stands in the slot now comes out; it goes to the stockpile.
        let out = b.part.resolve(&self.colonists[p].body).and_then(|idx| match &self.colonists[p].body.parts[idx].state {
            State::Natural => self.colonists[p].body.parts[idx].kind.natural_item().map(str::to_owned),
            State::Fitted { item, .. } => Some(item.clone()),
            State::Missing => None,
        });
        match out {
            // A removed natural part goes to a free freezer cell (it stays in the hand when none is free:
            // the planner then moves it when one appears).
            Some(out) if part_spoil::is_loose_part(&out) => {
                if let Some(cell) = self.freezer_cells(w, at).first().copied() {
                    stages.push(Stage::new(cell, Action::PlacePart { pos: cell }));
                }
            }
            Some(out) => {
                if let Some(dest) = self.rt.stockpiles.iter().copied().filter(|s| !self.hive_hides(*s)).min_by_key(|s| manhattan(*s, at)) {
                    stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: out, count: 1 }));
                }
            }
            None => {}
        }
        Ok(())
    }

    /// Whether colonist `c` may take the Operate job `patient`/`bill`: not on themselves, and their
    /// Medicine skill is enough for it.
    pub(crate) fn may_operate(&self, doctor: usize, patient: u32, bill: u32) -> bool {
        let d = &self.colonists[doctor];
        if d.id.0 == patient {
            return false;
        }
        let Some(p) = self.index(ColonistId(patient)) else { return false };
        let Some(b) = self.colonists[p].ops.iter().find(|b| b.id == bill) else { return false };
        d.skill(Work::Doctor) >= surgery::required_skill(b.op, b.item.as_deref())
    }

    // ------------------------------------------------------------------------------- the action

    /// The surgery itself: the doctor `i` does bill `bill` on colonist `patient`.
    pub(crate) fn do_operate(&mut self, i: usize, w: &mut dyn World, patient: u32, bill: u32, now: u64) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        let Some(p) = self.index(ColonistId(patient)) else { return Ok(true) };
        let Some(b) = self.colonists[p].ops.iter().find(|b| b.id == bill).cloned() else { return Ok(true) };
        if !self.may_operate(i, patient, bill) {
            return Err(Reason::Refused("not skilled enough".into()));
        }
        let Some(idx) = b.part.resolve(&self.colonists[p].body) else {
            self.remove_bill(ColonistId(patient), bill);
            return Ok(true);
        };
        let prisoner = self.colonists[p].prisoner.is_some();
        let kind = patient_kind(prisoner);
        // What the surgeon works with.
        let policy = self.medicine_policy_of(&self.colonists[p]);
        if !policy.allows_surgery(Medicine::Herbal) {
            return Err(Reason::Refused("medicine policy forbids surgery".into()));
        }
        let cargo = w.cargo(id);
        let (med_item, grade) = best_medicine_for(policy, &|m| cargo.get(m).copied().unwrap_or(0)).ok_or_else(|| Reason::WaitingFor(HERBAL_MEDICINE.to_owned()))?;
        let need = surgery::medicine_needed(b.op, b.item.as_deref());
        if cargo.get(med_item).copied().unwrap_or(0) < need {
            return Err(Reason::WaitingFor(med_item.to_owned()));
        }
        let install_item: Option<PartItem> = match (b.op, b.item.as_deref()) {
            // A natural part comes out of the surgeon's hand (TS4: parts are never in cargo or a container).
            (OpKind::Install, Some(it)) if part_spoil::is_loose_part(it) => {
                let held = self.colonists[i].hand.as_ref().filter(|h| h.item == it).ok_or_else(|| Reason::MissingPart(it.to_owned()))?;
                Some(part_spoil::part_item(it, held.hp, held.rot))
            }
            (OpKind::Install, Some(it)) => {
                if cargo.get(it).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(it.to_owned()));
                }
                let data = w.cargo_parts(id).into_iter().find(|(item, _, _)| item == it).and_then(|(_, d, _)| d);
                Some(part_items::part_from_component(it, data))
            }
            _ => None,
        };
        let set = self.operation_setting(i, p, grade, w);
        // A refusal that has nothing to do with luck cancels the bill before anything is used up.
        {
            let mut probe = self.colonists[p].body.clone();
            let mut rng = Rng::new(1);
            let r = match &install_item {
                Some(item) => surgery::install(&mut probe, &mut rng, idx, item, &set).map(|_| ()),
                None => surgery::remove(&mut probe, &mut rng, idx, &set, kind).map(|_| ()),
            };
            match r {
                Err(Refusal::NoBed) => return Err(Reason::NoBed),
                Err(Refusal::Rotten) => {
                    self.remove_bill(ColonistId(patient), bill);
                    self.colonists[i].status = line!("status.foundry_settlements.op_rotten", "The part is rotten: the operation is cancelled");
                    return Ok(true);
                }
                Err(_) => {
                    self.remove_bill(ColonistId(patient), bill);
                    self.colonists[i].status = line!("status.foundry_settlements.op_refused", "The operation cannot be done: cancelled");
                    return Ok(true);
                }
                Ok(()) => {}
            }
        }
        let expected_output = match &self.colonists[p].body.parts[idx].state {
            State::Natural => PartItem::natural(self.colonists[p].body.parts[idx].kind, self.colonists[p].body.eff_hp(idx)),
            State::Fitted { item, .. } => Some(PartItem::artificial(item, self.colonists[p].body.eff_hp(idx))),
            State::Missing => None,
        };
        if let Some(out) = &expected_output {
            let mut consumed: Vec<(&str, u32)> = vec![(med_item, need)];
            if let Some(item) = &install_item {
                if !part_spoil::is_loose_part(&item.item) {
                    consumed.push((item.item.as_str(), 1));
                }
            }
            if !self.can_hold_surgery_output(i, w, &consumed, out) {
                return Err(Reason::NoStorageSpace);
            }
        }
        for _ in 0..need {
            w.consume(id, med_item).map_err(|_| Reason::WaitingFor(med_item.to_owned()))?;
        }
        if let Some(item) = &install_item {
            if part_spoil::is_loose_part(&item.item) {
                self.colonists[i].hand = None;
            } else {
                w.consume(id, &item.item).map_err(|_| Reason::WaitingFor(item.item.clone()))?;
            }
        }
        let c = &mut self.colonists[p];
        let report = match &install_item {
            Some(item) => surgery::install(&mut c.body, &mut c.body_rng, idx, item, &set),
            None => surgery::remove(&mut c.body, &mut c.body_rng, idx, &set, kind),
        };
        let Ok(report) = report else { return Ok(true) };
        if report.success {
            self.remove_bill(ColonistId(patient), bill);
        }
        // NEW-BLOOD1: surgery cuts and amputations drop blood under/beside the hospital bed.
        if let Some(op_at) = w.colonist_pos(ColonistId(patient)).map(super::filth_sources::feet_cell).or(self.colonists[p].bed) {
            self.surgery_blood(w, op_at, install_item.is_none(), !report.success);
        }
        // A natural part that came out is carried in the surgeon's hand (TS4); a prosthetic goes to the
        // stockpile with what the surgeon carries.
        for out in report.item.iter().chain(report.replaced.iter()) {
            if part_spoil::is_loose_part(&out.item) {
                self.hold_part(i, w, out, now);
            } else {
                let _ = w.give_part(id, &out.item, part_items::part_component(out));
            }
        }
        let healer = self.colonists[i].name.clone();
        let victim = self.colonists[p].name.clone();
        // A death on the table ends the colonist the way every death does (once, through `kill_with`).
        match report.died {
            Some(d) => {
                let cause = line!("message.foundry_settlements.op_death", "%s died on the operating table (%s).", victim.clone(), d.line());
                self.kill_with(ColonistId(patient), cause, d.code(), w);
            }
            None => self.sync_body(p, w, now),
        }
        if report.success && (report.mood.colonists < 0.0 || report.mood.patient < 0.0) {
            self.organ_harvested(i, p, &report.mood, now);
        }
        self.colonists[i].status = if report.success {
            line!("status.foundry_settlements.op_done", "Finished operating on %s", victim)
        } else {
            line!("status.foundry_settlements.op_failed", "The operation on %s went wrong", victim)
        };
        self.colonists[p].memory.record(now, EventKind::Treated { by: healer });
        let (delta, why) = if report.success { (3, super::people::CauseKind::Care) } else { (-3, super::people::CauseKind::BadCare) };
        self.bond(id, ColonistId(patient), delta, why, now);
        Ok(true)
    }

    /// What an organ harvest leaves: the memories, and B-4's mood (the colony's, the victim's, a
    /// bloodlust doctor's joy) and the prisoner's faction's anger through [`Camp::note_harvest`].
    fn organ_harvested(&mut self, doctor: usize, patient: usize, mood: &surgery::MoodHit, now: u64) {
        let victim_name = self.colonists[patient].name.clone();
        let victim = (mood.patient < 0.0).then(|| self.colonists[patient].id);
        if victim.is_some() {
            self.colonists[patient].memory.record(now, EventKind::OrganHarvest { who: victim_name.clone() });
        }
        if mood.colonists < 0.0 {
            self.colonists[doctor].memory.record(now, EventKind::OrganHarvest { who: victim_name });
        }
        let prisoner = self.colonists[patient].prisoner.as_ref();
        let (is_prisoner, faction) = (prisoner.is_some(), prisoner.and_then(|p| p.faction_id()));
        let healer = self.colonists[doctor].id;
        self.note_harvest(victim, is_prisoner, faction, healer, now);
    }

    // ------------------------------------------------------------------------------- bodies

    /// What a dead colonist's body item carries: the parts' health and the day of death. `None` for a
    /// prisoner (it has no memorial) or an unknown colonist.
    pub fn body_item_data(&self, id: ColonistId, day: f32) -> Option<part_items::BodyData> {
        let c = self.colonists.get(self.index(id)?)?;
        if c.prisoner.is_some() {
            return None;
        }
        Some(part_items::body_data(&c.body, &c.name, day))
    }

    // ------------------------------------------------------------------------------- parts (TS4)

    /// Whether a part item for the bill is available: a prosthetic in the stockpile, a natural part as a
    /// fresh enough placed block or in the surgeon's hand (`patient` is the bill's patient).
    fn have_part_item(&self, w: &dyn World, _patient: u32, item: &str) -> bool {
        if !part_spoil::is_loose_part(item) {
            return self.stock(w, item) > 0;
        }
        !self.free_parts(w, item, part_spoil::INSTALL_MAX_ROT).is_empty() || self.colonists.iter().any(|c| c.hand.as_ref().is_some_and(|h| h.item == item && h.rot <= part_spoil::INSTALL_MAX_ROT))
    }

    pub(crate) fn free_part_cell(&self, i: usize, w: &dyn World) -> Option<Pos> {
        let here = w.colonist_pos(self.colonists[i].id).map_or(self.center, super::camp::block_of);
        for d in 1..=3i32 {
            for (dx, dz) in [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, -d), (d, -d), (-d, d)] {
                let cell = [here[0] + dx, here[1], here[2] + dz];
                let below = [cell[0], cell[1] - 1, cell[2]];
                if w.block(cell) == super::BlockView::Air
                    && matches!(w.block(below), super::BlockView::Block { ref id, .. } if part_spoil::sturdy_top(id))
                {
                    return Some(cell);
                }
            }
        }
        None
    }

    pub(crate) fn can_hold_surgery_output(&self, i: usize, w: &dyn World, consumed: &[(&str, u32)], out: &PartItem) -> bool {
        if part_spoil::is_loose_part(&out.item) {
            self.colonists[i].hand.is_none() || self.free_part_cell(i, w).is_some()
        } else {
            w.can_store_part_after(self.colonists[i].id, consumed, &out.item, part_items::part_component(out))
        }
    }

    /// Takes a part that came out of a body: into colonist `i`'s hand, else set down on a free cell nearby,
    /// else dropped as a part-data item (the last resort).
    pub(crate) fn hold_part(&mut self, i: usize, w: &mut dyn World, out: &PartItem, now: u64) {
        let id = self.colonists[i].id;
        let part = part_spoil::HeldPart::new(&out.item, out.hp, part_spoil::rot_of_age(out.age_days), now);
        if self.colonists[i].hand.is_none() {
            self.colonists[i].hand = Some(part);
            return;
        }
        let here = w.colonist_pos(id).map_or(self.center, super::camp::block_of);
        for d in 1..=3i32 {
            for (dx, dz) in [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, -d), (d, -d), (-d, d)] {
                let cell = [here[0] + dx, here[1], here[2] + dz];
                let below = [cell[0], cell[1] - 1, cell[2]];
                if w.block(cell) == super::BlockView::Air && matches!(w.block(below), super::BlockView::Block { ref id, .. } if part_spoil::sturdy_top(id)) && w.place_part(id, cell, &part).is_ok() {
                    return;
                }
            }
        }
        let _ = w.spill_part(here, &out.item, part_items::part_component(out));
    }

    // ------------------------------------------------------------------------------- aging

    /// Once per game hour: the part items in the stockpile containers age by `hours` of rot. Stacks with
    /// no component (fresh parts) get one when they age.
    ///
    /// Stub: a container counts as [`Storage::Container`] (rot at half speed); TS3's icebox will make
    /// [`Storage::Cold`] stop it. Items in a colonist's hands and on the ground are not aged here.
    pub(crate) fn part_aging(&mut self, w: &mut dyn World, hours: f32) {
        let days = hours / 24.0;
        let pos: Vec<Pos> = self.rt.stockpiles.clone();
        for at in pos {
            let storage = self.part_storage(at);
            for stack in w.stack_components(at) {
                if let Some(d) = part_items::aged(&stack.item, stack.data, days, storage) {
                    let _ = w.set_stack_component(at, stack.slot, d);
                }
            }
        }
    }

    /// How a container keeps parts: cold (rot stops) in an active ice box, on one, or in a freezer room (a
    /// roofed room below 0 C), else as a plain chest. TS4 stores no part in a container, so this only reads
    /// stacks that were there before (the migration takes them out); the clocks of parts are `part_spoil`'s.
    pub(crate) fn part_storage(&self, at: Pos) -> Storage {
        if self.part_freezer(at) { Storage::Cold } else { Storage::Container }
    }

}

// ------------------------------------------------------------------------------------ the windows' clicks and words

use super::body::Side;
use super::screens::Screen;
use super::Line;

/// What a press on the operations windows does (`ui::operations`).
#[derive(Clone, Debug, PartialEq)]
pub enum OpClick {
    /// Order the operation (the item an Install names).
    Add { id: ColonistId, part: PartRef, op: OpKind, item: Option<String> },
    /// An ordered operation: pressed as a right click (the Cancel button), it is deleted.
    Bill { id: ColonistId, bill: u32 },
}

pub(crate) fn kind_line(kind: Kind) -> Line {
    match kind {
        Kind::Eye => line!("body.foundry_settlements.eye", "eye"),
        Kind::Ear => line!("body.foundry_settlements.ear", "ear"),
        Kind::Jaw => line!("body.foundry_settlements.jaw", "jaw"),
        Kind::Nose => line!("body.foundry_settlements.nose", "nose"),
        Kind::Heart => line!("body.foundry_settlements.heart", "heart"),
        Kind::Lung => line!("body.foundry_settlements.lung", "lung"),
        Kind::Liver => line!("body.foundry_settlements.liver", "liver"),
        Kind::Stomach => line!("body.foundry_settlements.stomach", "stomach"),
        Kind::Kidney => line!("body.foundry_settlements.kidney", "kidney"),
        Kind::Arm => line!("body.foundry_settlements.arm", "arm"),
        Kind::Hand => line!("body.foundry_settlements.hand", "hand"),
        Kind::Finger => line!("body.foundry_settlements.finger", "finger"),
        Kind::Leg => line!("body.foundry_settlements.leg", "leg"),
        Kind::Foot => line!("body.foundry_settlements.foot", "foot"),
        Kind::Toe => line!("body.foundry_settlements.toe", "toe"),
        Kind::Head => line!("body.foundry_settlements.head", "head"),
        Kind::Brain => line!("body.foundry_settlements.brain", "brain"),
        Kind::Torso => line!("body.foundry_settlements.torso", "torso"),
        Kind::Spine => line!("body.foundry_settlements.spine", "spine"),
        Kind::Neck => line!("body.foundry_settlements.neck", "neck"),
    }
}

/// "Left kidney", "Heart".
pub fn part_line(p: PartRef) -> Line {
    match p.side {
        Side::Center => kind_line(p.kind),
        Side::Left => line!("body.foundry_settlements.left_of", "Left %s", kind_line(p.kind)),
        Side::Right => line!("body.foundry_settlements.right_of", "Right %s", kind_line(p.kind)),
    }
}

pub(crate) fn op_line(op: OpKind) -> Line {
    match op {
        OpKind::Remove => line!("operations.foundry_settlements.remove", "Remove"),
        OpKind::Harvest => line!("operations.foundry_settlements.harvest", "Harvest"),
        OpKind::Install => line!("operations.foundry_settlements.install", "Install"),
    }
}

pub(crate) fn chance_line(chance: Option<f32>) -> Line {
    match chance {
        Some(c) => line!("operations.foundry_settlements.chance", "Success: %s%%", format!("{:.0}", c * 100.0)),
        None => line!("operations.foundry_settlements.no_doctor", "No colonist can do this yet"),
    }
}

/// A press on the operations windows; the screen to show next.
pub fn apply_click(camp: &mut Camp, click: &OpClick, right: bool, screen: Screen) -> Option<Screen> {
    match click {
        OpClick::Add { id, part, op, item } => {
            let _ = camp.add_bill(*id, *part, *op, item.clone());
            Some(Screen::Operations(*id))
        }
        OpClick::Bill { id, bill } => {
            if right {
                camp.remove_bill(*id, *bill);
            }
            let _ = screen;
            Some(Screen::Operations(*id))
        }
    }
}

