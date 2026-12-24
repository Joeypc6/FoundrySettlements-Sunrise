//! The colony herd (spec 0.2, 5). H1.

use super::data::AnimalDef;
use super::{AnimalData, HerdAnimal, Marks, Owner};
use crate::core::World;
use crate::core::camp::{Camp, ZoneKind, block_of};
use serde::{Deserialize, Serialize};

/// A player's order for the colonists to slaughter their own animal (it stays out of the colony herd).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlaughterOrder {
    pub uuid: u128,
    pub owner: u128,
}

/// Whether the order still stands: the animal is alive, may be slaughtered and is still the orderer's own.
pub(crate) fn order_holds(order: &SlaughterOrder, data: &AnimalData) -> bool {
    data.corpse.is_none() && !data.never_butcher && data.owner == Some(Owner::Player(order.owner))
}

/// #157: whether this animal may ever be slaughtered, by what it saved and by its kind.
pub(crate) fn may_slaughter(data: &AnimalData, def: Option<&AnimalDef>) -> bool {
    !data.never_butcher && !def.is_some_and(AnimalDef::never_butcher)
}

/// What marking a row did; a refused mark is never taken for a missing row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marked {
    Set,
    NoRow,
    Refused,
}

/// The row of an animal (read by N1, H3, U1 and others).
pub fn row(camp: &Camp, uuid: u128) -> Option<&HerdAnimal> {
    camp.herd.iter().find(|a| a.uuid == uuid)
}

/// Mutable lookup of an animal's herd row.
pub fn row_mut(camp: &mut Camp, uuid: u128) -> Option<&mut HerdAnimal> {
    camp.herd.iter_mut().find(|a| a.uuid == uuid)
}

/// Adds or replaces an animal's row (tamed, marked, back from away).
pub fn upsert(camp: &mut Camp, animal: HerdAnimal) {
    if let Some(existing) = row_mut(camp, animal.uuid) {
        *existing = animal;
    } else {
        camp.herd.push(animal);
    }
}

/// Keeps what a loaded animal showed (an unreadable value keeps the last one); true if the row changed.
pub fn see(animal: &mut HerdAnimal, baby: Option<bool>, health: Option<(f32, f32)>) -> bool {
    let seen = (baby.or(animal.baby), health.or(animal.health));
    let changed = seen != (animal.baby, animal.health);
    (animal.baby, animal.health) = seen;
    changed
}

/// Drops a row (death, release, Forget).
pub fn forget(camp: &mut Camp, uuid: u128) -> bool {
    let before = camp.herd.len();
    camp.herd.retain(|a| a.uuid != uuid);
    camp.herd.len() != before
}

/// Marks a row (the Wild page and `/foundry animal mark`).
/// Clearing all marks on an untamed row drops it from the herd list.
pub fn mark(camp: &mut Camp, uuid: u128, marks: Marks) -> Marked {
    let Some(idx) = camp.herd.iter().position(|a| a.uuid == uuid) else {
        return Marked::NoRow;
    };
    if marks.slaughter && camp.herd[idx].data.never_butcher {
        return Marked::Refused;
    }
    if camp.herd[idx].data.owner.is_none() && marks == Marks::default() {
        camp.herd.remove(idx);
    } else {
        camp.herd[idx].marks = marks;
    }
    Marked::Set
}

/// The camp tick's herd pass: refreshes rows from loaded entities (the entity wins when loaded)
/// and drops dead or no-longer-colony rows (spec 0.2, 3.2).
pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, _now: u64) {
    let valid_pastures: Vec<u32> = camp.zones.iter().filter(|z| z.kind == ZoneKind::Pasture).map(|z| z.id).collect();
    let colony_id = camp.colony_id;

    let mut refreshed = Vec::with_capacity(camp.herd.len());
    for mut entry in std::mem::take(&mut camp.herd) {
        let handle = super::handle_of(entry.uuid);

        // A dead colony animal's row is dropped (spec 3.2).
        if camp.rt.dead_animals.iter().any(|c| c.handle == handle) || entry.data.corpse.is_some() {
            continue;
        }

        // Clear stale pen references if a pasture zone was removed.
        if entry.pen.is_some_and(|zid| !valid_pastures.contains(&zid)) {
            entry.pen = None;
        }

        // If loaded in this scan, the live entity's position and data win (spec 0.2).
        if let Some(c) = super::seen(camp, handle).cloned() {
            if c.corpse {
                continue;
            }
            entry.pos = block_of(c.pos);
            if !c.kind.is_empty() {
                entry.kind = c.kind.clone();
            }
            if let Some(data) = w.animal_data(handle) {
                if data.corpse.is_some() {
                    continue;
                }
                entry.data = data;
            } else if c.tamed && c.owner.is_some() {
                entry.data.owner = c.owner;
            }
            if c.tamed || entry.data.owner.is_some() {
                entry.marks.tame = false;
            }
            // Drop if ownership transferred to a player or another colony.
            match entry.data.owner {
                Some(Owner::Player(_)) => continue,
                Some(Owner::Colony(cid)) if colony_id != 0 && cid != colony_id => continue,
                _ => {}
            }
        }

        // A slaughter mark saved before the animal was known to leave no body is taken back.
        entry.marks.slaughter &= !entry.data.never_butcher;

        // Untamed rows exist only while marked (spec 0.3).
        if entry.data.owner.is_none() && entry.marks == Marks::default() {
            continue;
        }

        refreshed.push(entry);
    }
    camp.herd = refreshed;
}
