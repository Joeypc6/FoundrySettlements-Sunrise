//! #416: a doctor tends a wounded guest resting in a bed, under the colony's guest medicine rule.

use super::body::{Body, Damage, Kind, Medicine, Side, tend_quality};
use super::camp::{Camp, Task, TaskKind, block_of};
use super::events::{HEAL_FOR, Rescue, Role};
use super::jobs::{Action, Stage};
use super::medical_policy::{MedGroup, MedicinePolicy};
use super::medicine_pack::choose_pack_first;
use super::work::{Pick, tending_spot};
use super::{Reason, Work, World};
use crate::line;

/// The best tending takes off half of this share of the guest's rest per point of quality.
const REST_SAVED_PER_QUALITY: f32 = 0.5;

/// A guest has no body record: the crash left a bleeding wound, for the Smart rule to weigh.
fn crash_wound() -> Body {
    let mut body = Body::new();
    if let Some(torso) = body.find(Kind::Torso, Side::Center) {
        body.hurt(torso, 8.0, Damage::Cut);
    }
    body
}

impl Camp {
    /// The bed of `guest` while it rests wounded and untended.
    fn untended_guest(&self, guest: u128) -> Option<[i32; 3]> {
        let g = self
            .trade
            .guests
            .iter()
            .find(|g| g.uuid == guest && !g.tended && !g.leaving)?;
        match g.role {
            Role::Survivor {
                rescue: Rescue::Resting { bed, .. },
                ..
            } => Some(bed),
            _ => None,
        }
    }

    fn guest_medicine(&self, i: usize, w: &dyn World, cargo: &super::Counts) -> Option<Pick> {
        choose_pack_first(
            &crash_wound(),
            self.medicine_default(MedGroup::Guest),
            cargo,
            &|m| self.stock_for(i, w, m),
        )
    }

    pub(crate) fn send_guest_tenders(&mut self, w: &mut dyn World, now: u64) {
        if self.medicine_default(MedGroup::Guest) == MedicinePolicy::NoCare
            || self.raids.active.is_some()
        {
            return;
        }
        let waiting: Vec<u128> = self
            .trade
            .guests
            .iter()
            .map(|g| g.uuid)
            .filter(|&u| self.untended_guest(u).is_some())
            .collect();
        for guest in waiting {
            let claimed = self.colonists.iter().any(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::TendGuest { guest: g }) if *g == guest));
            if claimed || self.rt.guest_retry.get(&guest).is_some_and(|&t| now < t) {
                continue;
            }
            let Some(lies) = w.guest_pos(guest).map(block_of) else {
                continue;
            };
            let doctor = (0..self.colonists.len())
                .filter(|&i| {
                    let c = &self.colonists[i];
                    (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor).is_some())
                        && c.prisoner.is_none()
                        && c.order.is_none()
                        && c.mind.active.is_none()
                        && !c.sick
                        && !c.asleep
                        && !c.is_child(now)
                        && !self.off_board(i)
                        && !self.rt.downed.contains(&c.id)
                        && !super::infest::keeps_out(self, c, lies)
                        && matches!(
                            c.task.as_ref().map(|t| &t.kind),
                            None | Some(TaskKind::Loiter | TaskKind::Recreate { .. })
                        )
                })
                .max_by_key(|&i| self.colonists[i].skill(Work::Doctor));
            let Some(i) = doctor else { return };
            let id = self.colonists[i].id;
            let cargo = w.cargo(id);
            let Some(pick) = self.guest_medicine(i, &*w, &cargo) else {
                continue;
            };
            let from = w.colonist_pos(id).map_or(lies, block_of);
            let mut stages = Vec::new();
            let mut reserved = Vec::new();
            if let Some(item) = pick.item {
                self.rt.acting = Some(id);
                let fetched = self.fetch(&*w, item, 1, lies, &cargo, &mut stages, &mut reserved);
                self.rt.acting = None;
                if fetched.is_err() {
                    continue;
                }
            }
            for (at, item, n) in &reserved {
                self.reserve(*at, item, *n);
            }
            let action = Action::TendGuest {
                guest,
                item: pick.item.unwrap_or_default().to_owned(),
            };
            stages.push(Stage::timed(tending_spot(&*w, lies, from), action, 30));
            if super::infest::barred(self, &self.colonists[i], &stages) {
                for (at, item, n) in &reserved {
                    self.unreserve(*at, item, *n);
                }
                continue;
            }
            self.abort(i);
            self.colonists[i].task = Some(Task::new(
                TaskKind::TendGuest { guest },
                stages,
                reserved,
                now,
            ));
            self.colonists[i].status = line!(
                "ui.foundry_settlements.activity_tending_guest",
                "Tending a guest"
            );
        }
    }

    pub(crate) fn tend_guest(
        &mut self,
        i: usize,
        w: &mut dyn World,
        guest: u128,
        item: &str,
        now: u64,
    ) -> Result<bool, Reason> {
        if self.untended_guest(guest).is_none() {
            return Ok(true);
        }
        let medicine = Medicine::of_item(item);
        if !self.medicine_default(MedGroup::Guest).allows(medicine) {
            return Err(Reason::Refused("medicine rule changed".into()));
        }
        let id = self.colonists[i].id;
        if !item.is_empty() {
            w.consume(id, item)
                .map_err(|_| Reason::WaitingFor(item.to_owned()))?;
        }
        let bonus = if self.research.has("Medicine") {
            0.1
        } else {
            0.0
        };
        let skill = self.colonists[i].skill(Work::Doctor);
        let quality = tend_quality(&mut self.colonists[i].body_rng, skill, medicine, 1.0, bonus);
        let saved = (HEAL_FOR as f32 * REST_SAVED_PER_QUALITY * quality) as u64;
        let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == guest) else {
            return Ok(true);
        };
        if let Role::Survivor {
            rescue: Rescue::Resting { since, .. },
            ..
        } = &mut g.role
        {
            *since = since.saturating_sub(saved);
        }
        g.tended = true;
        let name = g.name.clone();
        self.colonists[i].status = line!(
            "status.foundry_settlements.tending",
            "Tending %s (%s/%s)",
            name,
            1u32,
            1u32
        );
        self.colonists[i].fading.practised(Work::Doctor);
        self.colonists[i]
            .title_progress
            .record("patients_treated", 1, now / 24_000);
        Ok(true)
    }
}
