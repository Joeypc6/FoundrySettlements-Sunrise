//! #676: a builder's queue of its next blocks. The blocks are claimed up front (so nobody else plans
//! them), ordered by place, and the next one starts in the tick the last one ends.

use super::camp::{
    Camp, DirectOrder, HUNGRY, TaskKind, block_of, describe, idle, in_cell, stands_on, still_open,
    within_build_range,
};
use super::jobs::{Detail, Job, JobKey, REACH2};
use super::{ColonistId, Counts, Line, Pos, Reason, Slot, Work, World, dist2};
use std::collections::{BTreeMap, HashSet};

/// How many blocks a builder holds ahead.
pub const QUEUE_LEN: usize = 8;

/// Ticks a block a player removed from a queue stays away from that colonist.
pub const REMOVED_TICKS: u64 = 1200;

/// Ticks between the queue reports in the log.
const REPORT_EVERY: u64 = 200;

/// Why a queue was released, or a block's follow-up did not come from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bypass {
    Off,
    Danger,
    Drafted,
    Asleep,
    Prisoner,
    MentalBreak,
    Downed,
    Unloaded,
    OffBoard,
    Fail,
    Outranked,
    WorkOff,
    HeavyLoad,
    StageError,
    Stale,
    EmptyQueue,
    AssignCap,
    /// Its last block went to a builder with nothing else to do.
    Transferred,
    /// A block it was about to dig had someone standing on it.
    Occupied,
}

/// What one colonist's block starts came from, since the camp loaded.
#[derive(Clone, Debug, Default)]
pub struct QueueStats {
    pub starts_queue: u32,
    pub starts_planner: u32,
    /// Ticks with no task while its order had open blocks on the board.
    pub idle_ticks: u32,
    /// Finished blocks whose next one needed no walk, fetch or interrupt, and those started from the queue that tick.
    pub eligible_followups: u32,
    pub queued_followups: u32,
    pub bypass: BTreeMap<Bypass, u32>,
    pub(crate) order: Option<u32>,
    eligible_at: Option<u64>,
    queued_at: Option<u64>,
}

/// A job a queue may hold: one block of an order.
pub fn queueable(key: &JobKey) -> bool {
    matches!(
        key,
        JobKey::Place { .. } | JobKey::Clear { .. } | JobKey::Fill { .. }
    )
}

pub(crate) fn order_of(key: &JobKey) -> Option<u32> {
    match key {
        JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } => {
            Some(*order)
        }
        _ => None,
    }
}

fn dist(a: Pos, b: Pos) -> i64 {
    (0..3).map(|k| i64::from(a[k] - b[k]).pow(2)).sum()
}

/// Picks up to `want` of `candidates` (board order), working layer by layer: within the layer of the
/// first one left, always the one nearest the last block taken.
pub fn order_by_place(from: Pos, candidates: &[Job], want: usize) -> Vec<JobKey> {
    pick_blocks(from, candidates.iter().map(|j| (j, (false, false))).collect(), want)
}

/// Rank within a layer by supply and reach before comparing distances.
fn pick_blocks(from: Pos, mut left: Vec<(&Job, (bool, bool))>, want: usize) -> Vec<JobKey> {
    let (mut at, mut out) = (from, Vec::new());
    while out.len() < want && !left.is_empty() {
        let layer = left[0].0.at[1];
        let k = (0..left.len())
            .filter(|&k| left[k].0.at[1] == layer)
            .min_by_key(|&k| (left[k].1, dist(at, left[k].0.at)))
            .unwrap_or(0);
        let (job, _) = left.remove(k);
        at = job.at;
        out.push(job.key.clone());
    }
    out
}

impl Bypass {
    fn name(self) -> &'static str {
        match self {
            Bypass::Off => "off",
            Bypass::Danger => "danger",
            Bypass::Drafted => "drafted",
            Bypass::Asleep => "asleep",
            Bypass::Prisoner => "prisoner",
            Bypass::MentalBreak => "mental_break",
            Bypass::Downed => "downed",
            Bypass::Unloaded => "unloaded",
            Bypass::OffBoard => "off_board",
            Bypass::Fail => "fail",
            Bypass::Outranked => "outranked",
            Bypass::WorkOff => "work_off",
            Bypass::HeavyLoad => "heavy_load",
            Bypass::StageError => "stage_error",
            Bypass::Stale => "stale",
            Bypass::EmptyQueue => "empty_queue",
            Bypass::AssignCap => "assign_cap",
            Bypass::Transferred => "transferred",
            Bypass::Occupied => "occupied",
        }
    }
}

