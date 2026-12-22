//! #710: molds, dies and tools go in with a batch, come back out, and stay only for the next batch that needs them.

use std::collections::BTreeMap;

use super::run::{MachineBatch, MachineRun};
use crate::core::camp::Camp;
use crate::core::jobs::JobKey;
use crate::core::{Counts, Pos, World};

impl MachineRun {
    /// Loaded, or holding tools a previous batch left for it: the machine must be visited to empty it.
    pub(crate) fn occupies(&self) -> bool {
        self.loaded || !self.held.is_empty()
    }

    pub(crate) fn holds(&self, item: &str) -> u32 {
        self.held.iter().find(|(i, _)| i == item).map_or(0, |h| h.1)
    }

    /// What still has to be carried to the machine; one total per item.
    pub(crate) fn to_load(&self) -> BTreeMap<String, u32> {
        let mut need = BTreeMap::<String, u32>::new();
        for (item, n) in &self.batch.reusable {
            *need.entry(item.clone()).or_default() += n.saturating_sub(self.holds(item));
        }
        for (item, n) in &self.batch.inputs {
            *need.entry(item.clone()).or_default() += n;
        }
        need.retain(|_, n| *n > 0);
        need
    }
}

impl Camp {
    /// Tools already inside machines still belong to the camp when the next batch is checked.
    pub(crate) fn add_tools_in_machines(&self, stock: &mut Counts) {
        for run in &self.machine_runs {
            let inside = if run.loaded {
                &run.batch.reusable
            } else {
                &run.held
            };
            for (item, n) in inside {
                *stock.entry(item.clone()).or_default() += n;
            }
        }
    }

    /// Leaves in the machine only the tools the next queued batch of its kind needs, pinning that batch to it.
    /// Returns what has to come out.
    pub(crate) fn hand_over_tools(
        &mut self,
        done: usize,
        batch: &MachineBatch,
        at: Pos,
    ) -> Vec<(String, u32)> {
        let mut out = batch.reusable.clone();
        let next = (done + 1..self.machine_runs.len()).find(|&k| {
            let r = &self.machine_runs[k];
            !r.cancelled
                && !r.occupies()
                && r.batch.machine == batch.machine
                && !self
                    .rt
                    .claims
                    .contains_key(&JobKey::MachineRun { run: r.id })
        });
        let Some(next) = next else { return out };
        let mut held = Vec::new();
        for (item, n) in &mut out {
            let wanted = self.machine_runs[next]
                .batch
                .reusable
                .iter()
                .find(|(i, _)| i == item)
                .map_or(0, |w| w.1);
            let keep = wanted.min(*n);
            if keep > 0 {
                held.push((item.clone(), keep));
                *n -= keep;
            }
        }
        out.retain(|(_, n)| *n > 0);
        if !held.is_empty() {
            for r in &mut self.machine_runs {
                if !r.occupies() && r.at == Some(at) {
                    r.at = None;
                }
            }
            self.machine_runs[next].at = Some(at);
            self.machine_runs[next].held = held;
        }
        out
    }

    /// Forgets held tools that a player has taken out; an unloaded machine is left as remembered.
    pub(crate) fn prune_held_tools(&mut self, w: &dyn World) {
        for run in &mut self.machine_runs {
            let Some(inside) = run.at.and_then(|p| w.container(p)) else {
                continue;
            };
            run.held.retain(|(item, _)| inside.contains_key(item));
        }
    }
}
