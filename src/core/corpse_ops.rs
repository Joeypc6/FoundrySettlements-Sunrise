//! #329: operations on the dead. A doctor takes a part out of a body lying in the camp; no bed and no medicine.
use super::body::{Body, Rng, State};
use super::camp::Camp;
use super::corpses::{Corpse, Origin};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::operations::BillError;
use super::people::EventKind;
use super::surgery::{self, MAX_BILLS, OpBill, OpKind, PartRef, Patient, Refusal, Setting};
use super::{part_items, part_spoil, Pos, Reason, World};
use crate::line;

const DAY: f32 = 24_000.0;

fn body_of(c: &Corpse) -> Option<Body> {
    if let Some(s) = &c.snapshot {
        return Some(s.colonist.body.clone());
    }
    if let Some(b) = &c.cut {
        return Some(b.clone());
    }
    c.look.as_ref().and_then(|l| l.legacy_body.as_ref()).map(part_items::body_from_data)
}

fn patient_of(c: &Corpse, now: u64) -> Patient {
    let age_days = now.saturating_sub(c.died) as f32 / DAY;
    if c.origin == Origin::Colonist { Patient::DeadColonist { age_days } } else { Patient::Corpse { age_days } }
}

/// The part a command word names: `kidney` or `kidney_left` (the first match, left before right).
pub fn part_named(text: &str) -> Option<PartRef> {
    let body = Body::new();
    let text = text.to_ascii_lowercase();
    let (kind, side) = match text.rsplit_once('_') {
        Some((k, "left")) => (k, Some(super::body::Side::Left)),
        Some((k, "right")) => (k, Some(super::body::Side::Right)),
        _ => (text.as_str(), None),
    };
    let idx = body.parts.iter().position(|p| format!("{:?}", p.kind).to_ascii_lowercase() == kind && side.is_none_or(|s| p.side == s))?;
    PartRef::of(&body, idx)
}

impl Camp {
    fn corpse_index(&self, corpse: u32) -> Option<usize> {
        self.corpses.iter().position(|c| c.id == corpse && c.human)
    }

    /// Checks a bill on a body without changing anything.
    pub fn check_corpse_bill(&self, corpse: u32, part: PartRef, now: u64) -> Result<(), BillError> {
        let c = &self.corpses[self.corpse_index(corpse).ok_or(BillError::NoPatient)?];
        let mut probe = body_of(c).ok_or(BillError::NoPatient)?;
        let idx = part.resolve(&probe).ok_or(BillError::Refused(Refusal::NoSuchPart))?;
        surgery::remove(&mut probe, &mut Rng::new(1), idx, &Setting::good(10), patient_of(c, now)).map(|_| ()).map_err(BillError::Refused)
    }

    /// Orders the removal of `part` from the body `corpse`; the bill id.
    pub fn add_corpse_bill(&mut self, corpse: u32, part: PartRef, now: u64) -> Result<u32, BillError> {
        let k = self.corpse_index(corpse).ok_or(BillError::NoPatient)?;
        if self.corpses[k].ops.len() >= MAX_BILLS {
            return Err(BillError::Full);
        }
        if self.corpses[k].ops.iter().any(|b| b.part == part) {
            return Err(BillError::Duplicate);
        }
        self.check_corpse_bill(corpse, part, now)?;
        let ops = &mut self.corpses[k].ops;
        let id = ops.iter().map(|b| b.id).max().map_or(1, |m| m + 1);
        ops.push(OpBill { id, part, op: OpKind::Remove, item: None });
        Ok(id)
    }

    pub fn remove_corpse_bill(&mut self, corpse: u32, bill: u32) -> bool {
        let Some(k) = self.corpse_index(corpse) else { return false };
        let before = self.corpses[k].ops.len();
        self.corpses[k].ops.retain(|b| b.id != bill);
        before != self.corpses[k].ops.len()
    }

    /// One Operate job for each body lying in the camp that has a bill (not one in someone's arms).
    pub(crate) fn plan_corpse_operations(&self, board: &mut Vec<Job>) {
        for c in &self.corpses {
            let Some(b) = c.ops.first() else { continue };
            if !c.placed || c.human == false || self.corpse_aloft(c) {
                continue;
            }
            board.push(Job { key: JobKey::OperateCorpse { corpse: c.id, bill: b.id }, at: c.pos, urgent: false, detail: Detail::OperateCorpse { bill: b.id } });
        }
    }

    /// Whether colonist `doctor` may take the job: the Medicine skill the bill needs.
    pub(crate) fn may_operate_corpse(&self, doctor: usize, corpse: u32, bill: u32) -> bool {
        let Some(k) = self.corpse_index(corpse) else { return false };
        let Some(b) = self.corpses[k].ops.iter().find(|b| b.id == bill) else { return false };
        self.colonists.get(doctor).is_some_and(|d| d.skill(super::Work::Doctor) >= surgery::required_skill(b.op, b.item.as_deref()))
    }

