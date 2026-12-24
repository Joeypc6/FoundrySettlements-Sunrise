use super::modules::item_name;
use super::camp::{Camp, Colonist, TaskKind, HUNGRY, idle};
use super::jobs::{Detail, Job, JobKey};
use super::{Counts, Line, Pos, Reason, Work, World};
use crate::line;
use std::collections::HashMap;

/// A worker's failed material requests in encounter order. Only the first
/// unresolved request is displayed. Retry deadlines do not own the message.
#[derive(Clone, Debug)]
pub(super) struct MaterialStatus {
    pub order: u32,
    pub items: Vec<String>,
}

impl MaterialStatus {
    fn owns(&self, c: &Colonist) -> bool {
        c.task.as_ref().is_none_or(|t| t.kind == TaskKind::Loiter)
            && self.items.first().is_some_and(|item| c.status == Reason::WaitingFor(item.clone()).line())
    }

    pub fn refresh(&mut self, c: &mut Colonist, keep: impl Fn(&String) -> bool) -> bool {
        if !self.owns(c) { return false; }
        self.items.retain(keep);
        let Some(item) = self.items.first() else {
            c.status = idle();
            return false;
        };
        c.status = Reason::WaitingFor(item.clone()).line();
        true
    }
}

/// Remaining placements (including fill), and materials to collect on this stage's trips.
#[derive(Clone, Debug, Default)]
pub struct Demand {
    pub remaining: Counts,
    pub next: Vec<String>,
    /// Composition of the next load in the stage's placement order.
    pub load: Counts,
}

/// Cargo and uncollected reservations of distinct builders sharing one order.
#[derive(Default)]
pub(super) struct Crew {
    workers: u32,
    held: Counts,
}

impl Crew {
    pub fn share(&self, item: &str, total: u32) -> u32 {
        let left = total.saturating_sub(self.held.get(item).copied().unwrap_or(0));
        left.min(total.div_ceil(self.workers + 1))
    }
}

impl Camp {
    /// Only dispatch and a failing active job report errors. Trying a queued
    /// block can defer the job but must not replace another activity's status.
    pub(super) fn report_failure(&mut self, i: usize, key: Option<&JobKey>, reason: &Reason) {
        if let Some(ai) = &mut self.rt.ai && matches!(reason, Reason::NoPath | Reason::NoPathToHive | Reason::NoBenchRoom) {
            ai.no_path(self.colonists[i].id);
        }
        let c = &mut self.colonists[i];
        let mut previous = self.rt.material_status.remove(&c.id);
        let (true, Some(key @ (JobKey::Place { order, .. } | JobKey::Fill { order, .. })), Reason::WaitingFor(item))
            = (self.rt.rules.task_queue, key, reason) else {
                c.status = reason.line();
                return;
            };
        if !previous.as_ref().is_some_and(|notice| notice.owns(c)) {
            let ours = match c.task.as_ref().map(|t| &t.kind) {
                None => c.status.key.is_empty() || c.status.key.starts_with("status.foundry_settlements.idle"),
                Some(TaskKind::Job(active)) if active == key =>
                    matches!(c.status.key, "job.foundry_settlements.place" | "job.foundry_settlements.fill"),
                _ => false,
            };
            if !ours { return; }
            previous = None;
        }
        let mut notice = previous.filter(|n| n.order == *order)
            .unwrap_or_else(|| MaterialStatus { order: *order, items: Vec::new() });
        if !notice.items.contains(item) { notice.items.push(item.clone()); }
        c.status = Reason::WaitingFor(notice.items[0].clone()).line();
        self.rt.material_status.insert(c.id, notice);
    }

    pub(super) fn clear_material_status(&mut self, order: Option<u32>) {
        if self.rt.material_status.is_empty() { return; }
        for c in &mut self.colonists {
            if let Some(notice) = self.rt.material_status.get_mut(&c.id)
                && order.is_none_or(|o| o == notice.order) {
                notice.refresh(c, |_| false);
            }
        }
        self.rt.material_status.retain(|_, n| order.is_some_and(|o| o != n.order));
    }

