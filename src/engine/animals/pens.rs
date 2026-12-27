//! Pens and leads (spec 5.6, 5.7). H3.

use crate::core::animals::{handle_of, pens as core_pens};
use crate::core::camp::{Camp, ZoneKind};
use crate::core::jobs::Action;
use crate::core::{ColonistId, Pos, Reason};
use crate::engine::state::State;
use crate::engine::world::SunriseWorld;
use mod_api::*;

const LEASH_CLEANUP_EVERY: u64 = 40;

/// Detaches stale colonist leashes left behind when a leading job is aborted (without dropping lead items). H3.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if !state.rules.animals || now % LEASH_CLEANUP_EVERY != 0 {
        return;
    }
    for camp in &state.camps {
        if camp.herd.is_empty() || camp.colonists.is_empty() {
            continue;
        }
        let colonist_uuids: Vec<(u128, Option<u64>)> = camp
            .colonists
            .iter()
            .map(|c| {
                let leading = c.task.as_ref().and_then(|t| {
                    t.stages.iter().find_map(|s| match s.action {
                        Action::Unleash { target, .. } => Some(target),
                        _ => None,
                    })
                });
                (c.uuid, leading)
            })
            .collect();

        for row in &camp.herd {
            let Some(animal) = level.entity_by_uuid(&*host, EntityUuid(row.uuid)) else {
                continue;
            };
            let Some(LeashHolder::Entity(holder)) = animal.leash_holder(&*host) else {
                continue;
            };
            let Some(holder_uuid) = holder.uuid(host) else {
                continue;
            };
            if let Some((_, leading)) = colonist_uuids.iter().find(|(u, _)| *u == holder_uuid) {
                if *leading != Some(handle_of(row.uuid)) {
                    let _ = animal.detach_leash(host, false);
                }
            }
        }
    }
}

/// Attaches (`on = true`) or detaches (`on = false`) a handler's leash on `animal` (spec 5.3, 5.6). H3.
pub fn leash(w: &mut SunriseWorld<'_, '_>, c: ColonistId, animal: EntityRef, on: bool) -> Result<(), Reason> {
    let holder = w.entities.get(&c).copied();
    let host = &mut **w.host.get_mut();
    if animal.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    if on {
        let holder = holder.ok_or(Reason::Unloaded)?;
        if let Some(mob) = host.mob(animal) {
            let _ = mob.clear_restriction(host);
        }
        if animal.leash_to(host, holder) {
            Ok(())
        } else {
            Err(Reason::Refused("couldn't leash animal".into()))
        }
    } else {
        let _ = animal.detach_leash(host, false);
        Ok(())
    }
}

/// Whether `holder` is somebody or a knot: the host answers `Unleashed`, not nothing, for an animal without a lead.
pub fn on_lead(holder: Option<LeashHolder>) -> bool { matches!(holder, Some(LeashHolder::Entity(_) | LeashHolder::Knot(_))) }

/// Orders `animal` to walk to `to`.
pub fn walk(w: &mut SunriseWorld<'_, '_>, animal: EntityRef, to: Pos) {
    let host = &mut **w.host.get_mut();
    if let Some(mob) = host.mob(animal) {
        let at = [f64::from(to[0]) + 0.5, f64::from(to[1]), f64::from(to[2]) + 0.5];
        let _ = mob.move_to(host, at, 1.0);
    }
}

/// Applies or clears `restrict_to` on `animal` to keep it inside its pen or area (spec 5.6). H3.
pub fn restrict(w: &mut SunriseWorld<'_, '_>, animal: EntityRef, area: Option<(Pos, i32)>) {
    let host = &mut **w.host.get_mut();
    let Some(mob) = host.mob(animal) else {
        return;
    };
    match area {
        Some((at, radius)) => {
            let _ = mob.restrict_to(host, at, radius.max(1));
        }
        None => {
            let _ = mob.clear_restriction(host);
        }
    }
}

/// Grazeable columns per pasture zone, for the Pens page.
pub(crate) fn grass_cells(host: &dyn Host, level: LevelRef, camp: &Camp) -> Vec<(u32, u32)> {
    let block_is = |p: Pos, test: fn(&str) -> bool| level.block_state(host, p).and_then(|s| s.block().id(host)).is_some_and(test);
    camp.zones
        .iter()
        .filter(|z| z.kind == ZoneKind::Pasture)
        .map(|z| (z.id, core_pens::grass_columns(z, |p| block_is(p, super::hunger::is_graze_foliage), |p| block_is(p, super::hunger::is_graze_ground))))
        .collect()
}

/// Probe for `reentry_tests`: confirms pens hooks touch no state lock.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::table::get(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_animal_without_a_lead_is_not_on_one() {
        assert!(!on_lead(Some(LeashHolder::Unleashed)));
        assert!(!on_lead(None));
        assert!(on_lead(Some(LeashHolder::Knot(Default::default()))));
    }
}
