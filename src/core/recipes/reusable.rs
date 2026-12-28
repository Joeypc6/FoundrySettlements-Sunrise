//! #710: molds, dies and tools go in with a batch, come back out, and stay only for the next batch that needs them.

use std::collections::BTreeMap;

use super::run::{MachineBatch, MachineRun};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, JobKey, Stage};
use crate::core::{Counts, Pos, Reason, World};

impl MachineRun {
    /// Loaded, or holding tools a previous batch left for it: the machine must be visited to empty it.
    pub(crate) fn occupies(&self) -> bool {
        self.loaded || !self.held.is_empty()
    }

    /// The reusable items now inside the machine.
    pub(crate) fn tools_inside(&self) -> &[(String, u32)] {
        if self.loaded {
            &self.batch.reusable
        } else {
            &self.held
        }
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
        for (item, n) in self.machine_runs.iter().flat_map(|r| r.tools_inside()) {
            *stock.entry(item.clone()).or_default() += n;
        }
    }

    /// Takes each reusable from the store whose copy has the most uses left; one that is nowhere is ordered anew.
    pub(crate) fn fetch_tools(
        &mut self,
        w: &dyn World,
        tools: &[(String, u32)],
        near: Pos,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        for (item, n) in tools {
            let have = cargo.get(item).copied().unwrap_or(0);
            if have >= *n {
                continue;
            }
            let need = n - have;
            let free = |p: Pos| {
                let claimed = reserved.iter().filter(|r| r.0 == p && r.1 == *item);
                let left = self
                    .available(w, p, item)
                    .saturating_sub(claimed.map(|r| r.2).sum());
                if left >= need { left } else { 0 }
            };
            let uses = |p: Pos| w.durability_left(p, item).unwrap_or(0);
            let Some((from, _)) = self.ranked_source(w, near, &[], item, free, uses) else {
                self.order_missing_tool(w, item, *n);
                return Err(Reason::WaitingFor(item.clone()));
            };
            let mut stage = self.supply_take_stage(w, from, item.clone(), need);
            stage.action = Action::TakeSturdiest {
                from,
                item: item.clone(),
                count: need,
            };
            stages.push(stage);
            reserved.push((from, item.clone(), need));
        }
        Ok(())
    }

    /// With none left anywhere, orders one, planned like any item and behind the same permission (#678).
    fn order_missing_tool(&mut self, w: &dyn World, item: &str, count: u32) {
        let stored = self
            .rt
            .stockpiles
            .iter()
            .any(|&p| w.container(p).is_some_and(|c| c.contains_key(item)));
        let in_use = self
            .machine_runs
            .iter()
            .any(|r| r.tools_inside().iter().any(|(i, _)| i == item))
            || self
                .colonists
                .iter()
                .any(|c| w.cargo(c.id).contains_key(item));
        if stored || in_use {
            return;
        }
        // The new order must not draw on what the asking job holds.
        let acting = self.rt.craft_acting.take();
        self.request_build_craft(w, item, count);
        self.rt.craft_acting = acting;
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
            self.machine_runs[next].on = self.machine_runs[done].on.clone();
        }
        out
    }

    /// Forgets held tools that a player has taken out; an unloaded machine is left as remembered.
    pub(crate) fn prune_held_tools(&mut self, w: &dyn World) {
        for run in &mut self.machine_runs {
            let Some(inside) = run.at.and_then(|p| super::run::input_contents(w, p)) else {
                continue;
            };
            run.held.retain(|(item, _)| inside.contains_key(item));
        }
    }
}
