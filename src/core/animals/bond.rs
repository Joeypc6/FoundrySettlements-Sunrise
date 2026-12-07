//! Bonding and nuzzling (spec 6). B1.

use super::{AnimalData, MasterRef};
use crate::core::World;
use crate::core::camp::Camp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Tamed,
    Trained,
    Tended,
    Near,
}

/// Rolls (`roll` 0..100000) a bond with `who`. Filled by B1.
pub fn try_bond(_data: &mut AnimalData, _who: MasterRef, _cause: Cause, _roll: u32) -> bool {
    false
}

/// A bonded animal died or was lost: the bonded person's thought. Filled by B1.
pub(crate) fn lost(_camp: &mut Camp, _data: &AnimalData, _died: bool, _now: u64) {}

/// The camp tick's bond and nuzzle pass. Filled by B1.
pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}
