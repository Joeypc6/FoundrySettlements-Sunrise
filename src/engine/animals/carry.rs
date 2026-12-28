//! Carrying an animal (spec 5.4). A3.

use crate::core::animals::{big_beds, rescue};
use crate::core::animals::butcher::CARRY_Y_OFFSET;
use crate::core::animals::{TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;

/// Sets or clears `NoGravity` on an entity via NBT merge (always safe across all mobs).
pub(super) fn set_no_gravity(host: &mut dyn ServerHost, entity: EntityRef, no_gravity: bool) {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("NoGravity"), Tag::Byte(i8::from(no_gravity)));
    let _ = entity.merge_nbt(host, nbt);
}

fn is_tagged_animal(host: &dyn Host, entity: EntityRef) -> bool {
    let f = super::table::get(entity.id().get());
    if f.corpse || f.downed || f.tamed {
        return true;
    }
    entity.tags(host).is_some_and(|tags| tags.contains(TAG_CORPSE) || tags.contains(TAG_DOWNED) || tags.contains(TAG_TAMED))
}

fn along_bed(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<([f64; 2], f32)> {
    let state = level.block_state(host, pos)?;
    let states = host.block_states();
    let meta = states.metadata()?;
    rescue::lie_along(state.property(&*meta, "facing").ok()??, state.property(&*meta, "part").ok()??)
}

/// Lifts/holds `animal` 1.2 blocks above carrier `c` (`to == None`), or sets it down at `to` and restores gravity. A3.
pub fn carry(w: &mut SunriseWorld<'_, '_>, c: ColonistId, animal: EntityRef, to: Option<Pos>) -> Result<(), Reason> {
    let level = w.level;
    let carrier = w.entities.get(&c).copied();
    let host = &mut **w.host.get_mut();
    if animal.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    match to {
        None => {
            let carrier = carrier.ok_or(Reason::Unloaded)?;
            let pos = carrier.position(&*host).ok_or(Reason::Unloaded)?;
            set_no_gravity(host, animal, true);
            if let Some(mob) = host.mob(animal) {
                let _ = mob.set_ai_paused(host, true);
            }
            let _ = animal.detach_leash(host, true);
            let _ = animal.stop_riding(host);
            let _ = animal.teleport_to(host, [pos[0], pos[1] + CARRY_Y_OFFSET, pos[2]], None);
            Ok(())
        }
        Some(pos) => {
            set_no_gravity(host, animal, false);
            let block_id = level.block_state(&*host, pos).and_then(|bs| bs.block().id(&*host).map(str::to_owned));
            let y = match block_id.as_deref() {
                Some(crate::core::animals::ANIMAL_BED) => f64::from(pos[1]) + 0.35,
                Some(crate::core::animals::ANIMAL_SLEEPING_SPOT) => f64::from(pos[1]) + 0.0625,
                Some(id) if id != "minecraft:air" && id != "minecraft:cave_air" && id != "minecraft:void_air" => f64::from(pos[1]) + 1.0,
                _ => f64::from(pos[1]) + 0.05,
            };
            let big = block_id.as_deref().filter(|id| big_beds::is_big(id)).and_then(|_| crate::engine::big_beds::lay_point(&*host, level, pos));
            let along = if big.is_none() { along_bed(&*host, level, pos) } else { None };
            let [x, z] = along.map_or([0.5, 0.5], |(cell, _)| cell);
            let at = big.unwrap_or([f64::from(pos[0]) + x, y, f64::from(pos[2]) + z]);
            let _ = animal.teleport_to(host, at, along.map(|(_, yaw)| [yaw, 0.0]));
            if let Some((_, yaw)) = along {
                // A paused mob never brings its body round to where it looks.
                let _ = animal.set_body_yaw(host, yaw);
            }
            let f = super::table::get(animal.id().get());
            if !f.downed && !f.corpse {
                if let Some(mob) = host.mob(animal) {
                    let _ = mob.set_ai_paused(host, false);
                }
            }
            Ok(())
        }
    }
}

/// Clears `NoGravity` on tagged animals when they join a level so a save mid-carry never leaves one floating (spec 5.4). A3.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, _kind: &str) {
    if is_tagged_animal(&*host, entity) {
        set_no_gravity(host, entity, false);
    }
}

/// Probe for `reentry_tests`: confirms carry hooks only touch `table`, never `with_state`.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::table::get(id);
}
