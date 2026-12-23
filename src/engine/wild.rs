//! A player's or a mob's knock-down of a wild person (#439).

use super::state::try_with_state;
use crate::core::camp::Camp;
use crate::core::events::{Guest, Rescue, Role};
use crate::core::wild::{Attacker, Blow, blow};
use mod_api::*;
use std::sync::Mutex;

/// Entity id, UUID and "is down" of each loaded wild person: the hit hook cannot read an entity's UUID.
static WILD: Mutex<Vec<(u32, u128, bool)>> = Mutex::new(Vec::new());

/// Whether a guest is watched, and if so whether they are already down.
fn watched(g: &Guest) -> Option<bool> {
    match g.role {
        Role::Wild { .. } => Some(false),
        Role::Survivor { rescue: Rescue::Down | Rescue::Carried, .. } if g.wild => Some(true),
        _ => None,
    }
}

pub fn publish(host: &dyn ServerHost, level: LevelRef, camps: &[Camp]) {
    let ids = camps
        .iter()
        .flat_map(|c| &c.trade.guests)
        .filter_map(|g| {
            let down = watched(g)?;
            Some((level.entity_by_uuid(host, EntityUuid(g.uuid))?.id().get(), g.uuid, down))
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
        .map(|w| (w.1, w.2));
    let Some((uuid, down)) = found else {
        return Flow::Continue;
    };
    let by = match level.causing().and_then(|c| c.holder()) {
        Some(Holder::Player(p)) if p != super::FAKE_UUID => Attacker::Player,
        Some(Holder::Entity(_)) => Attacker::Mob,
        _ => Attacker::Other,
    };
    let Some(health) = level.victim().and_then(|v| v.health()) else {
        return Flow::Continue;
    };
    match blow(down, by, health, event.container.new_damage()) {
        Blow::Lands => Flow::Continue,
        Blow::Shrugged => Flow::Cancel,
        Blow::KnocksDown => {
            let knocked = try_with_state(|s| {
                let knocked = s.camps.iter_mut().any(|c| c.knock_down_wild(uuid));
                s.dirty |= knocked;
                knocked
            });
            if knocked != Some(true) {
                return Flow::Continue;
            }
            // The next blow may come before the next publish.
            if let Some(w) = WILD.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|w| w.1 == uuid) {
                w.2 = true;
            }
            Flow::Cancel
        }
    }
}