impl QueueStats {
    fn report(&self, camp: &str, colonist: &str) -> String {
        let bypass: Vec<String> = self
            .bypass
            .iter()
            .map(|(why, n)| format!("{}:{n}", why.name()))
            .collect();
        format!(
            "foundry: task_queue {camp}: {colonist} starts_queue={} starts_planner={} idle_ticks={} eligible_followups={} queued_followups={} bypass={}",
            self.starts_queue,
            self.starts_planner,
            self.idle_ticks,
            self.eligible_followups,
            self.queued_followups,
            bypass.join(",")
        )
    }
}

impl Camp {
    pub(crate) fn request_queue_snapshot(&mut self, order_id: u32, session: &str) -> Option<(u32, u64)> {
        if session.len() != 32 || !session.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) { return None; }
        if self.rt.queue_snapshot_pending.is_some() || !self.orders.iter().any(|o| o.id == order_id) { return None; }
        let after = self.rt.last_tick?;
        let id = self.rt.queue_snapshot_sequence.checked_add(1).filter(|n| *n <= i32::MAX as u32)?;
        self.rt.queue_snapshot_sequence = id;
        self.rt.queue_snapshot_ready = None;
        self.rt.queue_snapshot_pending = Some((id, order_id, after, session.to_owned()));
        Some((id, after))
    }

    pub(crate) fn capture_queue_snapshot(&mut self, w: &dyn World, now: u64) {
        let Some((id, order, after, session)) = self.rt.queue_snapshot_pending.take() else { return };
        let result = if after.checked_add(1) == Some(now) && w.time() == now {
            self.queue_snapshot(order, w, id, after, &session)
        } else { None };
        self.rt.queue_snapshot_ready = Some((id, result.unwrap_or_else(|| serde_json::json!({"status": "invalid", "session": session, "request_id": id, "after_tick": after, "tick": now}).to_string())));
    }

    pub(crate) fn queue_snapshot(&self, order_id: u32, w: &dyn World, request_id: u32, after_tick: u64, session: &str) -> Option<String> {
        let order = self.orders.iter().find(|o| o.id == order_id)?;
        let total = order.blueprint.parts.len();
        let placed = (0..total).filter(|&i| w.block(order.part_pos(i)).id().is_some_and(|id| super::blueprint::stands(w, order.part_pos(i), id, &order.blueprint.parts[i].block) || self.cable_here(order.part_pos(i), id))).count();
        let colonists: Vec<_> = self.colonists.iter().map(|c| {
            let stats = self.rt.queue_stats.get(&c.id).cloned().unwrap_or_default();
            serde_json::json!({"id": c.id.0.to_string(), "name": c.name, "starts_queue": stats.starts_queue, "starts_planner": stats.starts_planner, "idle_ticks": stats.idle_ticks, "eligible_followups": stats.eligible_followups, "queued_followups": stats.queued_followups})
        }).collect();
        Some(serde_json::json!({"status": "ready", "session": session, "request_id": request_id, "after_tick": after_tick, "tick": w.time(), "camp_tick": self.rt.last_tick, "order": order_id, "blueprint": order.blueprint.name, "origin": order.origin, "queue_enabled": self.rt.rules.task_queue, "placed": placed, "total": total, "colonists": colonists}).to_string())
    }

    /// Every key some colonist holds in its queue.
    pub fn queued_keys(&self) -> HashSet<JobKey> {
        self.colonists
            .iter()
            .flat_map(|c| c.queue.iter().cloned())
            .collect()
    }

    /// Frees colonist `i`'s queued blocks.
    pub fn queue_release(&mut self, i: usize) {
        let id = self.colonists[i].id;
        for key in std::mem::take(&mut self.colonists[i].queue) {
            if self.rt.claims.get(&key) == Some(&id) {
                self.rt.claims.remove(&key);
            }
        }
    }

    /// Once a tick per queue holder: danger, downing, drafting and sleep free the queue; blocks that
    /// left the board are dropped; a loaded queue claims its blocks again.
    pub(crate) fn queue_guard(&mut self, i: usize, w: &dyn World) {
        if self.colonists[i].queue.is_empty() {
            return;
        }
        let c = &self.colonists[i];
        let danger = matches!(
            c.task.as_ref().map(|t| &t.kind),
            Some(
                TaskKind::Flee
                    | TaskKind::Order
                    | TaskKind::Draft
                    | TaskKind::Post
                    | TaskKind::Job(JobKey::Defend { .. })
            )
        );
        let release = [
            (!self.rt.rules.task_queue, Bypass::Off),
            (danger, Bypass::Danger),
            (c.drafted, Bypass::Drafted),
            (c.asleep, Bypass::Asleep),
            (c.prisoner.is_some(), Bypass::Prisoner),
            (c.mind.active.is_some(), Bypass::MentalBreak),
            (self.rt.downed.contains(&c.id), Bypass::Downed),
            (w.colonist_pos(c.id).is_none(), Bypass::Unloaded),
            (self.off_board(i) || self.off_hours(i, w), Bypass::OffBoard),
            (
                c.queue
                    .iter()
                    .any(|k| self.job_priority(c, k).is_none()),
                Bypass::WorkOff,
            ),
        ]
        .into_iter()
        .find_map(|(holds, why)| holds.then_some(why));
        if let Some(why) = release {
            self.note_bypass(i, why);
            self.queue_release(i);
            return;
        }
        let id = c.id;
        let mut queue = std::mem::take(&mut self.colonists[i].queue);
        queue.retain(|k| {
            let listed = self.rt.board.iter().any(|j| j.key == *k);
            let mine = *self.rt.claims.entry(k.clone()).or_insert(id) == id;
            if !listed && mine {
                self.rt.claims.remove(k);
            }
            listed && mine
        });
        self.colonists[i].queue = queue;
    }

    /// Tops colonist `i`'s queue up from the board, nearest block first, while it works.
    pub(crate) fn queue_fill(&mut self, i: usize, w: &dyn World) {
        let c = &self.colonists[i];
        let Some(TaskKind::Job(current)) = c.task.as_ref().map(|t| &t.kind) else {
            return;
        };
        let Some(order) = order_of(current) else {
            return;
        };
        self.queue_fill_order(i, order, w);
    }

    fn queue_fill_order(&mut self, i: usize, order: u32, w: &dyn World) {
        if !self.rt.rules.task_queue || self.colonists[i].queue.len() >= QUEUE_LEN
            || !self.orders.iter().any(|o| o.id == order && !o.done) {
            return;
        }
        let c = &self.colonists[i];
        let id = c.id;
        let current = match c.task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(key)) => Some(key),
            _ => None,
        };
        let at = w.colonist_pos(id);
        let from = c.queue.last().or(current)
            .and_then(|k| self.rt.board.iter().find(|j| j.key == *k))
            .map_or_else(|| at.map(block_of).unwrap_or(self.center), |j| j.at);
        let cargo = w.cargo(id);
        let open: Vec<&Job> = self.rt.board.iter()
            .filter(|j| order_of(&j.key) == Some(order) && self.can_queue(i, j, &cargo, w))
            .collect();
        if open.is_empty() { return; }
        // Leave a share of the visible work for each other available builder.
        let others = self.colonists.iter().enumerate().filter(|(k, other)| {
            *k != i && self.job_priority(other, &open[0].key).is_some() && self.claim_allows(other, open[0])
                && !other.asleep && other.order.is_none() && !self.off_board(*k) && !self.rt.downed.contains(&other.id)
                && other.mind.active.is_none() && !other.is_child(w.time()) && w.colonist_pos(other.id).is_some()
                && other.task.as_ref().is_none_or(|t| matches!(&t.kind,TaskKind::Job(key) if order_of(key) == Some(order)))
        }).count();
        let held = c.queue.len();
        let capacity = QUEUE_LEN;
        let target = ((open.len() + held) / (others + 1)).clamp(1, capacity);
        if held >= target { return; }
        let ranked = open.into_iter().map(|j| {
            let supplied = match &j.detail {
                Detail::Place { item, .. } => cargo.contains_key(item)
                    || c.task.as_ref().is_some_and(|t| t.reserved.iter().any(|r| r.1 == *item)),
                _ => true,
            };
            let ready = at.is_some_and(|p| within_build_range(p, j.at) && match j.detail {
                Detail::Clear { .. } => !super::camp::supports_worker(w, p, j.at),
                Detail::Place { .. } => !in_cell(p, j.at),
                _ => true,
            });
            (j, (!supplied, !ready))
        }).collect();
        for key in pick_blocks(from, ranked, target - held) {
            self.rt.claims.insert(key.clone(), id);
            self.colonists[i].queue.push(key);
        }
    }

    /// Whether colonist `i`, carrying `cargo`, could put `j` in its queue now.
    fn can_queue(&self, i: usize, j: &Job, cargo: &Counts, w: &dyn World) -> bool {
        !self.rt.claims.contains_key(&j.key) && self.could_queue(i, j, cargo, w)
    }

    /// [`Camp::can_queue`] but for who holds `j`.
    fn could_queue(&self, i: usize, j: &Job, cargo: &Counts, w: &dyn World) -> bool {
        let c = &self.colonists[i];
        if self.retry_later(c.id, &j.key) || self.clear_occupied_elsewhere(i, w, j) || self.off_hours(i, w) { return false; }
        if super::infest::civilian_keep_out(self, c, j) || super::infest::lacking(self, c, j, w) || (self.rt.rules.task_queue && !self.claim_allows(c, j)) { return false; }
        let supplied = match &j.detail {
            // What its task reserved counts: that stock is gone for everyone else but not in hand yet.
            Detail::Place { item, .. } => {
                cargo.contains_key(item)
                    || c.task
                        .as_ref()
                        .is_some_and(|t| t.reserved.iter().any(|r| r.1 == *item))
                    || self.stock_for_order(w, item, order_of(&j.key)) > 0
            }
            _ => true,
        };
        supplied
            && !self.rt.backoff.contains_key(&j.key)
            && !self.rt.reach.blocks(c.id, j.at)
            && !self.queue_excludes(c.id, &j.key)
            && self.job_priority(c, &j.key).is_some()
            && still_open(j, w)
    }

    /// Moves the tail of the longest other queue (on `order`, if given) to idle colonist `i`, claim and all.
    pub(crate) fn queue_transfer(&mut self, i: usize, order: Option<u32>, w: &dyn World) -> bool {
        if !self.rt.rules.task_queue || !self.colonists[i].queue.is_empty() {
            return false;
        }
        let mut givers: Vec<usize> = (0..self.colonists.len())
            .filter(|&g| g != i && !self.colonists[g].queue.is_empty())
            .collect();
        givers.sort_by_key(|&g| std::cmp::Reverse(self.colonists[g].queue.len()));
        let id = self.colonists[i].id;
        let cargo = w.cargo(id);
        for g in givers {
            let giver = &self.colonists[g];
            let Some(key) = giver.queue.last().cloned() else {
                continue;
            };
            let prioritized = matches!(&giver.order, Some(DirectOrder::Prioritize(k)) if *k == key);
            let in_progress = giver
                .task
                .as_ref()
                .is_some_and(|t| t.kind == TaskKind::Job(key.clone()));
            if prioritized
                || in_progress
                || self.rt.claims.get(&key) != Some(&giver.id)
                || order.is_some_and(|o| order_of(&key) != Some(o))
            {
                continue;
            }
            let (Some(of), Some(job)) =
                (order_of(&key), self.rt.board.iter().find(|j| j.key == key))
            else {
                continue;
            };
            let c = &self.colonists[i];
            if !self.could_queue(i, job, &cargo, w)
                || !self.claim_allows(c, job)
                || super::infest::civilian_keep_out(self, c, job)
                // An unclaimed block it could take comes first.
                || self.open_blocks(of).any(|j| self.can_queue(i, j, &cargo, w))
            {
                continue;
            }
            if self.board_beats(i, w, &key) {
                return false;
            }
            self.colonists[g].queue.pop();
            self.note_bypass(g, Bypass::Transferred);
            self.rt.claims.insert(key.clone(), id);
            self.colonists[i].queue.push(key);
            return true;
        }
        false
    }

    pub(crate) fn retry_later(&self, id: ColonistId, key: &JobKey) -> bool {
        self.rt.hive_wait.get(&id).is_some_and(|jobs| jobs.contains_key(key))
            || self.rt.rules.task_queue && self.rt.retry_after.get(&id).is_some_and(|jobs| jobs.contains_key(key))
    }

    /// Whether a player took `key` out of colonist `id`'s queue a moment ago.
    pub(crate) fn queue_excludes(&self, id: ColonistId, key: &JobKey) -> bool {
        self.rt
            .queue_removed
            .iter()
            .any(|(who, k, _)| *who == id && k == key)
    }

    /// #734: whether open work now beats the queue's.
    pub(crate) fn outranked_by_board(&mut self, i: usize, w: &dyn World) -> bool {
        let Some(first) = self.colonists[i].queue.first().cloned() else {
            return false;
        };
        self.board_beats(i, w, &first)
    }

    /// The open job colonist `i` could walk to now; stale ones met on the way leave the board.
    fn rival(&mut self, i: usize, w: &dyn World) -> Option<Job> {
        let now = self.rt.last_tick.unwrap_or(0);
        let status = self.colonists[i].status.clone();
        let read = super::reach::reader(w);
        let mut probe = super::pathing::Probe::new(&read);
        let found = loop {
            match self.choose_reachable(i, w, now, &mut probe) {
                Some(job) if !still_open(&job, w) => self.rt.board.retain(|j| j.key != job.key),
                other => break other,
            }
        };
        self.colonists[i].status = status;
        found
    }

    /// A better priority than `key`'s, or at the same priority a fire, a defence or an urgent order.
    fn board_beats(&mut self, i: usize, w: &dyn World, key: &JobKey) -> bool {
        let Some(best) = self.rival(i, w) else {
            return false;
        };
        let c = &self.colonists[i];
        let (Some(bp), Some(kp)) = (
            self.job_priority(c, &best.key),
            self.job_priority(c, key),
        ) else {
            return false;
        };
        let current = self.rt.board.iter().find(|j| j.key == *key);
        let urgent = current.is_some_and(|j| j.urgent);
        bp < kp
            || (bp == kp && best.key.work() == key.work() && best.urgent == urgent
                && current.is_some_and(|j| self.job_rank(&best) > self.job_rank(j)))
            || (bp == kp
                && (super::camp::emergency_rank(&best.key), !best.urgent)
                    < (super::camp::emergency_rank(key), !urgent))
    }

    /// Whether a player's order takes colonist `i`'s next start away from its queue.
    fn order_waits(&self, i: usize, w: &dyn World) -> bool {
        match &self.colonists[i].order {
            Some(DirectOrder::MoveTo(_)) => true,
            Some(DirectOrder::Prioritize(key)) => self.choose(i, w).is_some_and(|j| j.key == *key),
            None => false,
        }
    }

    /// Starts colonist `i`'s next queued block as its task; false when none can start.
    pub(crate) fn queue_next(&mut self, i: usize, w: &dyn World, now: u64) -> bool {
        if !self.rt.rules.task_queue {
            return false;
        }
        let c = &mut self.colonists[i];
        let prioritized = match &c.order {
            Some(DirectOrder::Prioritize(key)) => c.queue.iter().position(|k| k == key),
            _ => None,
        };
        if let Some(n) = prioritized {
            let key = c.queue.remove(n);
            c.queue.insert(0, key);
        } else if self.order_waits(i, w) {
            return false;
        } else if self.outranked_by_board(i, w) {
            // The rival might prove unreachable next tick. Keep this queue intact
            // until we can decide without taking work ahead of a higher priority.
            if self.rt.reach.route_waits(self.colonists[i].id) {
                self.rt.dispatch_now = true;
                return false;
            }
            self.note_bypass(i, Bypass::Outranked);
            self.queue_release(i);
            return false;
        }
        let id = self.colonists[i].id;
        while !self.colonists[i].queue.is_empty() {
            let key = self.colonists[i].queue.remove(0);
            let job = self.rt.board.iter().find(|j| j.key == key).cloned();
            let usable = job.filter(|j| {
                self.rt.claims.get(&key) == Some(&id)
                    && !self.retry_later(id, &key)
                    && !self.colonists[i].rules_out(&key)
                    && !self.clear_occupied_elsewhere(i, w, j)
                    && self.claim_allows(&self.colonists[i], j)
                    && !super::infest::civilian_keep_out(self, &self.colonists[i], j)
                    && !super::infest::lacking(self, &self.colonists[i], j, w)
                    && !self.rt.backoff.contains_key(&key)
                    && !self.rt.reach.blocks(id, j.at)
                    && still_open(j, w)
            });
            let Some(job) = usable else {
                if self.rt.claims.get(&key) == Some(&id) {
                    self.rt.claims.remove(&key);
                }
                self.note_bypass(i, Bypass::Stale);
                continue;
            };
            // Avoid paying for a route for every candidate on the board. Check the
            // chosen one once, with the same budget and traversal as dispatch.
            let read = super::reach::reader(w);
            let mut probe = super::pathing::Probe::new(&read);
            if !self.reach_job(i, w, now, &mut probe, &job) {
                self.rt.claims.remove(&key);
                self.note_bypass(i, Bypass::Stale);
                continue;
            }
            // A load the block does not use is stored first (dispatch plans that); the block waits.
            if !self.cargo_for(i, w, &job).1 {
                self.colonists[i].queue.insert(0, key);
                self.note_bypass(i, Bypass::HeavyLoad);
                return false;
            }
            match self.stage_job(i, &job, w, now) {
                Ok(task) => {
                    self.claim_order(i, &key);
                    self.colonists[i].status = describe(&job);
                    self.colonists[i].task = Some(task);
                    if matches!(&self.colonists[i].order, Some(DirectOrder::Prioritize(k)) if *k == key)
                    {
                        self.colonists[i].order = None;
                    }
                    let stats = self.rt.queue_stats.entry(id).or_default();
                    stats.starts_queue += 1;
                    stats.order = order_of(&key);
                    stats.queued_at = Some(now);
                    return true;
                }
                Err(reason) => {
                    if self.rt.reach.deferred.contains(&(id, key.clone())) {
                        self.colonists[i].queue.insert(0, key);
                        self.rt.dispatch_now = true;
                        return false;
                    }
                    self.note_bypass(i, Bypass::StageError);
                    self.rt.claims.remove(&key);
                    // Its material may be in another colonist's load: the block stays open for them.
                    if !self.defer_shortage(i, &key, &reason, now) {
                        self.rt
                            .backoff
                            .insert(key, (now + super::camp::BACKOFF_TICKS, reason));
                    }
                }
            }
        }
        false
    }

    pub(crate) fn note_bypass(&mut self, i: usize, why: Bypass) {
        let stats = self.rt.queue_stats.entry(self.colonists[i].id).or_default();
        *stats.bypass.entry(why).or_default() += 1;
    }

    pub(crate) fn queue_planner_start(&mut self, i: usize, key: &JobKey) {
        if let Some(order) = order_of(key) {
            let stats = self.rt.queue_stats.entry(self.colonists[i].id).or_default();
            stats.starts_planner += 1;
            stats.order = Some(order);
        }
    }

    /// Colonist `i` just finished a block of `order`: an empty queue is filled before the next is asked for.
    pub(crate) fn queue_block_done(&mut self, i: usize, order: u32, w: &dyn World) {
        let id = self.colonists[i].id;
        // Judged here, before a queued start clears a prioritize order.
        let ordered = self.order_takes_next(i);
        self.rt.followups.push((id, order, ordered));
        self.rt.queue_stats.entry(id).or_default().order = Some(order);
        if self.colonists[i].queue.is_empty() {
            self.queue_fill_order(i, order, w);
            if self.colonists[i].queue.is_empty() && !self.rt.windowed.contains(&order) {
                self.queue_transfer(i, Some(order), w);
            }
            if self.rt.rules.task_queue && self.colonists[i].queue.is_empty() {
                self.note_bypass(i, Bypass::EmptyQueue);
            }
        }
    }

    fn open_blocks(&self, order: u32) -> impl Iterator<Item = &Job> {
        self.rt.board.iter().filter(move |j| {
            order_of(&j.key) == Some(order) && !self.rt.backoff.contains_key(&j.key)
        })
    }

    /// After the steps: plans at once for drained builders and judges each follow-up; true when dispatch waits (queue off).
    pub(crate) fn queue_follow_ups(&mut self, w: &dyn World, now: u64) -> bool {
        if self.rt.followups.is_empty() {
            return false;
        }
        let followups = self.rt.followups.clone();
        let waiting: Vec<(usize, u32)> = followups
            .iter()
            .filter_map(|&(id, order, _)| Some((self.index(id)?, order)))
            .filter(|&(i, _)| {
                self.colonists[i].task.is_none() && !self.colonists[i].recreation.refuses()
            })
            .collect();
        let drained: Vec<u32> = waiting
            .iter()
            .filter(|&&(i, order)| {
                let cargo = w.cargo(self.colonists[i].id);
                self.colonists[i].queue.is_empty()
                    && !self
                        .open_blocks(order)
                        .any(|j| self.can_queue(i, j, &cargo, w))
            })
            .map(|&(_, order)| order)
            .collect();
        // Planned next tick; at once only when the last plan held blocks back.
        self.rt.replan |= !drained.is_empty();
        if drained.iter().any(|order| self.rt.windowed.contains(order)) {
            self.rt.replan = false;
            self.rt.last_plan = Some(now);
            self.plan(w);
            for &(i, order) in &waiting {
                if self.colonists[i].queue.is_empty() {
                    self.queue_fill_order(i, order, w);
                    self.queue_transfer(i, Some(order), w);
                }
            }
        }
        for (id, order, ordered) in followups {
            let Some(i) = self.index(id) else {
                continue;
            };
            if !ordered && self.followup_eligible(i, order, w, now) {
                let stats = self.rt.queue_stats.entry(id).or_default();
                stats.eligible_followups += 1;
                stats.eligible_at = Some(now);
            }
        }
        !drained.is_empty() && !self.rt.rules.task_queue
    }

    /// Whether a player's order takes colonist `i`'s next start, however the queues stand.
    fn order_takes_next(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        match &c.order {
            Some(DirectOrder::MoveTo(_)) => true,
            Some(DirectOrder::Prioritize(key)) => {
                let free = self.rt.claims.get(key).is_none_or(|by| *by == c.id)
                    || self.colonists.iter().any(|x| x.queue.contains(key));
                free && !self.rt.backoff.contains_key(key)
                    && self
                        .rt
                        .board
                        .iter()
                        .any(|j| j.key == *key && !self.rt.reach.blocks(c.id, j.at))
            }
            None => false,
        }
    }

    /// Whether `order` has a next block colonist `i` could work at once; the queue and its switch play no part.
    fn followup_eligible(&mut self, i: usize, order: u32, w: &dyn World, now: u64) -> bool {
        let c = &self.colonists[i];
        let Some(pos) = w.colonist_pos(c.id) else {
            return false;
        };
        let asleep_due = self.bedtime(i, w) && !self.rt.sleep_retry.contains_key(&c.id);
        let errand = c
            .task
            .as_ref()
            .is_some_and(|t| !matches!(&t.kind, TaskKind::Job(k) if queueable(k)));
        if errand
            || (c.hunger < HUNGRY && self.food_source(i, w, now).is_some())
            || !w.cargo_overflow(c.id).is_empty()
            || c.asleep
            || asleep_due
            || c.drafted
            || c.prisoner.is_some()
            || c.mind.active.is_some()
            || c.recreation.refuses()
            || self.rt.downed.contains(&c.id)
            || self.off_board(i)
            || self.off_hours(i, w)
        {
            return false;
        }
        let Some(o) = self.orders.iter().find(|o| o.id == order && !o.done) else {
            return false;
        };
        if block_of(pos)[1] < o.origin[1] - 2 {
            return false;
        }
        let cargo = w.cargo(c.id);
        let hand = w.equipment(c.id).get(&Slot::MainHand).cloned();
        let held = |j: &Job| match &j.detail {
            Detail::Place { item, .. } => cargo.contains_key(item),
            Detail::Clear { tool: Some(kind) } => {
                hand.as_ref().is_some_and(|h| kind.matches(h))
                    || cargo.keys().any(|k| kind.matches(k))
            }
            _ => true,
        };
        let in_reach = |j: &Job| {
            let blocked = match &j.detail {
                Detail::Place { pos: block, .. } => in_cell(pos, *block),
                Detail::Clear { .. } => stands_on(pos, j.at),
                _ => false,
            };
            !blocked && (within_build_range(pos, j.at) || dist2(pos, j.at) <= REACH2)
        };
        // Blocks in another's queue count as open, or queueing would shrink what it is measured against.
        let queued = self.queued_keys();
        let next = self.open_blocks(order).find(|j| {
            (self.rt.claims.get(&j.key).is_none_or(|by| *by == c.id) || queued.contains(&j.key))
                && still_open(j, w)
                && in_reach(j)
                && !self.rt.reach.blocks(c.id, j.at)
                && !self.queue_excludes(c.id, &j.key)
                && held(j)
        });
        let next = next
            .filter(|j| self.job_priority(c, &j.key).is_some())
            .map(|j| j.key.clone());
        next.is_some_and(|key| !self.board_beats(i, w, &key))
    }

    /// The report lines, one per colonist that has counters.
    pub(crate) fn queue_reports(&self) -> Vec<String> {
        self.colonists
            .iter()
            .filter_map(|c| Some(self.rt.queue_stats.get(&c.id)?.report(&self.name, &c.name)))
            .collect()
    }

    /// End of the tick: scores the follow-ups, counts idle builders and reports to the log.
    pub(crate) fn queue_tally(&mut self, now: u64) {
        for waits in [&mut self.rt.retry_after, &mut self.rt.hive_wait] {
            waits.retain(|_, jobs| {
                jobs.retain(|_, until| now < *until);
                !jobs.is_empty()
            });
        }
        self.rt.hive_lacks.retain(|_, held| {
            held.retain(|_, until| now < *until);
            !held.is_empty()
        });
        self.rt.queue_removed.retain(|(_, _, until)| now < *until);
        for (id, _, _) in std::mem::take(&mut self.rt.followups) {
            let queueing = self.rt.rules.task_queue;
            let stats = self.rt.queue_stats.entry(id).or_default();
            if stats.eligible_at == Some(now) {
                if stats.queued_at == Some(now) {
                    stats.queued_followups += 1;
                } else if !queueing {
                    *stats.bypass.entry(Bypass::Off).or_default() += 1;
                }
            }
        }
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            if c.task.is_some() {
                continue;
            }
            let id = c.id;
            let Some(order) = self.rt.queue_stats.get(&id).and_then(|s| s.order) else {
                continue;
            };
            let work = self
                .open_blocks(order)
                .any(|j| self.rt.claims.get(&j.key).is_none_or(|by| *by == id));
            if work {
                if let Some(stats) = self.rt.queue_stats.get_mut(&id) {
                    stats.idle_ticks += 1;
                }
            }
        }
        let since = *self.rt.queue_report_at.get_or_insert(now);
        let due = now < since || now >= since + REPORT_EVERY;
        if !std::mem::take(&mut self.rt.queue_order_done) && !due {
            return;
        }
        self.rt.queue_report_at = Some(now);
        for line in self.queue_reports() {
            // Parsed in game: `foundry: task_queue <camp>: <Name> starts_queue=N starts_planner=N idle_ticks=N eligible_followups=N queued_followups=N bypass=<reason>:N,<reason>:N`.
            log::info!("{line}");
        }
    }

    /// The blocks colonist `id` holds ahead, in order, as the window lists them.
    pub fn queue_lines(&self, id: ColonistId) -> Vec<(usize, Line)> {
        let Some(c) = self.colonists.iter().find(|c| c.id == id) else {
            return Vec::new();
        };
        c.queue
            .iter()
            .enumerate()
            .map(|(n, k)| {
                (
                    n,
                    self.rt
                        .board
                        .iter()
                        .find(|j| j.key == *k)
                        .map_or_else(|| idle(), describe),
                )
            })
            .collect()
    }

    /// Moves queued task `index` of colonist `id` to the front; false for no such task.
    pub fn queue_to_front(&mut self, id: ColonistId, index: usize) -> bool {
        let Some(c) = self.colonists.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        if index >= c.queue.len() {
            return false;
        }
        let key = c.queue.remove(index);
        c.queue.insert(0, key);
        true
    }

    /// Drops queued task `index` of colonist `id`; its block goes back on the board, for others.
    pub fn queue_remove(&mut self, id: ColonistId, index: usize) -> bool {
        let Some(c) = self.colonists.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        if index >= c.queue.len() {
            return false;
        }
        let key = c.queue.remove(index);
        if self.rt.claims.get(&key) == Some(&id) {
            self.rt.claims.remove(&key);
        }
        let until = self.rt.last_tick.unwrap_or(0) + REMOVED_TICKS;
        self.rt.queue_removed.push((id, key, until));
        true
    }
}
