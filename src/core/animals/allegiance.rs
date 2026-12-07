//! Allegiance (spec 9). R1.

use super::Owner;
use crate::core::Creature;
use crate::core::camp::Camp;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    Ally,
    #[default]
    Neutral,
    Hostile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Colony(u32),
    Player(u128),
    Faction(u8),
    Monster,
    Other,
}

impl From<Owner> for Side {
    fn from(o: Owner) -> Side {
        match o {
            Owner::Colony(c) => Side::Colony(c),
            Owner::Player(p) => Side::Player(p),
        }
    }
}

/// The snapshot hooks read: members, ranks and faction stances. R1 adds fields.
#[derive(Clone, Debug, Default)]
pub struct Relations {
    pub entries: HashMap<(Side, Side), Stance>,
}

impl Relations {
    /// Rebuilt on the level tick. Filled by R1.
    pub fn build(_camps: &[Camp]) -> Relations {
        Relations::default()
    }
}

/// How `owner` (a colony or player side) stands to `other`. Filled by R1.
pub fn relation(_table: &Relations, _owner: Side, _other: Side) -> Stance {
    Stance::Neutral
}

/// A tamed mob whose owner is hostile to the camp counts as a threat again (spec 0.3). Filled by R1.
pub fn hostile_to(_camp: &Camp, _creature: &Creature) -> bool {
    false
}

/// Whether downed-only hostile kinds may be tamed: R1 flips this once targets are filtered.
pub fn hostile_taming_enabled() -> bool {
    false
}
