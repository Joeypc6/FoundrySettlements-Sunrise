//! RAIDS R8: pirate and Norse ship raids (SRE, SBU). R0 stub: no ship ever fits, so everyone walks.

use super::raids::Culture;
use super::{Pos, World};

/// Whether `culture`'s ship for `raiders` fits at the spawn point `at`.
pub fn fits(_w: &dyn World, _at: Pos, _culture: Culture, _raiders: u32) -> bool {
    false
}
