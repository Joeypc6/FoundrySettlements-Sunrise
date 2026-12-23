//! LIFE5: what a machine or a better store did for a colonist, recorded only once it really happened.

use super::camp::{Camp, TaskKind};
use super::jobs::JobKey;
use super::{ColonistId, Pos, Work, World};
use serde::{Deserialize, Serialize};

/// The last output a colonist was seen taking out of an electric furnace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collected {
    pub by: String,
    pub item: String,
    pub pos: Pos,
}

/// The last load stored somewhere a shorter walk away than the nearest store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Haul {
    pub by: String,
    pub item: String,
    pub pos: Pos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<String>,
}

/// A craft a colonist has handed to a machine, until their next job is seen.
#[derive(Clone, Debug)]
pub struct Handoff {
    pub item: String,
    pub pos: Pos,
}

/// The last colonist a machine freed, and the work they moved to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    pub by: String,
    pub work: Work,
    pub item: String,
    pub pos: Pos,
}

impl Camp {
    pub(crate) fn note_stored(&mut self, i: usize, w: &dyn World, to: Pos, item: &str) {
        let c = &self.colonists[i];
        if let Some(TaskKind::Job(JobKey::Craft { item: output })) = c.task.as_ref().map(|t| &t.kind) {
            if w.block(to).id() == Some(super::power_machines::ELECTRIC_FURNACE) {
                self.rt.freed.insert(c.id, Handoff { item: output.clone(), pos: to });
            }
        }
        if matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Deposit))
            && self.rt.shortcuts.remove(&(c.id, to))
        {
            self.recent.haul = Some(Haul {
                by: c.name.clone(),
                item: item.to_owned(),
                pos: to,
                storage: w.block_id(to),
            });
        }
    }

    pub(crate) fn note_collected(&mut self, i: usize, w: &dyn World, from: Pos, item: &str) {
        let c = &self.colonists[i];
        if matches!(
            c.task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(JobKey::SmeltUnload { .. }))
        ) && w.block(from).id() == Some(super::power_machines::ELECTRIC_FURNACE)
        {
            self.recent.collected = Some(Collected {
                by: c.name.clone(),
                item: item.to_owned(),
                pos: from,
            });
        }
    }

    /// Records the first other job a freed colonist takes; meals, sleep and storing cargo don't count.
    pub(crate) fn note_switches(&mut self) {
        let (colonists, recent) = (&self.colonists, &mut self.recent);
        self.rt.freed.retain(|id, from| {
            let Some(c) = colonists.iter().find(|c| c.id == *id) else { return false };
            let Some(TaskKind::Job(key)) = c.task.as_ref().map(|t| &t.kind) else { return true };
            if matches!(key, JobKey::Craft { item } if *item == from.item) {
                return true;
            }
            recent.switched = Some(Switch { by: c.name.clone(), work: key.work(), item: from.item.clone(), pos: from.pos });
            false
        });
    }

    /// Remembers which of `id`'s planned stores beat the nearest one, replacing its earlier plan.
    pub(crate) fn plan_shortcuts(
        &mut self,
        id: ColonistId,
        shorter: impl IntoIterator<Item = Pos>,
    ) {
        self.rt.shortcuts.retain(|(c, _)| *c != id);
        self.rt
            .shortcuts
            .extend(shorter.into_iter().map(|p| (id, p)));
    }
}
