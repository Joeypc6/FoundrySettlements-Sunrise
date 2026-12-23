//! Boats and carts taken from colony stock, set down for one ride and picked up again (#531).

use mod_api::*;

use super::state::{self, logical_item_id};
use crate::core::Pos;
use crate::core::vehicle as v;

fn carried(host: &dyn Host, rider: u128, want: fn(&str) -> bool) -> Option<String> {
    state::with_state(|s| {
        s.cargo
            .get(&rider)?
            .counts(host)
            .into_iter()
            .find(|(id, n)| *n > 0 && want(id))
            .map(|(id, _)| id)
    })
}

/// Puts `stack` in the rider's pack, or drops it at `at` when the pack is full.
fn keep(host: &mut dyn ServerHost, level: LevelRef, rider: u128, at: [f64; 3], stack: ItemStack) {
    let added = state::with_state(|s| {
        s.dirty = true;
        s.cargo.entry(rider).or_default().inv_add(&*host, &stack)
    });
    let mut rest = stack;
    let left = rest.count().saturating_sub(added);
    if left > 0 && rest.set_count(left).is_ok() {
        drop_at(host, level, at, rest);
    }
}

fn drop_at(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], stack: ItemStack) {
    if level
        .spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10)
        .is_err()
    {
        log::warn!("Foundry Settlements: a vehicle item could not be dropped at {at:?}");
    }
}

/// The vehicle item the rider carries, else one moved into their pack from a nearby stockpile.
pub(super) fn fetch(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: u128,
    at: [f64; 3],
    stockpiles: &[Pos],
    want: fn(&str) -> bool,
) -> Option<String> {
    if let Some(id) = carried(&*host, rider, want) {
        return Some(id);
    }
    for &p in v::reachable(at, stockpiles).iter() {
        let Some(cap) = level.capability(host, &ITEMS, p, None) else {
            continue;
        };
        for i in 0..cap.size(host) {
            if cap.amount(host, i) == 0 {
                continue;
            }
            let Some(res) = cap.resource(host, i) else {
                continue;
            };
            let Some(id) = logical_item_id(&*host, &res).filter(|id| want(id)) else {
                continue;
            };
            let room =
                state::with_state(|s| s.cargo.entry(rider).or_default().inv_free(&*host, &res) > 0);
            if !room {
                return None;
            }
            let taken = host.transaction(|h, tx| {
                match cap.extract_at(h, tx, i, &res, 1).map_err(|_| ())? {
                    0 => Ok(None),
                    n => res.to_stack(n).map(Some).ok_or(()),
                }
            });
            if let Ok(Some(stack)) = taken {
                keep(host, level, rider, at, stack);
                return Some(id);
            }
        }
    }
    None
}

/// Sets the carried vehicle item down at `at`; the item goes back to the pack when that fails.
pub(super) fn place(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: u128,
    item: &str,
    at: [f64; 3],
) -> Option<(u128, ItemStack)> {
    let stack = state::with_state(|s| {
        let one = s.cargo.get_mut(&rider)?.take_one(&*host, item)?;
        s.dirty = true;
        Some(one)
    })?;
    let spawned = level.summon(host, item, at, Compound::new()).ok().flatten();
    match spawned.and_then(|e| e.uuid(host)) {
        Some(uuid) => Some((uuid, stack)),
        None => {
            keep(host, level, rider, at, stack);
            None
        }
    }
}

/// Takes back an empty vehicle this module set down: into the rider's pack, or onto the ground when the rider is gone.
pub(super) fn pick_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: u128,
    vehicle: u128,
    stack: ItemStack,
) {
    let alive = |host: &dyn ServerHost, uuid: u128| {
        level
            .entity_by_uuid(host, EntityUuid(uuid))
            .filter(|e| e.is_alive(host) == Some(true))
    };
    let Some(entity) = alive(&*host, vehicle) else {
        return;
    };
    let owner = alive(&*host, rider);
    let Some(at) = owner.unwrap_or(entity).position(&*host) else {
        return;
    };
    if entity.is_vehicle(&*host) != Some(false) || !entity.discard(host) {
        return;
    }
    match owner {
        Some(owner) => {
            keep(host, level, rider, at, stack);
            let _ = owner.remove_tag(host, &v::placed_tag(vehicle));
        }
        None => drop_at(host, level, at, stack),
    }
}
