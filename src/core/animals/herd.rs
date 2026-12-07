//! The colony herd (spec 0.2, 5). H1.

use super::{HerdAnimal, Marks};
use crate::core::World;
use crate::core::camp::Camp;

/// The row of an animal (read by N1, H3, U1 and others). Filled by H1.
pub fn row(camp: &Camp, uuid: u128) -> Option<&HerdAnimal> {
    camp.herd.iter().find(|a| a.uuid == uuid)
}

/// Filled by H1.
pub fn row_mut(camp: &mut Camp, uuid: u128) -> Option<&mut HerdAnimal> {
    camp.herd.iter_mut().find(|a| a.uuid == uuid)
}

/// Adds or replaces an animal's row (tamed, marked, back from away). Filled by H1.
pub fn upsert(_camp: &mut Camp, _animal: HerdAnimal) {}

/// Drops a row (death, release, Forget). Filled by H1.
pub fn forget(_camp: &mut Camp, _uuid: u128) -> bool {
    false
}

/// Marks a row (the Wild page and `/foundry animal mark`). Filled by H1.
pub fn mark(_camp: &mut Camp, _uuid: u128, _marks: Marks) -> bool {
    false
}

/// The camp tick's herd pass: refreshes rows from loaded entities. Filled by H1.
pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}