    /// An active task wins over a queue or a stale claim. A hauler's load is not
    /// builder stock. Never credit one pack to two orders.
    fn pack_order(&self, i: usize, w: &dyn World, now: u64) -> Option<u32> {
        let c = &self.colonists[i];
        if self.effective_priority(c, Work::Build).is_none() && !self.is_electrician(c) || c.asleep || c.order.is_some()
            || self.off_board(i) || c.mind.active.is_some() || self.rt.downed.contains(&c.id)
            || c.is_child(now) || w.colonist_pos(c.id).is_none() {
            return None;
        }
        if let Some(t) = &c.task {
            return match &t.kind {
                TaskKind::Job(k) => super::task_queue::order_of(k),
                _ => None,
            };
        }
        if let Some(k) = c.queue.first() { return super::task_queue::order_of(k); }
        let mut claims = self.orders.iter().filter(|o| !o.done && o.claimed_by == Some(c.id));
        let first = claims.next()?.id;
        claims.next().is_none().then_some(first)
    }

    pub(super) fn builder_packs(&self, w: &dyn World, now: u64) -> HashMap<u32, Counts> {
        let mut packs: HashMap<u32, Counts> = HashMap::new();
        for (i, c) in self.colonists.iter().enumerate() {
            let Some(order) = self.pack_order(i, w, now) else { continue };
            let pack = packs.entry(order).or_default();
            for (item, n) in w.cargo(c.id) { *pack.entry(item).or_default() += n; }
        }
        packs
    }

    pub(super) fn pickup_crew(&self, i: usize, job: &Job, order: u32, w: &dyn World, now: u64) -> Crew {
        let mut crew = Crew::default();
        let mut idle_jobs = Vec::new();
        for (j, c) in self.colonists.iter().enumerate() {
            if j == i || !self.claim_allows(c, job) || self.job_priority(c, &job.key).is_none()
                || c.asleep || c.order.is_some() || self.off_board(j) || c.mind.active.is_some()
                || self.rt.downed.contains(&c.id) || c.is_child(now) || w.colonist_pos(c.id).is_none()
                || (c.hunger < HUNGRY && self.food_source(j, w, now).is_some()) { continue; }
            let assigned = self.pack_order(j, w, now);
            if c.task.is_some() || !c.queue.is_empty() {
                if assigned != Some(order) { continue; }
            } else {
                if assigned.is_some_and(|id| id != order) { continue; }
                let Some(other) = self.rt.board.iter().find(|b| {
                    super::task_queue::order_of(&b.key) == Some(order) && matches!(b.detail, Detail::Place { .. })
                        && b.key != job.key && !idle_jobs.contains(&b.key) && !self.rt.claims.contains_key(&b.key)
                        && !self.rt.backoff.contains_key(&b.key) && !self.rt.reach.blocks(c.id, b.at)
                        && !self.queue_excludes(c.id, &b.key) && !self.retry_later(c.id, &b.key)
                        && super::camp::still_open(b, w)
                }) else { continue };
                idle_jobs.push(other.key.clone());
            }
            crew.workers += 1;
            for (item, n) in w.cargo(c.id) { *crew.held.entry(item).or_default() += n; }
            if let Some(task) = &c.task {
                for (_, item, n) in &task.reserved { *crew.held.entry(item.clone()).or_default() += n; }
            }
        }
        crew
    }

