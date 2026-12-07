//! Carry On rules (spec 8.2). C1.

use super::Flags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pickup {
    /// Carry On's own rules.
    Untouched,
    Allow,
    RefuseWild,
    RefuseNotYours,
}

/// The pickup row of spec 8.2. Filled by C1.
pub fn pickup(_flags: Flags, _listed: bool, _animal_category: bool, _may_manage: bool) -> Pickup {
    Pickup::Untouched
}
