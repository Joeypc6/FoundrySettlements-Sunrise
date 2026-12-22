//! EV32: faction politics. The world's factions ally, split, make peace with a colony or lose a leader.

use super::camp::Camp;
use super::diplomacy::Roster;
use super::factions::{DAY, FactionKind, NEUTRAL_AT, Status, Why};
use super::line::Line;
use super::recreation::roll;
use crate::line;

/// Days between two changes anywhere in the world, however many camps draw the event.
pub const WORLD_COOLDOWN_DAYS: u64 = 10;
/// Goodwill both partners gain or lose with every camp when an alliance forms or breaks.
pub const PACT_GOODWILL: f32 = 5.0;
/// Goodwill a new leadership adds or takes.
pub const LEADER_GOODWILL: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Alliance(u8, u8),
    Split(u8, u8),
    Thaw(u8),
    LeaderDies(u8),
}

pub fn ready(roster: &Roster, now: u64) -> bool {
    roster
        .politics_at
        .is_none_or(|at| now >= at.saturating_add(WORLD_COOLDOWN_DAYS * DAY))
}

/// The changes that could happen now, grouped by kind so that the many pairs don't crowd out the rest.
fn candidates(roster: &Roster, camps: &[Camp]) -> Vec<Vec<Change>> {
    let open: Vec<u8> = FactionKind::ALL
        .into_iter()
        .filter(|k| !k.locked())
        .map(FactionKind::slot)
        .collect();
    let pairs = |status: Status, make: fn(u8, u8) -> Change| -> Vec<Change> {
        open.iter()
            .flat_map(|&a| open.iter().filter(move |&&b| a < b).map(move |&b| (a, b)))
            .filter(|&(a, b)| roster.relation(a, b) == status)
            .map(|(a, b)| make(a, b))
            .collect()
    };
    let hostile = |id: u8| {
        camps.iter().any(|c| {
            c.factions
                .get(id)
                .is_some_and(|f| f.status == Status::Hostile)
        })
    };
    let thaw = open
        .iter()
        .copied()
        .filter(|&id| hostile(id))
        .map(Change::Thaw)
        .collect();
    let death = open
        .iter()
        .copied()
        .filter(|&id| roster.get(id).is_some_and(|r| r.leader_dead_at.is_none()))
        .map(Change::LeaderDies)
        .collect();
    let mut groups = vec![
        pairs(Status::Neutral, Change::Alliance),
        pairs(Status::Ally, Change::Split),
        thaw,
        death,
    ];
    groups.retain(|g| !g.is_empty());
    groups
}

/// Makes one change to the world and gives every camp its letter and goodwill effect.
pub fn apply(roster: &mut Roster, camps: &mut [Camp], seed: u64, now: u64) -> Option<Change> {
    if !ready(roster, now) {
        return None;
    }
    let groups = candidates(roster, camps);
    let group = groups.get((roll(seed) % groups.len().max(1) as u64) as usize)?;
    let change = group[(roll(seed ^ 0x9017) % group.len() as u64) as usize];
    let name = |id: u8| roster.get(id).map(|r| r.name.clone()).unwrap_or_default();
    let (letter, moved): (Line, Vec<(u8, f32)>) = match change {
        Change::Alliance(a, b) => (
            line!(
                "message.foundry_settlements.politics_alliance",
                "%s and %s have formed an alliance.",
                name(a),
                name(b)
            ),
            vec![(a, PACT_GOODWILL), (b, PACT_GOODWILL)],
        ),
        Change::Split(a, b) => (
            line!(
                "message.foundry_settlements.politics_split",
                "The alliance between %s and %s has broken.",
                name(a),
                name(b)
            ),
            vec![(a, -PACT_GOODWILL), (b, -PACT_GOODWILL)],
        ),
        Change::Thaw(id) => (
            line!(
                "message.foundry_settlements.politics_thaw",
                "%s offer peace and are no longer hostile.",
                name(id)
            ),
            Vec::new(),
        ),
        Change::LeaderDies(id) => {
            let delta = if roll(seed ^ 0x1EAD) & 1 == 0 {
                LEADER_GOODWILL
            } else {
                -LEADER_GOODWILL
            };
            let leader = roster.get(id).map(|r| r.leader.clone()).unwrap_or_default();
            (
                line!(
                    "message.foundry_settlements.politics_leader_died",
                    "%s, leader of %s, has died. A successor will be chosen.",
                    leader,
                    name(id)
                ),
                vec![(id, delta)],
            )
        }
    };
    match change {
        Change::Alliance(a, b) => roster.set_relation(a, b, Status::Ally),
        Change::Split(a, b) => roster.set_relation(a, b, Status::Neutral),
        Change::LeaderDies(id) => {
            roster.leader_killed(id, now);
        }
        Change::Thaw(_) => {}
    }
    roster.politics_at = Some(now);
    for camp in camps {
        if let Change::Thaw(id) = change {
            let Some(goodwill) = camp
                .factions
                .get(id)
                .filter(|f| f.status == Status::Hostile)
                .map(|f| f.goodwill)
            else {
                continue;
            };
            camp.factions
                .change_goodwill(id, NEUTRAL_AT - goodwill, Why::Event, now);
        }
        for &(id, delta) in &moved {
            camp.factions.change_goodwill(id, delta, Why::Event, now);
        }
        camp.rt.jail.notes.push(letter.clone());
    }
    Some(change)
}

#[cfg(test)]
#[path = "tests/faction_politics_tests.rs"]
mod faction_politics_tests;
