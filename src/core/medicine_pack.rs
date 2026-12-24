//! #345: doctors and colonists working outside the border carry medicine in their packs.

use super::body::{ADVANCED_MEDICINE, Body, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, Rng};
use super::camp::{Camp, block_of};
use super::claims::Claim;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::medical_policy::MedicinePolicy;
use super::work::{MEDICINES, Pick, choose_medicine_for};
use super::{ColonistId, Counts, Pos, Work, World};
use std::collections::BTreeMap;

pub const DOCTOR_PACK: u32 = 3;
pub const TRAVEL_PACK: u32 = 1;
/// Chance that a deep structure chest holds advanced medicine.
pub const DEEP_CHEST_CHANCE: f32 = 0.125;

/// Advanced medicine a filled chest of `table` adds: none, or one or two from a deep structure.
pub fn deep_chest_medicine(table: &str, rng: &mut Rng) -> u32 {
    if !super::revival::DEEP_CHEST_LOOT_TABLES.contains(&table) || !rng.chance(DEEP_CHEST_CHANCE) {
        return 0;
    }
    if rng.chance(0.5) { 2 } else { 1 }
}

/// Only Foundry's own medicines are packed: the vanilla fallbacks are food and treasure.
pub(crate) fn is_pack_medicine(item: &str) -> bool {
    matches!(item, HERBAL_MEDICINE | INDUSTRIAL_MEDICINE | ADVANCED_MEDICINE)
}

/// The pack goes first; stock counts only when the pack holds no medicine the patient may take.
pub(crate) fn choose_pack_first(body: &Body, policy: MedicinePolicy, pack: &Counts, stock: &dyn Fn(&str) -> u32) -> Option<Pick> {
    let packed = |m: &str| pack.get(m).copied().unwrap_or(0);
    let own = choose_medicine_for(body, policy, &|m| if is_pack_medicine(m) { packed(m) } else { 0 })?;
    if own.item.is_some() {
        return Some(own);
    }
    choose_medicine_for(body, policy, &|m| packed(m) + stock(m))
}

/// The best Foundry medicine a pack holds.
pub(crate) fn best_pack_medicine(pack: &Counts) -> Option<&'static str> {
    [ADVANCED_MEDICINE, INDUSTRIAL_MEDICINE, HERBAL_MEDICINE].into_iter().find(|m| pack.get(*m).is_some_and(|&n| n > 0))
}

