//! Animal corpses and rot (spec 3). A2.

use super::{CorpseState, Settings};
use crate::core::camp::Camp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Fresh,
    Rotting,
    Dessicated,
    Gone,
}

/// The stage of a rot value. Filled by A2.
pub fn stage(_corpse: &CorpseState) -> Stage {
    Stage::Fresh
}

/// Advances the rot to `now` at `rate`. Filled by A2 (through `corpses::advance`).
pub fn advance(_corpse: &mut CorpseState, _rate: f32, _now: u64) {}

/// The share of the drops butchering gives at this stage, before efficiency. Filled by A2.
pub fn yield_factor(_stage: Stage) -> f32 {
    1.0
}

/// Whether a camp's kill keeps a body: A2 owns "no butcher table, hunting is unchanged" (spec 5.7). Filled by A2.
pub fn keeps_corpse(_camp: &Camp, _hunt: bool) -> bool {
    false
}

/// Which loaded corpse (index into death ticks) goes first over the cap. Filled by A2.
pub fn over_cap(_died: &[u64], _rules: &Settings) -> Option<usize> {
    None
}
