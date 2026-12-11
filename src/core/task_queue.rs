//! #676: a builder's queue of its next blocks. The blocks are claimed up front (so nobody else plans
//! them), ordered by place, and the next one starts in the tick the last one ends.

use super::camp::{block_of, describe, idle, still_open, Camp, TaskKind};
use super::jobs::{Job, JobKey};
use super::{ColonistId, Line, Pos, World};
use std::collections::HashSet;

/// How many blocks a builder holds ahead.
pub const QUEUE_LEN: usize = 8;

/// A job a queue may hold: one block of an order.
pub fn queueable(key: &JobKey) -> bool {
    matches!(
        key,
        JobKey::Place { .. } | JobKey::Clear { .. } | JobKey::Fill { .. }
    )
}

fn order_of(key: &JobKey) -> Option<u32> {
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
    let mut left: Vec<&Job> = candidates.iter().collect();
    let (mut at, mut out) = (from, Vec::new());
    while out.len() < want && !left.is_empty() {
        let layer = left[0].at[1];
        let k = (0..left.len())
            .filter(|&k| left[k].at[1] == layer)
            .min_by_key(|&k| dist(at, left[k].at))
            .unwrap_or(0);
        let job = left.remove(k);
        at = job.at;
        out.push(job.key.clone());
    }
    out
}

impl Camp {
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
        if danger
            || c.drafted
            || c.asleep
            || c.prisoner.is_some()
            || c.mind.active.is_some()
            || self.rt.downed.contains(&c.id)
            || w.colonist_pos(c.id).is_none()
            || self.off_board(i)
        {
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
        let Some(order) = order_of(current).filter(|_| queueable(current)) else {
            return;
        };
        let want = QUEUE_LEN.saturating_sub(c.queue.len());
        if want == 0 || !self.orders.iter().any(|o| o.id == order && !o.done) {
            return;
        }
        let id = c.id;
        let from = c
            .queue
            .last()
            .and_then(|k| self.rt.board.iter().find(|j| j.key == *k))
            .or_else(|| self.rt.board.iter().find(|j| j.key == *current))
            .map_or_else(
                || w.colonist_pos(id).map(block_of).unwrap_or(self.center),
                |j| j.at,
            );
        let open: Vec<Job> = self
            .rt
            .board
            .iter()
            .filter(|j| {
                order_of(&j.key) == Some(order)
                    && !self.rt.claims.contains_key(&j.key)
                    && !self.rt.backoff.contains_key(&j.key)
                    && still_open(j, w)
            })
            .cloned()
            .collect();
        for key in order_by_place(from, &open, want) {
            self.rt.claims.insert(key.clone(), id);
            self.colonists[i].queue.push(key);
        }
    }

    /// #734: whether open work now beats the queue's: a better priority, or at the same priority a fire, a defence or an urgent order.
    pub(crate) fn outranked_by_board(&self, i: usize, w: &dyn World) -> bool {
        let c = &self.colonists[i];
        let Some(first) = c.queue.first() else {
            return false;
        };
        let Some(best) = self.choose(i, w) else {
            return false;
        };
        let (Some(bp), Some(qp)) = (
            self.effective_priority(c, best.key.work()),
            self.effective_priority(c, first.work()),
        ) else {
            return false;
        };
        let queued_urgent = self.rt.board.iter().any(|j| j.key == *first && j.urgent);
        bp < qp
            || (bp == qp
                && (super::camp::emergency_rank(&best.key), !best.urgent)
                    < (super::camp::emergency_rank(first), !queued_urgent))
    }

    /// Starts colonist `i`'s next queued block as its task; false when none can start.
    pub(crate) fn queue_next(&mut self, i: usize, w: &dyn World, now: u64) -> bool {
        if self.outranked_by_board(i, w) {
            self.queue_release(i);
            return false;
        }
        let id = self.colonists[i].id;
        while !self.colonists[i].queue.is_empty() {
            let key = self.colonists[i].queue.remove(0);
            let job = self.rt.board.iter().find(|j| j.key == key).cloned();
            let usable = job.filter(|j| {
                self.rt.claims.get(&key) == Some(&id)
                    && !self.rt.backoff.contains_key(&key)
                    && still_open(j, w)
            });
            let Some(job) = usable else {
                if self.rt.claims.get(&key) == Some(&id) {
                    self.rt.claims.remove(&key);
                }
                continue;
            };
            // A load the block does not use is stored first (dispatch plans that); the block waits.
            if !self.cargo_for(i, w, &job).1 {
                self.colonists[i].queue.insert(0, key);
                return false;
            }
            match self.stage_job(i, &job, w, now) {
                Ok(task) => {
                    self.claim_order(i, &key);
                    self.colonists[i].status = describe(&job);
                    self.colonists[i].task = Some(task);
                    return true;
                }
                Err(reason) => {
                    self.rt.claims.remove(&key);
                    self.rt
                        .backoff
                        .insert(key, (now + super::camp::BACKOFF_TICKS, reason));
                }
            }
        }
        false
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

    /// Drops queued task `index` of colonist `id`; its block goes back on the board.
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
        true
    }
}