    /// The stages: walk to the body, cut, then carry the part to a free freezer cell (or the stockpile).
    pub(crate) fn stage_corpse_operation(&self, w: &dyn World, corpse: u32, bill: u32, stages: &mut Vec<Stage>) -> Result<(), Reason> {
        let k = self.corpse_index(corpse).ok_or_else(|| Reason::Refused("no corpse".into()))?;
        let c = &self.corpses[k];
        let b = c.ops.iter().find(|b| b.id == bill).ok_or_else(|| Reason::Refused("no such bill".into()))?;
        if self.corpse_aloft(c) {
            return Err(Reason::Refused("carried by someone".into()));
        }
        let at: Pos = c.pos;
        stages.push(Stage::timed(at, Action::OperateCorpse { corpse, bill }, surgery::work_secs(b.op, None) * 20));
        let out = body_of(c).and_then(|body| {
            let idx = b.part.resolve(&body)?;
            match &body.parts[idx].state {
                State::Natural => body.parts[idx].kind.natural_item().map(str::to_owned),
                State::Fitted { item, .. } => Some(item.clone()),
                State::Missing => None,
            }
        });
        match out {
            Some(out) if part_spoil::is_loose_part(&out) => {
                if let Some(cell) = self.freezer_cells(w, at).first().copied() {
                    stages.push(Stage::new(cell, Action::PlacePart { pos: cell }));
                }
            }
            Some(out) => {
                if let Some(dest) = self.rt.stockpiles.iter().copied().filter(|s| !self.hive_hides(*s)).min_by_key(|s| super::manhattan(*s, at)) {
                    stages.push(Stage::new(dest, Action::Put { to: dest, face: super::Face::Up, item: out, count: 1 }));
                }
            }
            None => {}
        }
        Ok(())
    }

    /// The cut itself: the doctor `i` does bill `bill` on the body `corpse`.
    pub(crate) fn do_operate_corpse(&mut self, i: usize, w: &mut dyn World, corpse: u32, bill: u32, now: u64) -> Result<bool, Reason> {
        let Some(k) = self.corpse_index(corpse) else { return Ok(true) };
        let Some(b) = self.corpses[k].ops.iter().find(|b| b.id == bill).cloned() else { return Ok(true) };
        if self.corpse_aloft(&self.corpses[k]) {
            return Err(Reason::Refused("carried by someone".into()));
        }
        if !self.may_operate_corpse(i, corpse, bill) {
            return Err(Reason::Refused("not skilled enough".into()));
        }
        let Some(mut body) = body_of(&self.corpses[k]) else {
            self.remove_corpse_bill(corpse, bill);
            return Ok(true);
        };
        let Some(idx) = b.part.resolve(&body) else {
            self.remove_corpse_bill(corpse, bill);
            return Ok(true);
        };
        let set = Setting::good(self.colonists[i].skill(super::Work::Doctor));
        let mut rng = Rng::new(u64::from(corpse) ^ now);
        let report = match surgery::remove(&mut body, &mut rng, idx, &set, patient_of(&self.corpses[k], now)) {
            Ok(r) => r,
            Err(r) => {
                self.remove_corpse_bill(corpse, bill);
                self.colonists[i].status = if r == Refusal::Rotten {
                    line!("status.foundry_settlements.op_rotten", "The part is rotten: the operation is cancelled")
                } else {
                    line!("status.foundry_settlements.op_refused", "The operation cannot be done: cancelled")
                };
                return Ok(true);
            }
        };
        for out in report.item.iter().chain(report.replaced.iter()) {
            if !self.can_hold_surgery_output(i, w, &[], out) {
                return Err(Reason::NoStorageSpace);
            }
        }
        let name = self.corpses[k].name.clone();
        let sig = super::body_look::limb_states(&body);
        let head_missing = body.find(super::body::Kind::Head, super::body::Side::Center).is_some_and(|h| matches!(body.parts[h].state, super::body::State::Missing));
        let c = &mut self.corpses[k];
        match c.snapshot.as_mut() {
            Some(s) => s.colonist.body = body,
            None => c.cut = Some(body),
        }
        if let Some(look) = c.look.as_mut() {
            look.limbs = if sig.is_natural() { Vec::new() } else { super::body_look::encode(&sig) };
            look.head_missing = head_missing;
        }
        self.remove_corpse_bill(corpse, bill);
        let id = self.colonists[i].id;
        for out in report.item.iter().chain(report.replaced.iter()) {
            if part_spoil::is_loose_part(&out.item) {
                self.hold_part(i, w, out, now);
            } else {
                let _ = w.give_part(id, &out.item, part_items::part_component(out));
            }
        }
        if report.mood.colonists < 0.0 {
            self.colonists[i].memory.record(now, EventKind::OrganHarvest { who: name });
            self.note_harvest(None, false, None, id, now);
        }
        self.colonists[i].status = line!("status.foundry_settlements.op_done_body", "Finished the cut on %s", self.corpses[k].name.clone());
        Ok(true)
    }
}
