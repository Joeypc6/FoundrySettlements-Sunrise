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
    pub fn build(camps: &[Camp]) -> Relations {
        use crate::core::factions::Status;
        use crate::core::permissions::Rank;
        let mut table = Relations::default();
        for camp in camps {
            let colony = Side::Colony(camp.colony_id);
            let player = Side::Player(camp.owner);
            table.entries.insert((colony, player), Stance::Ally);
            for &(uuid, rank) in &camp.permissions.players {
                let stance = match rank {
                    Rank::Owner | Rank::Officer | Rank::Friend => Stance::Ally,
                    Rank::Hostile => Stance::Hostile,
                    Rank::Neutral => Stance::Neutral,
                };
                table.entries.insert((colony, Side::Player(uuid)), stance);
            }
            for faction in &camp.factions.list {
                let stance = match faction.status {
                    Status::Ally => Stance::Ally,
                    Status::Neutral => Stance::Neutral,
                    Status::Hostile => Stance::Hostile,
                };
                table.entries.insert((colony, Side::Faction(faction.id)), stance);
            }
            for other in camps {
                if camp.colony_id != other.colony_id && camp.permissions.rank_of(other.owner, camp.owner) == Rank::Hostile {
                    table.entries.insert((colony, Side::Colony(other.colony_id)), Stance::Hostile);
                }
            }
        }
        table
    }
}

/// How `owner` (a colony or player side) stands to `other`. Filled by R1.
pub fn relation(table: &Relations, owner: Side, other: Side) -> Stance {
    if owner == other && matches!(owner, Side::Colony(_) | Side::Player(_)) {
        Stance::Ally
    } else if other == Side::Monster {
        Stance::Hostile
    } else {
        table.entries.get(&(owner, other)).copied().unwrap_or(Stance::Neutral)
    }
}

/// A tamed mob whose owner is hostile to the camp counts as a threat again (spec 0.3). Filled by R1.
pub fn hostile_to(_camp: &Camp, _creature: &Creature) -> bool {
    false
}

/// Whether downed-only hostile kinds may be tamed: R1 flips this once targets are filtered.
pub fn hostile_taming_enabled() -> bool {
    false
}
