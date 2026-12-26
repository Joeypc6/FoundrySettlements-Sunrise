//! Allegiance (spec 9). R1.

use super::Owner;
use crate::core::camp::Camp;
use crate::core::permissions::Rank;
use crate::core::{Creature, Pos};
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

/// The snapshot hooks read: members, ranks, faction stances and claims.
#[derive(Clone, Debug, Default)]
pub struct Relations {
    pub entries: HashMap<(Side, Side), Stance>,
    /// `(colony, claim heart, claim radius in chunks)`.
    pub claims: Vec<(u32, Pos, i32)>,
}

impl Relations {
    pub fn build(camps: &[Camp]) -> Relations {
        use crate::core::factions::Status;
        let mut table = Relations::default();
        let mut ordered: Vec<&Camp> = camps.iter().collect();
        ordered.sort_by_key(|c| c.colony_id);
        for camp in ordered {
            table.claims.push((camp.colony_id, camp.hall.unwrap_or(camp.center), camp.claim_radius));
            let colony = Side::Colony(camp.colony_id);
            let player = Side::Player(camp.owner);
            table.entries.insert((colony, player), Stance::Ally);
            for &(uuid, rank) in &camp.permissions.players {
                let stance = match rank {
                    Rank::Owner | Rank::Officer | Rank::Member | Rank::Friend => Stance::Ally,
                    Rank::Hostile => Stance::Hostile,
                    Rank::Neutral | Rank::Visitor => Stance::Neutral,
                };
                table.entries.insert((colony, Side::Player(uuid)), stance);
                if stance != Stance::Neutral {
                    table.combine(player, Side::Player(uuid), stance);
                }
            }
            for faction in &camp.factions.list {
                let stance = match faction.status {
                    Status::Ally => Stance::Ally,
                    Status::Neutral => Stance::Neutral,
                    Status::Hostile => Stance::Hostile,
                };
                table.entries.insert((colony, Side::Faction(faction.id)), stance);
                table.combine(player, Side::Faction(faction.id), stance);
            }
            table.entries.insert((player, colony), Stance::Ally);
            for other in camps {
                if camp.colony_id != other.colony_id && camp.permissions.rank_of(other.owner, camp.owner) == Rank::Hostile {
                    table.entries.insert((colony, Side::Colony(other.colony_id)), Stance::Hostile);
                    table.combine(player, Side::Colony(other.colony_id), Stance::Hostile);
                }
            }
        }
        // A person any of the owner's colonies calls an ally is no enemy through their colony either.
        for camp in camps {
            for other in camps {
                let player = Side::Player(camp.owner);
                let enemy = (player, Side::Colony(other.colony_id));
                if table.entries.get(&enemy) == Some(&Stance::Hostile) && relation(&table, player, Side::Player(other.owner)) == Stance::Ally {
                    table.entries.insert(enemy, Stance::Ally);
                }
            }
        }
        table
    }

    /// A player's animals follow all their colonies' books: any Ally wins, else the lowest colony id.
    fn combine(&mut self, player: Side, other: Side, stance: Stance) {
        let entry = self.entries.entry((player, other)).or_insert(stance);
        if stance == Stance::Ally {
            *entry = Stance::Ally;
        }
    }

    /// Whether `pos` is on the colony's claimed land.
    pub fn colony_holds(&self, colony: u32, pos: Pos) -> bool {
        let at = crate::core::claims::chunk(pos);
        self.claims.iter().any(|&(id, heart, radius)| {
            let h = crate::core::claims::chunk(heart);
            id == colony && (h[0] - at[0]).abs() <= radius && (h[1] - at[1]).abs() <= radius
        })
    }

    /// Writes into each camp the colonies it ranks as enemies, for [`hostile_to`].
    pub fn mark_hostile_colonies(&self, camps: &mut [Camp]) {
        let ids: Vec<u32> = camps.iter().map(|c| c.colony_id).collect();
        for camp in camps {
            let own = Side::Colony(camp.colony_id);
            camp.rt.hostile_colonies = ids.iter().copied().filter(|&id| relation(self, own, Side::Colony(id)) == Stance::Hostile).collect();
        }
    }
}

/// Who is who by entity uuid: `(uuid, side, colonist id)`. Prisoners are on no side; raiders are enemies.
pub fn people(camps: &[Camp]) -> Vec<(u128, Side, Option<u32>)> {
    let mut list = Vec::new();
    for camp in camps {
        let colony = Side::Colony(camp.colony_id);
        list.extend(camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| (c.uuid, colony, Some(c.id.0))));
        let raiders = camp.raids.active.iter().flat_map(|r| &r.points).flat_map(|p| &p.members);
        list.extend(raiders.map(|m| (m.uuid, Side::Monster, None)));
    }
    list
}

/// How `owner` (a colony or player side) stands to `other`.
pub fn relation(table: &Relations, owner: Side, other: Side) -> Stance {
    if owner == other && matches!(owner, Side::Colony(_) | Side::Player(_)) {
        Stance::Ally
    } else if other == Side::Monster {
        Stance::Hostile
    } else {
        table.entries.get(&(owner, other)).copied().unwrap_or(Stance::Neutral)
    }
}

/// Whether a tamed animal may keep a target; `provoked`: it hurt the animal or its master lately, or was ordered.
pub fn keeps_target(stance: Stance, provoked: bool) -> bool {
    match stance {
        Stance::Ally => false,
        Stance::Neutral => provoked,
        Stance::Hostile => true,
    }
}

/// Whether an animal of `owner` must drop `target`.
pub fn clears_target(table: &Relations, owner: Owner, target: Side, provoked: bool) -> bool {
    !keeps_target(relation(table, Side::from(owner), target), provoked)
}

/// Whether damage by an animal of `owner` to a non-player victim is cancelled.
pub fn blocks_ally_damage(table: &Relations, owner: Owner, victim: Option<Side>) -> bool {
    victim.is_some_and(|side| relation(table, Side::from(owner), side) == Stance::Ally)
}

/// Whether a `kind` defender must drop a tamed animal of `owner` standing at `pos`.
pub fn defender_clears(table: &Relations, kind: &str, owner: Owner, pos: Pos) -> bool {
    matches!(owner, Owner::Colony(colony) if is_defender(kind) && table.colony_holds(colony, pos))
}

/// Golems: they leave a colony's tamed animals alone on its land.
pub fn is_defender(kind: &str) -> bool {
    matches!(kind, "minecraft:iron_golem" | "minecraft:snow_golem")
}

/// A tamed mob whose owner is hostile to the camp counts as a threat again (spec 0.3).
pub fn hostile_to(camp: &Camp, creature: &Creature) -> bool {
    creature.tamed
        && match creature.owner {
            Some(Owner::Player(p)) => camp.permissions.rank_of(p, camp.owner) == Rank::Hostile,
            Some(Owner::Colony(id)) => camp.rt.hostile_colonies.contains(&id),
            None => false,
        }
}

/// Whether downed-only hostile kinds may be tamed; their targets are filtered by the relation table.
pub fn hostile_taming_enabled() -> bool {
    true
}
