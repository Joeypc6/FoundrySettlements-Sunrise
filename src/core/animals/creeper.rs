//! Creeper livestock (spec 9B). K1.

use super::Settings;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    pub power: f32,
    pub fire: bool,
}

/// The death blast, `None` when the rules or the damage type give none. Filled by K1.
pub fn death_blast(_damage_type: &str, _charged: bool, _rules: &Settings) -> Option<Blast> {
    None
}
