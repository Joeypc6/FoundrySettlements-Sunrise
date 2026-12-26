//! INSP (#872, #873): inspirations, the good side of mood.
//!
//! A colonist in high mood is inspired now and then: for two to three Minecraft days, or until the one thing it is
//! good for is done. The roll and the expiry run in the settlement's staggered social pass, so a settlement whose
//! time stands still rolls nothing, and [`super::timing`] moves the end along with its other deadlines.

use super::camp::{Camp, Colonist, SOCIAL_EVERY};
use super::event_log::{self, Entry, Letter, LetterArg, Outcome};
use super::event_registry::LetterKind;
use super::hand_use::{MIN_HAND_EFFICIENCY, Requirement, working_hands};
use super::mind::unit;
use super::passions::Passion;
use super::people::Trait;
use super::recreation::roll;
use super::timing::{INSPIRATION, MC_DAY, MC_HOUR};
use super::{Line, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// The mood from which a colonist may be inspired, and the one from which it is most often.
pub const HIGH_MOOD: i32 = 40;
pub const TOP_MOOD: i32 = 90;
/// Mean waking days between two inspirations at [`HIGH_MOOD`] and at [`TOP_MOOD`].
const RARE_DAYS: f32 = 12.0;
const OFTEN_DAYS: f32 = 3.0;
/// The level a craft needs before it can be inspired.
pub const MIN_LEVEL: u32 = 3;

/// Quality steps an inspired piece gains.
pub const CREATIVITY_STEPS: usize = 2;
/// How much better an inspired deal is, both ways.
pub const TRADE_BONUS: f64 = 1.1;
/// What a frenzy multiplies: work speed, walking speed, or accuracy.
pub const FRENZY: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    InspiredCreativity,
    InspiredTrade,
    InspiredTaming,
    InspiredRecruitment,
    WorkFrenzy,
    GoFrenzy,
    ShootFrenzy,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::InspiredCreativity,
        Kind::InspiredTrade,
        Kind::InspiredTaming,
        Kind::InspiredRecruitment,
        Kind::WorkFrenzy,
        Kind::GoFrenzy,
        Kind::ShootFrenzy,
    ];

    /// The word the debug command uses.
    pub fn word(self) -> &'static str {
        match self {
            Kind::InspiredCreativity => "creativity",
            Kind::InspiredTrade => "trade",
            Kind::InspiredTaming => "taming",
            Kind::InspiredRecruitment => "recruitment",
            Kind::WorkFrenzy => "work",
            Kind::GoFrenzy => "go",
            Kind::ShootFrenzy => "shoot",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word().eq_ignore_ascii_case(s))
    }

    pub fn line(self) -> Line {
        match self {
            Kind::InspiredCreativity => line!("inspiration.foundry_settlements.creativity", "inspired creativity"),
            Kind::InspiredTrade => line!("inspiration.foundry_settlements.trade", "inspired trade"),
            Kind::InspiredTaming => line!("inspiration.foundry_settlements.taming", "inspired taming"),
            Kind::InspiredRecruitment => line!("inspiration.foundry_settlements.recruitment", "inspired recruitment"),
            Kind::WorkFrenzy => line!("inspiration.foundry_settlements.work", "work frenzy"),
            Kind::GoFrenzy => line!("inspiration.foundry_settlements.go", "go frenzy"),
            Kind::ShootFrenzy => line!("inspiration.foundry_settlements.shoot", "shoot frenzy"),
        }
    }

    pub fn desc_line(self) -> Line {
        match self {
            Kind::InspiredCreativity => line!("inspiration.foundry_settlements.creativity_desc", "The next garment or sculpture they make is two quality levels better."),
            Kind::InspiredTrade => line!("inspiration.foundry_settlements.trade_desc", "The next trade deal gets prices a tenth better."),
            Kind::InspiredTaming => line!("inspiration.foundry_settlements.taming_desc", "Their next attempt to tame succeeds for certain."),
            Kind::InspiredRecruitment => line!("inspiration.foundry_settlements.recruitment_desc", "The next prisoner to be recruited that they talk to joins at once."),
            Kind::WorkFrenzy => line!("inspiration.foundry_settlements.work_desc", "Works half again as fast."),
            Kind::GoFrenzy => line!("inspiration.foundry_settlements.go_desc", "Moves half again as fast."),
            Kind::ShootFrenzy => line!("inspiration.foundry_settlements.shoot_desc", "Shoots half again as accurately."),
        }
    }

    /// The crafts it is about; none for the kinds open to anyone.
    fn works(self) -> &'static [Work] {
        match self {
            Kind::InspiredCreativity => &[Work::Art, Work::Tailor],
            Kind::InspiredTaming => &[Work::Ranch],
            Kind::InspiredRecruitment => &[Work::Warden],
            Kind::ShootFrenzy => &[Work::Guard, Work::Hunt],
            Kind::InspiredTrade | Kind::WorkFrenzy | Kind::GoFrenzy => &[],
        }
    }
}

