//! #451: a faction's invitation to peace talks; a negotiator travels there and their Social skill decides.

use super::camp::Camp;
use super::caravan::{CaravanDraft, Purpose};
use super::factions::{Status, Why};
use super::kidnap::faction_title;
use super::recreation::roll;
use super::traders::DAY;
use super::{ColonistId, Line, Work};
use crate::line;
use serde::{Deserialize, Serialize};

pub const ANSWER_DAYS: u64 = 15;
/// Blocks from the colony to the meeting place.
const MEETING_DISTANCE: i32 = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    pub faction: u8,
    pub until: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Disaster,
    Failure,
    Stalemate,
    Success,
    Triumph,
}

impl Outcome {
    /// `rolled` is 0..100; each Social level adds 5 points.
    pub fn of(level: u32, rolled: u32) -> Outcome {
        match rolled as i64 + 5 * i64::from(level) - 25 {
            i64::MIN..=14 => Outcome::Disaster,
            15..=34 => Outcome::Failure,
            35..=64 => Outcome::Stalemate,
            65..=94 => Outcome::Success,
            _ => Outcome::Triumph,
        }
    }

    pub fn goodwill(self) -> f32 {
        match self {
            Outcome::Disaster => -25.0,
            Outcome::Failure => -10.0,
            Outcome::Stalemate => 0.0,
            Outcome::Success => 20.0,
            Outcome::Triumph => 35.0,
        }
    }

    fn note(self, who: String, faction: Line) -> Line {
        match self {
            Outcome::Disaster => line!(
                "message.foundry_settlements.peace_disaster",
                "%s's peace talks with %s were a disaster.",
                who,
                faction
            ),
            Outcome::Failure => line!(
                "message.foundry_settlements.peace_failure",
                "%s's peace talks with %s failed.",
                who,
                faction
            ),
            Outcome::Stalemate => line!(
                "message.foundry_settlements.peace_stalemate",
                "%s's peace talks with %s changed nothing.",
                who,
                faction
            ),
            Outcome::Success => line!(
                "message.foundry_settlements.peace_success",
                "%s's peace talks with %s went well.",
                who,
                faction
            ),
            Outcome::Triumph => line!(
                "message.foundry_settlements.peace_triumph",
                "%s's peace talks with %s were a triumph.",
                who,
                faction
            ),
        }
    }
}

pub(super) fn candidates(camp: &Camp) -> Vec<u8> {
    camp.factions
        .list
        .iter()
        .filter(|f| !f.locked() && f.status != Status::Ally)
        .map(|f| f.id)
        .collect()
}

pub(super) fn under_way(camp: &Camp) -> bool {
    camp.active_caravans()
        .any(|c| matches!(c.purpose, Purpose::PeaceTalks { .. }))
}

pub fn can_invite(camp: &Camp) -> bool {
    camp.trade.events.peace_talks.is_none() && !under_way(camp) && !candidates(camp).is_empty()
}

pub(crate) fn invite(camp: &mut Camp, now: u64, seed: u64) -> bool {
    if !can_invite(camp) {
        return false;
    }
    let ids = candidates(camp);
    let faction = ids[(roll(seed) % ids.len() as u64) as usize];
    camp.trade.events.peace_talks = Some(Invitation {
        faction,
        until: now.saturating_add(ANSWER_DAYS * DAY),
    });
    let title = faction_title(camp, faction);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.peace_invite",
        "%s invite a negotiator to peace talks within %s days (town hall, Events tab).",
        title,
        ANSWER_DAYS
    ));
    true
}

pub(crate) fn expire(camp: &mut Camp, now: u64) {
    let Some(invitation) = camp.trade.events.peace_talks else {
        return;
    };
    if now >= invitation.until {
        camp.trade.events.peace_talks = None;
        let title = faction_title(camp, invitation.faction);
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.peace_expired",
            "The invitation to peace talks from %s has lapsed.",
            title
        ));
    }
}

/// Sends `id` to the open talks; the invitation stays open when they cannot go.
pub fn send(camp: &mut Camp, id: ColonistId, now: u64) -> Result<(), Line> {
    let Some(invitation) = camp.trade.events.peace_talks.filter(|i| now < i.until) else {
        return Err(line!(
            "error.foundry_settlements.peace_none",
            "There is no open invitation to peace talks."
        ));
    };
    let mut destination = camp.center;
    destination[0] = destination[0].saturating_add(MEETING_DISTANCE);
    let draft = CaravanDraft {
        purpose: Purpose::PeaceTalks {
            faction: invitation.faction,
        },
        destination,
        members: vec![id],
        ..CaravanDraft::default()
    };
    let caravan = camp.form_caravan(None, draft, now).map_err(|e| e.line())?;
    camp.depart_caravan(caravan, None, now)
        .map_err(|e| e.line())?;
    camp.trade.events.peace_talks = None;
    Ok(())
}

pub(crate) fn conclude(camp: &mut Camp, i: usize, faction: u8, seed: u64, now: u64) -> Outcome {
    let c = &camp.colonists[i];
    let outcome = Outcome::of(c.skill(Work::Warden), (roll(seed) % 100) as u32);
    let who = c.name.clone();
    if outcome.goodwill() != 0.0 {
        camp.factions
            .change_goodwill(faction, outcome.goodwill(), Why::Event, now);
    }
    let title = faction_title(camp, faction);
    camp.rt.jail.notes.push(outcome.note(who, title));
    super::quests::talks_ended(camp, faction, outcome, now);
    outcome
}
