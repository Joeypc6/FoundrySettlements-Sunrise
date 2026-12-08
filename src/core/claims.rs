//! Colony claims, after MineColonies: a colony holds the chunks within `CLAIM_RADIUS` chunks of its
//! town hall (or, for a colony founded by command, of its centre). Only the owner and the players it
//! let in may break or place blocks there; colonies' claims never overlap; one town hall per colony.
//!
//! The adapter keeps a [`Claim`] per camp apart from the camps (protection hooks run inside the crew's
//! own actions, while the camps are borrowed).

use super::camp::Camp;
use super::rules::Rules;
use super::permissions::{Action, Permissions};
use super::{Line, Pos};
use crate::line;

/// Chunks claimed in each direction from the town hall's chunk (MineColonies' `initialColonySize`).
pub const CLAIM_RADIUS: i32 = 4;

/// What protection needs of a camp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub owner: u128,
    /// H2-permissions: ranks and their actions.
    pub perms: Permissions,
    pub name: String,
    pub hall: Option<Pos>,
    pub center: Pos,
    /// Chunks the claim reaches around its heart (B3-colony-distance; old saves: 4).
    pub radius: i32,
    /// FARMING / MORE_ORES research, in thousandths of extra drops (`block_drops` reads them here).
    pub farming: u32,
    pub ores: u32,
    /// W1-abandoned: everyone gets all actions except the five restricted ones.
    pub fully_abandoned: bool,
}

impl Claim {
    pub fn of(camp: &Camp) -> Claim {
        Claim {
            owner: camp.owner,
            perms: camp.permissions.clone(),
            name: camp.name.clone(),
            hall: camp.hall,
            center: camp.center,
            radius: camp.claim_radius,
            farming: super::research_effects::drop_permille(camp, super::research_effects::DropKind::Crop),
            ores: super::research_effects::drop_permille(camp, super::research_effects::DropKind::Ore),
            fully_abandoned: camp.fully_abandoned,
        }
    }

    /// Where the claim is centred: the town hall, else the camp's centre.
    pub fn heart(&self) -> Pos {
        self.hall.unwrap_or(self.center)
    }

    /// Whether `player` may do `action` in this colony.
    pub fn can(&self, player: u128, action: Action) -> bool {
        if self.fully_abandoned && super::permissions::fully_abandoned_allows(action) {
            return true;
        }
        self.perms.can(player, self.owner, action)
    }

    /// Whether `player` may see and command the colony (ACCESS_HUTS).
    pub fn admits(&self, player: u128) -> bool {
        self.can(player, Action::AccessHuts)
    }

    /// The extra-drop bonus (thousandths) a break at this claim gets by `breaker`: only the camp's own crew
    /// (`crew`, the fake player the colonists work through) or a player who may break blocks here earns it.
    pub fn drop_bonus(&self, breaker: Option<u128>, crew: u128, kind: super::research_effects::DropKind) -> u32 {
        let Some(who) = breaker else { return 0 };
        if who != crew && !self.can(who, Action::BreakBlocks) {
            return 0;
        }
        match kind {
            super::research_effects::DropKind::Crop => self.farming,
            super::research_effects::DropKind::Ore => self.ores,
        }
    }

    /// Whether the claim holds the chunk `p` is in.
    pub fn holds(&self, p: Pos) -> bool {
        within(chunk(self.heart()), chunk(p), self.radius)
    }
}

/// The chunk a block is in.
pub fn chunk(p: Pos) -> [i32; 2] {
    [p[0].div_euclid(16), p[2].div_euclid(16)]
}

fn within(a: [i32; 2], b: [i32; 2], r: i32) -> bool {
    (a[0] - b[0]).abs() <= r && (a[1] - b[1]).abs() <= r
}

/// The claim holding `p`.
pub fn claimed_by(claims: &[Claim], p: Pos) -> Option<usize> {
    claims.iter().position(|c| c.holds(p))
}

/// The colony `player` is standing in and belongs to; a fully abandoned one is nobody's.
pub fn own_colony_at(camps: &[Camp], player: u128, p: Pos) -> Option<usize> {
    camps.iter().position(|c| !c.fully_abandoned && c.admits(player) && Claim::of(c).holds(p))
}

/// Whether `player` may do `action` at `p`: unclaimed land is free, a claim asks the player's rank.
pub fn may(claims: &[Claim], player: u128, p: Pos, action: Action) -> bool {
    claimed_by(claims, p).is_none_or(|i| claims[i].can(player, action))
}

/// Whether `player` may place a block at `p` (PLACE_BLOCKS).
pub fn may_place(claims: &[Claim], player: u128, p: Pos) -> bool {
    may(claims, player, p, Action::PlaceBlocks)
}

/// Whether `player` may break a block at `p` (BREAK_BLOCKS).
pub fn may_break(claims: &[Claim], player: u128, p: Pos) -> bool {
    may(claims, player, p, Action::BreakBlocks)
}

/// What placing a town hall at `p` does for `player`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Founding {
    /// A new colony.
    New,
    /// The player's colony there (index) gets its town hall: one founded by command, or one whose hall
    /// was broken.
    Hall(usize),
}

/// Whether `player` may place a town hall at `p`, and what it does.
pub fn founding(claims: &[Claim], player: u128, p: Pos, rules: &Rules) -> Result<Founding, Line> {
    if let Some(i) = claimed_by(claims, p) {
        let c = &claims[i];
        if c.owner != player {
            return Err(line!("error.foundry_settlements.claimed", "this land belongs to %s", c.name.clone()));
        }
        if let Some(h) = c.hall {
            return Err(line!("error.foundry_settlements.has_hall", "%s has its town hall at %s", c.name.clone(), format!("{} {} {}", h[0], h[1], h[2])));
        }
        return Ok(Founding::Hall(i));
    }
    // B3-colony-distance: distance, claim range and the colonies-per-player cap.
    super::colony_distance::check(claims, player, p, rules)?;
    Ok(Founding::New)
}

#[cfg(test)]
mod own_colony_tests {
    use super::super::permissions::Rank;
    use super::*;

    #[test]
    fn the_key_finds_only_a_colony_the_player_stands_in_and_belongs_to() {
        let (owner, friend, stranger) = (1, 2, 3);
        let mut first = Camp::new(owner, "Dawn", [0, 64, 0]);
        first.claim_radius = 2;
        first.permissions.set_rank(friend, Rank::Friend);
        let mut second = Camp::new(stranger, "Dusk", [800, 64, 0]);
        second.claim_radius = 2;
        second.hall = Some([1600, 64, 0]);
        let mut camps = [first, second];
        assert_eq!(own_colony_at(&camps, owner, [0, 64, 0]), Some(0));
        assert_eq!(own_colony_at(&camps, friend, [47, -10, -32]), Some(0));
        assert_eq!(own_colony_at(&camps, owner, [48, 64, 0]), None);
        assert_eq!(own_colony_at(&camps, stranger, [0, 64, 0]), None);
        assert_eq!(own_colony_at(&camps, stranger, [800, 64, 0]), None);
        assert_eq!(own_colony_at(&camps, stranger, [1600, 64, 0]), Some(1));
        camps[0].fully_abandoned = true;
        assert_eq!(own_colony_at(&camps, owner, [0, 64, 0]), None);
    }
}
