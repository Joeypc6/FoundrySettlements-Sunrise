//! #582: takes what a colonist can no longer hold off it: into its inventory, else onto the ground.

use super::world::{SunriseWorld, slot_of};
use crate::core::{ColonistId, Reason, Slot};
use mod_api::*;

impl SunriseWorld<'_, '_> {
    /// Extracts the whole stack, components and all, in one transaction; false when the slot is empty.
    pub(super) fn release_hand(&mut self, c: ColonistId, slot: Slot) -> Result<bool, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let entity = *self.entities.get(&c).ok_or(Reason::Unloaded)?;
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let held = {
            let host = self.host.borrow();
            living
                .with_equipment(&**host, slot_of(slot), |v| v.project())
                .flatten()
        };
        let Some(held) = held else { return Ok(false) };
        let place = ItemPlace::Equipment {
            entity: entity.id().get(),
            slot: slot_of(slot),
        };
        let resource = ItemResource::of(&held);
        let count = held.count();
        let host = &mut **self.host.get_mut();
        let taken = host.transaction(|host, tx| match place.extract(host, tx, &resource, count) {
            Ok(n) if n == count => Ok(()),
            _ => Err(()),
        });
        if taken.is_err() {
            if self.time % 1200 == 0 {
                super::state::trace(format!(
                    "t={} c{} cannot take the item from {slot:?}",
                    self.time, c.0
                ));
            }
            return Err(Reason::Refused("cannot take the item from the hand".into()));
        }
        // `keep_hands` puts a remembered main-hand item back, which would duplicate it.
        if slot == Slot::MainHand {
            if let Some(cargo) = self.cargo.get_mut(&uuid) {
                cargo.hand = None;
            }
        }
        super::state::trace(format!("t={} c{} released {slot:?}", self.time, c.0));
        self.retain_output(c, held, true)?;
        Ok(true)
    }
}