/// What a colonist is inspired to, saved with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inspiration {
    pub kind: Kind,
    pub until: u64,
}

impl Inspiration {
    pub fn hours_left(&self, now: u64) -> u64 {
        self.until.saturating_sub(now).div_ceil(MC_HOUR)
    }
}

fn takes(c: &Colonist, work: Work) -> bool {
    c.hired == Some(work) || c.priorities.get(work).is_some()
}

/// How likely `c` is to get `kind` beside the others; 0 when it could make nothing of it.
pub fn weight(c: &Colonist, kind: Kind, now: u64) -> u64 {
    if c.prisoner.is_some() || c.leaving.is_some() || c.is_child(now) {
        return 0;
    }
    let able = match kind {
        Kind::InspiredTrade => c.level() >= MIN_LEVEL,
        Kind::WorkFrenzy => Work::ALL.into_iter().any(|w| takes(c, w)),
        Kind::GoFrenzy => c.capacities().move_speed() > 0.0,
        Kind::ShootFrenzy => !c.has(Trait::Brawler) && working_hands(&c.body, MIN_HAND_EFFICIENCY).supports(Requirement::TwoHanded),
        Kind::InspiredCreativity | Kind::InspiredTaming | Kind::InspiredRecruitment => true,
    };
    if !able {
        return 0;
    }
    let least = if kind == Kind::ShootFrenzy { 0 } else { MIN_LEVEL };
    let by_craft = kind.works().iter().filter(|w| takes(c, **w) && c.skill(**w) >= least);
    let best = by_craft.map(|w| match c.passions.get(*w) {
        Passion::None => 2,
        Passion::Interested => 5,
        Passion::Burning => 10,
    });
    if kind.works().is_empty() { 2 } else { best.max().unwrap_or(0) }
}

/// The inspiration `seed` picks for `c`, among those it can use.
pub fn pick(c: &Colonist, now: u64, seed: u64) -> Option<Kind> {
    let weights = Kind::ALL.map(|k| weight(c, k, now));
    let total: u64 = weights.iter().sum();
    let mut at = roll(seed).checked_rem(total)?;
    Kind::ALL.into_iter().zip(weights).find_map(|(k, w)| {
        if at < w {
            return Some(k);
        }
        at -= w;
        None
    })
}

/// The mean number of waking days between two inspirations at `mood`; `None` below [`HIGH_MOOD`].
pub fn mean_days(mood: i32) -> Option<f32> {
    let share = (mood.min(TOP_MOOD) - HIGH_MOOD) as f32 / (TOP_MOOD - HIGH_MOOD) as f32;
    (mood >= HIGH_MOOD).then(|| RARE_DAYS + (OFTEN_DAYS - RARE_DAYS) * share)
}