    pub(super) fn forget_demand(&mut self, order: u32) {
        self.rt.material_wait.remove(&order);
        self.clear_material_status(Some(order));
        if let Some(demand) = self.rt.demand.remove(&order) {
            if self.rt.rules.task_queue {
                for (item, n) in demand.remaining {
                    if let Some(total) = self.rt.build_wanted.get_mut(&item) { *total = total.saturating_sub(n); }
                }
            }
        }
        if !self.rt.rules.task_queue { return; }
        for c in &mut self.colonists {
            c.queue.retain(|k| {
                if super::task_queue::order_of(k) != Some(order) { return true; }
                if self.rt.claims.get(k) == Some(&c.id) { self.rt.claims.remove(k); }
                false
            });
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrderSupply {
    pub reserved: Vec<(Pos, String, u32)>,
    pub missing: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildSupply {
    by_order: HashMap<u32, OrderSupply>,
    totals: HashMap<(Pos, String), u32>,
}

impl BuildSupply {
    pub fn clear(&mut self) {
        self.by_order.clear();
        self.totals.clear();
    }

    pub fn set_order(&mut self, order_id: u32, reserved: Vec<(Pos, String, u32)>, missing: Vec<(String, u32)>) {
        self.release_order(order_id);
        for (pos, item, n) in &reserved {
            if *n > 0 {
                *self.totals.entry((*pos, item.clone())).or_default() += *n;
            }
        }
        if !reserved.is_empty() || !missing.is_empty() {
            self.by_order.insert(order_id, OrderSupply { reserved, missing });
        }
    }

    pub fn reserved_at(&self, pos: Pos, item: &str) -> u32 {
        self.totals.get(&(pos, item.to_owned())).copied().unwrap_or(0)
    }

    pub fn reserved_total(&self, item: &str) -> u32 {
        self.totals.iter().filter(|((_, reserved_item), _)| reserved_item == item).fold(0u32, |total, (_, count)| total.saturating_add(*count))
    }

    pub fn reserved_for_at(&self, order_id: u32, pos: Pos, item: &str) -> u32 {
        self.by_order
            .get(&order_id)
            .map_or(0, |s| s.reserved.iter().filter(|(p, k, _)| *p == pos && k == item).map(|(_, _, n)| *n).sum())
    }

    pub fn reserved_by_others(&self, order_id: u32, pos: Pos, item: &str) -> u32 {
        self.reserved_at(pos, item).saturating_sub(self.reserved_for_at(order_id, pos, item))
    }

    pub fn order_reserved(&self, order_id: u32, item: &str) -> u32 {
        self.by_order
            .get(&order_id)
            .map_or(0, |s| s.reserved.iter().filter(|(_, k, _)| k == item).map(|(_, _, n)| *n).sum())
    }

    pub fn order_missing(&self, order_id: u32) -> &[(String, u32)] {
        self.by_order.get(&order_id).map_or(&[], |s| s.missing.as_slice())
    }

    pub fn missing_items(&self) -> impl Iterator<Item = (&str, u32)> {
        self.by_order.values().flat_map(|order| order.missing.iter().map(|(item, count)| (item.as_str(), *count)))
    }

    /// Whether any order lacks logs or planks.
    pub fn missing_wood(&self) -> bool {
        self.by_order.values().any(|o| o.missing.iter().any(|(i, n)| *n > 0 && super::wood_permission::is_wood_item(i)))
    }

    pub fn is_waiting(&self, order_id: u32) -> bool {
        !self.order_missing(order_id).is_empty()
    }

    // Transfers up to `count` from order-level reservation at `(pos, item)` when a task takes over.
    pub fn consume(&mut self, order_id: u32, pos: Pos, item: &str, mut count: u32) -> u32 {
        let Some(entry) = self.by_order.get_mut(&order_id) else {
            return 0;
        };
        let mut taken = 0u32;
        for (p, k, n) in &mut entry.reserved {
            if count == 0 {
                break;
            }
            if *p == pos && k == item && *n > 0 {
                let d = (*n).min(count);
                *n -= d;
                count -= d;
                taken += d;
            }
        }
        if taken > 0 {
            entry.reserved.retain(|(_, _, n)| *n > 0);
            let empty = entry.reserved.is_empty() && entry.missing.is_empty();
            if empty {
                self.by_order.remove(&order_id);
            }
            self.dec_total(pos, item, taken);
        }
        taken
    }

    // Frees up to `count` reserved for `order_id` of `item` back to colony stock (used by B7 player contribution).
    pub fn release_material(&mut self, order_id: u32, item: &str, mut count: u32) -> u32 {
        let Some(entry) = self.by_order.get_mut(&order_id) else {
            return 0;
        };
        let mut freed = Vec::new();
        let mut total_freed = 0u32;
        for (p, k, n) in &mut entry.reserved {
            if count == 0 {
                break;
            }
            if k == item && *n > 0 {
                let d = (*n).min(count);
                *n -= d;
                count -= d;
                total_freed += d;
                freed.push((*p, d));
            }
        }
        if total_freed > 0 {
            entry.reserved.retain(|(_, _, n)| *n > 0);
        }
        if count > 0 {
            for (k, m) in &mut entry.missing {
                if count == 0 {
                    break;
                }
                if k == item && *m > 0 {
                    let d = (*m).min(count);
                    *m -= d;
                    count -= d;
                }
            }
            entry.missing.retain(|(_, m)| *m > 0);
        }
        let empty = entry.reserved.is_empty() && entry.missing.is_empty();
        if empty {
            self.by_order.remove(&order_id);
        }
        for (pos, d) in freed {
            self.dec_total(pos, item, d);
        }
        total_freed
    }

    pub fn release_order(&mut self, order_id: u32) {
        if let Some(old) = self.by_order.remove(&order_id) {
            for (pos, item, n) in old.reserved {
                self.dec_total(pos, &item, n);
            }
        }
    }

    fn dec_total(&mut self, pos: Pos, item: &str, n: u32) {
        let key = (pos, item.to_owned());
        if let Some(cur) = self.totals.get_mut(&key) {
            *cur = cur.saturating_sub(n);
            if *cur == 0 {
                self.totals.remove(&key);
            }
        }
    }
}

pub fn needs_line(missing: &[(String, u32)]) -> Option<Line> {
    let (item, n) = missing.first()?;
    if missing.len() > 1 {
        Some(line!(
            "ui.foundry_settlements.order_needs_more",
            "Needs %s %s, +%s more",
            *n,
            item_name(item),
            missing.len() - 1
        ))
    } else {
        Some(line!("screen.foundry_settlements.wo_needs", "Needs %s %s", *n, item_name(item)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_tracks_reserves_consumes_and_releases_material() {
        let mut s = BuildSupply::default();
        let a = [1, 64, 0];
        let b = [2, 64, 0];
        s.set_order(1, vec![(a, "minecraft:oak_planks".into(), 4), (b, "minecraft:oak_planks".into(), 2)], vec![]);
        s.set_order(2, vec![(b, "minecraft:oak_planks".into(), 3)], vec![("minecraft:oak_planks".into(), 1)]);

        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 4);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 5);
        assert_eq!(s.reserved_by_others(1, b, "minecraft:oak_planks"), 3);
        assert_eq!(s.reserved_by_others(2, b, "minecraft:oak_planks"), 2);
        assert!(!s.is_waiting(1));
        assert!(s.is_waiting(2));

        assert_eq!(s.consume(1, a, "minecraft:oak_planks", 3), 3);
        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 1);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 3);

        assert_eq!(s.release_material(1, "minecraft:oak_planks", 2), 2);
        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 0);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 4);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 1);

        s.release_order(1);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 3);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 0);
    }

    #[test]
    fn needs_line_formats_single_and_multiple_shortfalls() {
        assert_eq!(needs_line(&[]), None);
        let one = needs_line(&[("minecraft:oak_planks".into(), 6)]).unwrap();
        assert_eq!(one.to_english(), "Needs 6 oak planks");
        let two = needs_line(&[("minecraft:oak_planks".into(), 6), ("minecraft:cobblestone".into(), 2)]).unwrap();
        assert_eq!(two.to_english(), "Needs 6 oak planks, +1 more");
    }
}
