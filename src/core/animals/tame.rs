//! Taming (spec 4). T1.

use super::data::AnimalDef;
use super::{AnimalData, Owner, Settings};

/// Chance of one attempt at the colony sim skill `s` (0..20). Filled by T1.
pub fn chance(_s: u32, _wildness: f32) -> f32 {
    0.0
}

/// Whether a colonist of skill `s` may try this kind (`min_handling` gates colonists only). Filled by T1.
pub fn colonist_may(_def: &AnimalDef, _s: u32) -> bool {
    false
}

/// Whether an attempt may start now: rules, cooldown, downed-only kinds. Filled by T1 (hostile kinds: `allegiance::hostile_taming_enabled`).
pub fn may_attempt(_def: &AnimalDef, _data: &AnimalData, _downed: bool, _rules: &Settings, _now: u64) -> bool {
    false
}

/// The owner in an animal's tame state (read by H1 and others). Filled by T1.
pub fn owner_of(data: &AnimalData) -> Option<Owner> {
    data.owner
}

/// A child's owner: the first tamed parent's. Filled by T1.
pub fn offspring_owner(parent: Option<Owner>, partner: Option<Owner>) -> Option<Owner> {
    parent.or(partner)
}
