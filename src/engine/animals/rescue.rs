//! Carrying hurt animals to animal beds (spec 5.5). H4.

use crate::core::animals::Order;
use crate::core::animals::big_beds;
use crate::core::animals::rescue::{is_on_bed, rest_places};
use crate::engine::state::State;
use mod_api::*;

const BED_FREE_STEP: u64 = 20;

/// H4.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % BED_FREE_STEP != 0 || !state.rules.animals || !state.rules.animal_downed {
        return;
    }
    for camp in &mut state.camps {
        if rest_places(camp).next().is_none() {
            continue;
        }
        let beds: Vec<_> = rest_places(camp).flat_map(|bed| big_beds::cells_of(camp, bed)).collect();
        for row in &mut camp.herd {
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(row.uuid)) else {
                continue;
            };
            if !super::table::get(entity.id().get()).downed {
                continue;
            }
            let Some(pos) = entity.position(&*host) else {
                continue;
            };
            if !beds.iter().any(|&bed| is_on_bed(pos, bed)) {
                continue;
            }
            // Spec 5.5: a downed animal resting on an animal bed or spot stays Free after waking.
            let mut data = super::read(host, entity).unwrap_or_else(|| row.data.clone());
            if data.order != Order::Free {
                data.order = Order::Free;
                super::write(host, entity, &data);
                row.data.order = Order::Free;
                state.dirty = true;
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::table::get(id);
}