impl Camp {
    pub(crate) fn pack_doctor(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor) == Some(1)
    }

    /// Takes the pack's share of medicine out of what `i` would put away.
    pub(crate) fn keep_pack_medicine(&self, i: usize, cargo: &mut Counts) {
        let mut room = u32::from(self.loadout_of(i).medicine);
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
        self.pack_medicine_for(i, w, job.at, cargo, stages, reserved, job_stages);
    }

    /// The restock itself, for colonist `i` on its way to `dest`.
    fn pack_medicine_for(&self, i: usize, w: &dyn World, dest: Pos, cargo: &mut Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>, job_stages: &[Stage]) {
        let want = u32::from(self.loadout_of(i).medicine);
        if want == 0 || (!self.pack_doctor(i) && Claim::of(self).holds(dest)) {
            return;
        }
        let c = &self.colonists[i];
        if c.prisoner.is_some() || cargo.keys().any(|k| is_pack_medicine(k)) {
            return;
        }
        // The restock never takes a slot the job needs, nor the last one.
        let claimed = job_stages.iter().filter(|s| matches!(s.action, Action::Take { .. } | Action::TakeSturdiest { .. } | Action::PickUp { .. })).count();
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

    /// #345: the pickup a drafted colonist makes at home before it goes to `post`.
    pub(crate) fn draft_medicine(&self, i: usize, w: &dyn World, post: Pos) -> (Vec<Stage>, Vec<(Pos, String, u32)>) {
        let (mut stages, mut reserved) = (Vec::new(), Vec::new());
        let id = self.colonists[i].id;
        // One already outside does not walk back for it.
        if w.colonist_pos(id).is_some_and(|p| Claim::of(self).holds(block_of(p))) {
            let mut cargo = w.cargo(id);
            self.pack_medicine_for(i, w, post, &mut cargo, &mut stages, &mut reserved, &[]);
        }
        (stages, reserved)
    }

    /// A drafted colonist that cannot get its medicine goes on to its post without it. False when the post itself failed.
    pub(crate) fn skip_draft_medicine(&mut self, i: usize, now: u64) -> bool {
        let Some(task) = self.colonists[i].task.as_ref().filter(|t| t.stages.front().is_some_and(|s| s.optional)) else { return false };
        let rest: Vec<Stage> = task.stages.iter().filter(|s| !s.optional).cloned().collect();
        self.abort(i);
        self.colonists[i].task = Some(super::camp::Task::new(super::camp::TaskKind::Draft, rest, Vec::new(), now));
        true
    }

    /// #345: adds the members' pack medicine to a packing caravan's manifest, as far as stock and weight allow.
    pub(crate) fn pack_caravan_medicine(&mut self, idx: usize, w: &dyn World) {
        let c = &self.caravans[idx];
        let held = |item: &str| c.members.iter().map(|&m| w.cargo(m).get(item).copied().unwrap_or(0)).sum::<u32>();
        if c.medicine_planned {
            // Medicine the colony used up meanwhile must not hold the party back. What a packer reserved is still there.
            let stored = |item: &str| -> u32 {
                let stores = self.supply_containers(w).into_iter().filter(|p| self.rt.stockpiles.contains(p));
                stores.filter_map(|p| w.container(p)?.get(item).copied()).sum()
            };
            let short: Vec<(String, u32)> = c
                .auto_medicine
                .iter()
                .filter_map(|(item, &added)| {
                    let left = c.manifest.get(item).copied().unwrap_or(0).saturating_sub(c.cargo.get(item).copied().unwrap_or(0));
                    let gone = left.saturating_sub(stored(item) + held(item)).min(added);
                    (gone > 0).then(|| (item.clone(), gone))
                })
                .collect();
            let c = &mut self.caravans[idx];
            for (item, n) in short {
                super::caravan_travel::take(&mut c.manifest, &item, n);
                super::caravan_travel::take(&mut c.auto_medicine, &item, n);
            }
            return;
        }
        let wanted: u32 = c.members.iter().filter_map(|&m| self.index(m)).map(|i| u32::from(self.loadout_of(i).medicine)).sum();
        let listed: u32 = c.manifest.iter().filter(|(item, _)| is_pack_medicine(item)).map(|(_, n)| *n).sum();
        let mut left = wanted.saturating_sub(listed);
        let mut free = super::caravan::party_capacity(self, &c.members, &c.animals, Some(w)) - super::caravan::total_load(&c.manifest, c.silver);
        let mut add = BTreeMap::new();
        for item in [INDUSTRIAL_MEDICINE, HERBAL_MEDICINE, ADVANCED_MEDICINE] {
            let weight = super::caravan::item_weight(item);
            let n = left.min(self.stock(w, item) + held(item)).min((free / weight).max(0.0) as u32);
            if n > 0 {
                left -= n;
                free -= weight * n as f32;
                add.insert(item.to_owned(), n);
            }
        }
        let c = &mut self.caravans[idx];
        for (item, &n) in &add {
            *c.manifest.entry(item.clone()).or_default() += n;
        }
        c.auto_medicine = add;
        c.medicine_planned = true;
    }

    /// The medicine doctor `i` tends `patient` with: its pack, plus stock while it is at home.
    pub(crate) fn tending_medicine(&self, i: usize, patient: u32, w: &dyn World, cargo: &Counts) -> Option<&'static str> {
        let p = &self.colonists[self.index(ColonistId(patient))?];
        let home = w.colonist_pos(self.colonists[i].id).is_none_or(|pos| Claim::of(self).holds(block_of(pos)));
        // A full pack cannot fetch: tend with what it holds, else bare hands.
        let room = w.cargo_free_slots(self.colonists[i].id) > 0;
        let stock = |m: &str| if home && room { self.stock_for(i, w, m) } else { 0 };
        choose_pack_first(&p.body, self.medicine_policy_of(p), cargo, &stock)?.item
    }
}
