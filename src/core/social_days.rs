use super::camp::Camp;
use super::kinship::TieKind;
use super::social_events::{Brawl, ENGAGED, Funeral, Gathering, PROPOSAL_REFUSED};
use super::thoughts::DAY;
use super::{ColonistId, captivity};
use crate::line;
use serde::{Deserialize, Serialize};

pub const YEAR: u64 = super::traders::YEAR_DAYS;
/// Days a couple is together before one of them proposes, and the opinion that takes.
pub const COURT_DAYS: u64 = 3;
pub const PROPOSE_OPINION: i32 = 50;
/// Daily chance of a proposal, in percent.
const PROPOSE_PERCENT: u64 = 35;
/// After a refusal nobody asks again for this long.
pub const ASK_AGAIN: u64 = 3 * DAY;
const PURPOSE_PROPOSE: u64 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Couple {
    pub a: ColonistId,
    pub b: ColonistId,
    /// The day they became a couple; the other times are ticks.
    pub since: u64,
    #[serde(default)]
    pub married: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engaged: Option<u64>,
    #[serde(default)]
    pub ask_after: u64,
    #[serde(default)]
    pub next_tender: u64,
}

impl Couple {
    pub fn new(a: ColonistId, b: ColonistId, since: u64) -> Couple {
        Couple { a, b, since, married: false, engaged: None, ask_after: 0, next_tender: 0 }
    }

    fn is(&self, a: ColonistId, b: ColonistId) -> bool {
        (self.a == a && self.b == b) || (self.a == b && self.b == a)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialDays {
    #[serde(default)]
    pub day: u64,
    #[serde(default)]
    pub couples: Vec<Couple>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gathering: Option<Gathering>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub funerals: Vec<Funeral>,
    #[serde(default)]
    pub next_ceremony: u64,
    #[serde(default)]
    pub next_party: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brawl: Option<Brawl>,
    #[serde(default)]
    pub next_brawl: u64,
}

impl SocialDays {
    pub fn married(&self, a: ColonistId, b: ColonistId) -> bool {
        self.couples.iter().any(|c| c.married && c.is(a, b))
    }

    pub fn engaged(&self, a: ColonistId, b: ColonistId) -> bool {
        self.couples.iter().any(|c| c.engaged.is_some() && c.is(a, b))
    }

    pub fn couple_mut(&mut self, a: ColonistId, b: ColonistId) -> Option<&mut Couple> {
        self.couples.iter_mut().find(|c| c.is(a, b))
    }
}

/// The day of the year a colonist saved without one is given.
fn birth_day_of(uuid: u128) -> u32 {
    (((uuid >> 64) as u64 ^ uuid as u64) % YEAR) as u32
}

/// The chance in percent that someone with this opinion says yes.
pub fn yes_percent(opinion: i32) -> u64 {
    (opinion * 6 / 5).clamp(10, 95) as u64
}

/// Once a day: birthday letters, and the proposals of couples who have stayed together.
pub fn pass(camp: &mut Camp, now: u64) {
    let today = now / DAY;
    if today <= camp.social.day {
        return;
    }
    camp.social.day = today;

    for c in camp.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
        let born = *c.birth_day.get_or_insert_with(|| birth_day_of(c.uuid));
        if u64::from(born) == today % YEAR && now >= c.joined + DAY {
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.social_birthday",
                "It is %s's birthday.",
                c.name.clone()
            ));
        }
    }

    let lovers: Vec<(ColonistId, ColonistId)> = camp
        .kin
        .iter()
        .filter(|t| t.kind == TieKind::Lover)
        .map(|t| (t.a, t.b))
        .collect();
    camp.social.couples.retain(|c| lovers.contains(&(c.a, c.b)));
    for (a, b) in lovers {
        let here = |id: ColonistId| {
            camp.colonists
                .iter()
                .find(|c| c.id == id && c.prisoner.is_none() && !c.on_caravan())
                .map(|c| c.name.clone())
        };
        let (Some(first), Some(second)) = (here(a), here(b)) else {
            continue;
        };
        let Some(k) = camp
            .social
            .couples
            .iter()
            .position(|c| c.a == a && c.b == b)
        else {
            camp.social.couples.push(Couple::new(a, b, today));
            continue;
        };
        let couple = camp.social.couples[k];
        if couple.married || couple.engaged.is_some() || today < couple.since + COURT_DAYS || now < couple.ask_after {
            continue;
        }
        let opinion = |of: ColonistId, about: ColonistId| camp.index(of).map_or(0, |i| camp.colonists[i].bonds.colonist(about.0));
        // The keener of the two asks.
        let ((asks, name), (asked, other)) = if opinion(a, b) >= opinion(b, a) { ((a, first), (b, second)) } else { ((b, second), (a, first)) };
        if opinion(asks, asked) < PROPOSE_OPINION {
            continue;
        }
        let yes = yes_percent(opinion(asked, asks));
        let mut rng = captivity::roll(0, camp.seed(), a.0, u64::from(b.0), PURPOSE_PROPOSE, today as u32);
        if rng.next_u64() % 100 >= PROPOSE_PERCENT {
            continue;
        }
        if rng.next_u64() % 100 < yes {
            camp.social.couples[k].engaged = Some(now);
            camp.feel(asks, &ENGAGED, Some(asked), now);
            camp.feel(asked, &ENGAGED, Some(asks), now);
            camp.rt.jail.notes.push(line!("message.foundry_settlements.social_engaged", "%s and %s are engaged.", name, other));
            if camp.rt.wedding_spots.is_empty() {
                camp.rt.jail.notes.push(line!(
                    "message.foundry_settlements.social_wedding_where",
                    "Place a wedding spot within 16 blocks horizontally and 4 vertically of the settlement's center to choose where they marry; without one they do it where people meet."
                ));
            }
        } else {
            camp.social.couples[k].ask_after = now + ASK_AGAIN;
            camp.feel(asks, &PROPOSAL_REFUSED, Some(asked), now);
            camp.rt.jail.notes.push(line!("message.foundry_settlements.social_refused", "%s proposed to %s and was turned down.", name, other));
        }
    }
}
