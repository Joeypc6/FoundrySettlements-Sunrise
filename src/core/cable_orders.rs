//! Planned cable runs (#148): the colony's electricians lay them, builders while there is none.

use super::Work;
use super::camp::{BuildOrder, Camp, Colonist};
use super::power::CableSpec;

fn is_cable_run(order: &BuildOrder) -> bool {
    !order.blueprint.parts.is_empty()
        && order
            .blueprint
            .parts
            .iter()
            .all(|p| CableSpec::from_block_id(&p.block).is_some())
}

impl Camp {
    /// An electrician by trade: hired as one, or told to put electric work first.
    pub(crate) fn is_electrician(&self, c: &Colonist) -> bool {
        self.effective_priority(c, Work::Electrician) == Some(1)
    }

    /// Whether `order` is left to the electricians: a cable run while one can work.
    pub(crate) fn for_electricians(&self, order: &BuildOrder) -> bool {
        let now = self.rt.last_tick.unwrap_or(0);
        is_cable_run(order)
            && self.colonists.iter().any(|c| {
                self.is_electrician(c)
                    && c.on_caravan.is_none()
                    && !c.is_child(now)
                    && !self.rt.downed.contains(&c.id)
            })
    }
}
