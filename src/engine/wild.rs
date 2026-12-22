//! A player's knock-down of a wild person (#439).

use super::state::try_with_state;
use crate::core::camp::Camp;
use crate::core::events::Role;
use crate::core::wild::KNOCKDOWN_HEALTH;
use mod_api::*;
use std::sync::Mutex;

/// Entity id and UUID of each loaded wild person: the hit hook cannot read an entity's UUID.
static WILD: Mutex<Vec<(u32, u128)>> = Mutex::new(Vec::new());

pub fn publish(host: &dyn ServerHost, level: LevelRef, camps: &[Camp]) {
    let ids = camps
        .iter()
        .flat_map(|c| &c.trade.guests)
        .filter(|g| matches!(g.role, Role::Wild { .. }))
        .filter_map(|g| {
            Some((
                level.entity_by_uuid(host, EntityUuid(g.uuid))?.id().get(),
                g.uuid,
            ))
        })
        .collect();
    *WILD.lock().unwrap_or_else(|e| e.into_inner()) = ids;
}

pub fn reset() {
    WILD.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn incoming_damage(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if event.kind != super::COLONIST {
        return Flow::Continue;
    }
    let found = WILD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|w| i64::from(w.0) == i64::from(event.entity))
        .map(|w| w.1);
    let Some(uuid) = found else {
        return Flow::Continue;
    };
    let by_player = matches!(level.causing().and_then(|c| c.holder()), Some(Holder::Player(p)) if p != super::FAKE_UUID);
    let Some(health) = level.victim().and_then(|v| v.health()) else {
        return Flow::Continue;
    };
    if !by_player || health - event.container.new_damage() > KNOCKDOWN_HEALTH {
        return Flow::Continue;
    }
    let down = try_with_state(|s| {
        let down = s.camps.iter_mut().any(|c| c.knock_down_wild(uuid));
        s.dirty |= down;
        down
    });
    if down == Some(true) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}