/// The chance to be inspired within `ticks` at `mood`.
pub fn chance(mood: i32, ticks: u64) -> f32 {
    mean_days(mood).map_or(0.0, |days| 1.0 - (-(ticks as f32) / (days * MC_DAY as f32)).exp())
}

impl Colonist {
    pub fn inspired(&self, kind: Kind, now: u64) -> bool {
        self.inspiration.is_some_and(|x| x.kind == kind && now < x.until)
    }

    /// The multiplier of a frenzy of `kind` now.
    pub fn frenzy(&self, kind: Kind, now: u64) -> f32 {
        if self.inspired(kind, now) { FRENZY } else { 1.0 }
    }
}

impl Camp {
    /// Part of the social pass: ends what ran out and rolls for the colonists in high mood.
    pub(crate) fn inspiration_pass(&mut self, w: &dyn World, now: u64) {
        let camp_seed = self.seed();
        for i in 0..self.colonists.len() {
            let c = &mut self.colonists[i];
            if let Some(x) = c.inspiration {
                if c.prisoner.is_some() {
                    c.inspiration = None;
                } else if now >= x.until {
                    c.inspiration = None;
                    let name = c.name.clone();
                    self.rt.jail.notes.push(line!("message.foundry_settlements.inspiration_over", "%s is no longer inspired (%s).", name, x.kind.line()));
                }
                continue;
            }
            let odds = chance(c.mood, SOCIAL_EVERY);
            if odds <= 0.0 || c.asleep || c.sick || c.mind.active.is_some() || w.colonist_pos(c.id).is_none() {
                continue;
            }
            let seed = roll(camp_seed ^ now) ^ c.uuid as u64 ^ (c.uuid >> 64) as u64;
            if unit(seed) < odds
                && let Some(kind) = pick(c, now, seed.rotate_left(23))
            {
                self.inspire(i, kind, now);
            }
        }
    }

    /// Colonist `i` is inspired from now on, in place of what it was inspired to; false when it can't use `kind`.
    pub fn inspire(&mut self, i: usize, kind: Kind, now: u64) -> bool {
        let c = &mut self.colonists[i];
        if weight(c, kind, now) == 0 {
            return false;
        }
        c.inspiration = Some(Inspiration { kind, until: now + INSPIRATION.at(roll(now ^ c.uuid as u64)) });
        let name = c.name.clone();
        let letter = Letter {
            key: "message.foundry_settlements.inspiration_set".to_owned(),
            fallback: format!("{name} is inspired ({}).", kind.line()),
            args: vec![LetterArg::Text(name.clone()), LetterArg::Key(kind.line().key.to_owned())],
        };
        self.rt.jail.notes.push(line!("message.foundry_settlements.inspiration_start", "%s is inspired: %s. %s", name, kind.line(), kind.desc_line()));
        let entry = Entry { id: "foundry_settlements:inspiration".to_owned(), at: now, kind: LetterKind::Good, letter: Some(letter), outcome: Outcome::Done };
        event_log::record(&mut self.trade.events.log, entry);
        true
    }

    /// Colonist `i` did what it was inspired to.
    pub(crate) fn spend_inspiration(&mut self, i: usize) {
        let c = &mut self.colonists[i];
        let Some(x) = c.inspiration.take() else { return };
        let name = c.name.clone();
        self.rt.jail.notes.push(line!("message.foundry_settlements.inspiration_used", "%s made the most of the moment: %s.", name, x.kind.line()));
    }

    /// The colonist at home whose inspired trade the next deal uses.
    pub(crate) fn inspired_trader(&self) -> Option<usize> {
        let now = self.rt.last_tick.unwrap_or(0);
        (0..self.colonists.len()).find(|&i| {
            let c = &self.colonists[i];
            c.inspired(Kind::InspiredTrade, now) && c.prisoner.is_none() && !c.sick && c.mind.active.is_none() && !self.colonist_away_on_caravan(i) && !self.colonist_away_on_pvp(i)
        })
    }
}
