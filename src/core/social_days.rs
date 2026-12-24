use super::ColonistId;
use super::camp::Camp;
use super::events::{FestivalEffect, FestivalKind};
use super::kinship::TieKind;
use super::thoughts::DAY;
use crate::line;
use serde::{Deserialize, Serialize};

pub const YEAR: u64 = super::traders::YEAR_DAYS;
pub const MARRY_AFTER: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Couple {
    pub a: ColonistId,
    pub b: ColonistId,
    pub since: u64,
    #[serde(default)]
    pub married: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialDays {
    #[serde(default)]
    pub day: u64,
    #[serde(default)]
    pub couples: Vec<Couple>,
}

impl SocialDays {
    pub fn married(&self, a: ColonistId, b: ColonistId) -> bool {
        self.couples
            .iter()
            .any(|c| c.married && ((c.a == a && c.b == b) || (c.a == b && c.b == a)))
    }
}

/// The day of the year a colonist saved without one is given.
fn birth_day_of(uuid: u128) -> u32 {
    (((uuid >> 64) as u64 ^ uuid as u64) % YEAR) as u32
}

/// Once a day: birthday letters, and the wedding of couples who have stayed together.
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
                .find(|c| c.id == id && c.prisoner.is_none())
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
            camp.social.couples.push(Couple {
                a,
                b,
                since: today,
                married: false,
            });
            continue;
        };
        let couple = &mut camp.social.couples[k];
        if !couple.married && today >= couple.since + MARRY_AFTER {
            couple.married = true;
            camp.trade.events.festivals.push(FestivalEffect { id: "wedding".into(), until: now + DAY / 4, kind: FestivalKind::Lights });
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.social_married",
                "%s and %s got married.",
                first,
                second
            ));
        }
    }
}
