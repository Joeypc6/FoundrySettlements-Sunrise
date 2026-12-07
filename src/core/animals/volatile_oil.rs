//! Volatile Oil (spec 9C). F1.

use super::Settings;

/// The item's one spelling in code (spec Naming).
pub const VOLATILE_OIL: &str = "foundry_settlements:volatile_oil";

/// Furnace burn ticks of one item. Filled by F1.
pub fn burn_ticks() -> u32 {
    3200
}

/// The blast radius of a stack of `count`; `None` when the rule is off. Filled by F1.
pub fn blast_radius(_count: u32, _rules: &Settings) -> Option<f32> {
    None
}
