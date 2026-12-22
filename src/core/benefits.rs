//! LIFE5: what a machine or a better store did for a colonist, recorded only once it really happened.

use super::camp::{Camp, TaskKind};
use super::jobs::JobKey;
use super::{ColonistId, Pos, World};
use serde::{Deserialize, Serialize};

/// A craft a colonist left in an electric furnace, waiting for its output to be collected.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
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
        let (id, by) = (c.id, c.name.clone());
        match c.task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Deposit) => {
                if self.rt.shortcuts.remove(&(id, to)) {
                    self.recent.haul = Some(Haul {
                        by,
                        item: item.to_owned(),
                        pos: to,
                        storage: w.block_id(to),
                    });
                }
            }
            Some(TaskKind::Job(JobKey::Craft { .. })) => {
                let Some(output) = super::power_machines::smelt_recipe(item) else {
                    return;
                };
                if w.block(to).id() == Some(super::power_machines::ELECTRIC_FURNACE) {
                    self.recent.handed.retain(|h| h.pos != to);
                    self.recent.handed.push(Handoff {
                        by,
                        item: output.to_owned(),
                        pos: to,
                    });
                }
            }
            _ => {}
        }
    }

    pub(crate) fn note_collected(&mut self, i: usize, from: Pos, item: &str) {
        if !matches!(
            self.colonists[i].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(JobKey::SmeltUnload { .. }))
        ) {
            return;
        }
        if let Some(n) = self
            .recent
            .handed
            .iter()
            .position(|h| h.pos == from && h.item == item)
        {
            self.recent.automated = Some(self.recent.handed.remove(n));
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
