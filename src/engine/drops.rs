//! Things off bodies that the camp step could not drop inside a host transaction: dropped at the server tick end.

use super::state::{self, State, try_with_state};
use super::{DIMENSION, world};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Drops what is due in every camp, and saves at once when something landed, so a reload cannot drop it again.
pub(crate) fn drop_pending(host: &mut dyn ServerHost) {
    if !host.transaction_matches(None) {
        return;
    }
    let Some(level) = host.level(DIMENSION) else {
        return;
    };
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let _ = try_with_state(|state| {
        let mut landed = false;
        let State {
            camps,
            cargo,
            creatures,
            ..
        } = &mut *state;
        for camp in camps
            .iter_mut()
            .filter(|c| c.pending_drops.iter().any(|d| d.next_try <= time) || time % 10 == 0 && !c.gear_drops.is_empty())
        {
            let mut w = world::SunriseWorld {
                traversal: Default::default(),
                host: RefCell::new(&mut *host),
                level,
                entities: HashMap::new(),
                cargo: &mut *cargo,
                known: RefCell::new(&mut *creatures),
                uuids: HashMap::new(),
                hands: None,
                time,
                night: false,
                power: None,
            };
            camp.retry_drops(&mut w);
            camp.land_gear(&mut w);
            landed |= std::mem::take(&mut camp.rt.drops_landed) | std::mem::take(&mut camp.rt.gear.changed);
        }
        if landed {
            state.dirty = true;
            super::townhall::refresh(&state.camps);
            state::save(host, state);
        }
    });
}
