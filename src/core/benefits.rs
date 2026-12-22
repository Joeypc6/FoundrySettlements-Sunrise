//! LIFE5: what a machine or a better store did for a colonist, recorded only once it really happened.

use super::camp::{Camp, TaskKind};
use super::jobs::JobKey;
use super::{ColonistId, Pos, World};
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

impl Camp {
    pub(crate) fn note_stored(&mut self, i: usize, w: &dyn World, to: Pos, item: &str) {
        let c = &self.colonists[i];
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
