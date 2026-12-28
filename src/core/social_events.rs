//! SOCIAL (#906, #907): weddings, parties and funerals people walk to, affairs, and fights between rivals.
//!
//! One gathering and one fight at a time per settlement, both saved. The settlement's social pass starts and ends
//! them; between passes the guests hold an [`Activity::Gathering`] task and the fighters are driven by
//! [`Camp::brawl_step`]. Every saved tick here waits with the settlement in [`super::timing`].

use super::camp::{Camp, STARVING, TaskKind, block_of, idle};
use super::death_thoughts::{COLONIST_DIED, MY_FAMILY_DIED, MY_FRIEND_DIED, MY_LOVER_DIED, WITNESSED_ALLY_DEATH, WITNESSED_FAMILY_DEATH};
use super::event_log::{self, Entry, Letter, LetterArg, Outcome};
use super::event_registry::LetterKind;
use super::events::{FestivalEffect, FestivalKind};
use super::jobs::{Action, JobKey};
use super::kinship::{self, TieKind};
use super::mind::unit;
use super::people::{CauseKind, Standing, Trait, standing};
use super::recreation::{Activity, FULL, GAIN_PER_TICK, PlayOption, centre, ring, roll, standable};
use super::schedule::{HourKind, hour_of};
use super::social_days::Couple;
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::timing::Span;
use super::{ColonistId, Line, Pos, Vec3, World, captivity, dist2, manhattan, traits};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const WEDDING_SPOT: &str = "foundry_settlements:wedding_spot";

/// An engaged couple prepares this long, and waits this long for a wedding spot before it marries without one.
pub const WEDDING_AFTER: u64 = DAY;
pub const NO_SPOT_AFTER: u64 = 3 * DAY;
/// How long guests have to walk over.
pub const GATHER_FOR: u64 = 1_200;
pub const WEDDING_LASTS: u64 = 1_800;
pub const PARTY_LASTS: u64 = 2_400;
pub const FUNERAL_LASTS: u64 = 1_200;
/// A wedding or funeral that could not be held is tried again after this.
pub const PUT_OFF: u64 = DAY / 4;
/// A funeral nobody could hold by then does not take place.
pub const FUNERAL_LAPSES: u64 = 2 * DAY;
const MAX_FUNERALS: usize = 8;
pub const PARTY_GAP: Span = Span::days(30, 60);
/// A called party must leave the last one at least this far behind: the wait may have at most this left.
pub const PARTY_CALL: u64 = 2 * DAY;
pub const PARTY_MIN: usize = 3;
/// A guest who never arrives is sent this often.
const ASKS: u8 = 3;
/// Guests this near the middle are there (squared).
const THERE2: f64 = 64.0;

const WEDDING_HOURS: std::ops::RangeInclusive<usize> = 8..=18;
const PARTY_HOURS: std::ops::RangeInclusive<usize> = 12..=21;
const FUNERAL_HOURS: std::ops::RangeInclusive<usize> = 7..=19;

pub const TENDER_GAP: Span = Span::days(10, 20);

/// Below this opinion of the partner a colonist may look elsewhere, with this daily chance in percent.
pub const COOLED: i32 = 20;
const AFFAIR_PERCENT: u64 = 8;
pub const AFFAIR_OPINION: i32 = -60;
const PURPOSE_AFFAIR: u64 = 15;

/// Rivals this near each other (squared) may come to blows.
const BRAWL_NEAR2: f64 = 36.0;
/// The chance per social pass at the first rival score; twice that at the lowest.
const BRAWL_CHANCE: f32 = 0.006;
pub const BRAWL_LASTS: u64 = 600;
pub const BRAWL_GAP: Span = Span::days(10, 20);
const BRAWL_REACH2: f64 = 6.25;
const SWING_EVERY: u64 = 30;
const PUNCH: f32 = 1.0;
/// Health a fighter needs to start, and the one at which it gives up.
pub const FIT: f32 = 0.8;
pub const YIELDS: f32 = 0.6;
/// One who runs is let go at this distance (squared).
const AWAY2: f64 = 196.0;
const THREAT_NEAR2: f64 = 256.0;
pub const AIR_CLEARED: i32 = 30;
pub const BAD_BLOOD: i32 = -10;

const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, days: u64, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span: days * DAY, stack_limit: 1, stack_mult: DEFAULT_MULT, nullified_by }
}

pub const ENGAGED: ThoughtDef = def("engaged", "thought.foundry_settlements.engaged", "Engaged to be married", 5, 5, &[]);
pub const PROPOSAL_REFUSED: ThoughtDef = def("proposal_refused", "thought.foundry_settlements.proposal_refused", "My proposal was turned down", -6, 4, &[]);
pub const JUST_MARRIED: ThoughtDef = def("just_married", "thought.foundry_settlements.just_married", "Just married", 12, 8, &[]);
pub const WEDDING_GUEST: ThoughtDef = def("wedding_guest", "thought.foundry_settlements.wedding_guest", "Danced at a wedding", 4, 4, &[]);
pub const PARTY_GUEST: ThoughtDef = def("party_guest", "thought.foundry_settlements.party_guest", "Had fun at a party", 4, 4, &[]);
pub const FAREWELL: ThoughtDef = def("farewell", "thought.foundry_settlements.farewell", "Said a proper farewell", 3, 4, &[Trait::Psychopath]);
pub const TENDER_NIGHT: ThoughtDef = def("tender_night", "thought.foundry_settlements.tender_night", "A tender night together", 5, 2, &[]);
pub const BETRAYED: ThoughtDef = def("betrayed", "thought.foundry_settlements.betrayed", "Betrayed by my partner", -10, 8, &[]);
pub const DIVORCED: ThoughtDef = def("divorced", "thought.foundry_settlements.divorced", "Divorced", -12, 12, &[]);
pub const WON_BRAWL: ThoughtDef = def("won_brawl", "thought.foundry_settlements.won_brawl", "Settled a score", 3, 2, &[]);
pub const LOST_BRAWL: ThoughtDef = def("lost_brawl", "thought.foundry_settlements.lost_brawl", "Beaten in a fight", -4, 2, &[]);

/// The thoughts a funeral eases for those who came.
const GRIEF: [&str; 6] = [COLONIST_DIED.key, WITNESSED_ALLY_DEATH.key, WITNESSED_FAMILY_DEATH.key, MY_FRIEND_DIED.key, MY_LOVER_DIED.key, MY_FAMILY_DIED.key];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatherKind {
    Wedding { a: ColonistId, b: ColonistId },
    Party,
    Funeral { name: String, person: u32, grave: Pos },
}

impl GatherKind {
    fn lasts(&self) -> u64 {
        match self {
            GatherKind::Wedding { .. } => WEDDING_LASTS,
            GatherKind::Party => PARTY_LASTS,
            GatherKind::Funeral { .. } => FUNERAL_LASTS,
        }
    }

    fn weds(&self, id: ColonistId) -> bool {
        matches!(self, GatherKind::Wedding { a, b } if *a == id || *b == id)
    }

    fn label(&self) -> Line {
        match self {
            GatherKind::Wedding { .. } => line!("recreation.foundry_settlements.wedding", "At a wedding"),
            GatherKind::Party => line!("recreation.foundry_settlements.party", "At a party"),
            GatherKind::Funeral { .. } => line!("recreation.foundry_settlements.funeral", "At a funeral"),
        }
    }

    /// Whether those in `here` are enough to hold it.
    fn enough(&self, here: &[ColonistId]) -> bool {
        match self {
            GatherKind::Wedding { a, b } => here.contains(a) && here.contains(b),
            GatherKind::Party => here.len() >= PARTY_MIN,
            GatherKind::Funeral { .. } => !here.is_empty(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gathering {
    pub kind: GatherKind,
    pub at: Pos,
    /// Whether it is under way; until then guests are still walking over.
    pub began: bool,
    /// The end of the phase it is in.
    pub until: u64,
    /// Who was there while it was under way.
    #[serde(default)]
    pub came: Vec<ColonistId>,
    /// The couple's names, kept in case one dies or leaves before the end.
    #[serde(default)]
    pub names: Option<[String; 2]>,
    #[serde(skip)]
    asked: BTreeMap<ColonistId, u8>,
}

/// A buried colonist nobody has said goodbye to yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Funeral {
    pub name: String,
    pub person: u32,
    pub grave: Pos,
    pub lapses: u64,
}

/// A fight `a` started with `b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brawl {
    pub a: ColonistId,
    pub b: ColonistId,
    pub until: u64,
    /// When each may hit next.
    pub swing: [u64; 2],
    /// `b` is incapable of violence and runs.
    pub flees: bool,
}

fn seed(now: u64, a: ColonistId, b: ColonistId, salt: u64) -> u64 {
    roll(now ^ (u64::from(a.0) << 40) ^ (u64::from(b.0) << 20) ^ salt)
}

impl Camp {
    pub(crate) fn social_events_pass(&mut self, w: &mut dyn World, now: u64) {
        self.gathering_pass(w, now);
        self.rivals_pass(w, now);
        self.tender_nights(now, 0);
    }

    fn person(&self, id: ColonistId) -> String {
        self.index(id).map_or_else(String::new, |i| self.colonists[i].name.clone())
    }

    pub(crate) fn feel(&mut self, id: ColonistId, def: &ThoughtDef, about: Option<ColonistId>, now: u64) {
        self.give_raw(id, def, def.raw, about.map(|a| a.0), now);
    }

    fn unsafe_now(&self) -> bool {
        self.raids.active.is_some() || self.rt.threats.iter().any(|t| !self.rt.reach.harmless.contains(&t.handle))
    }

    /// Whether colonist `i` can put down what it does for something social.
    fn at_liberty(&self, i: usize, w: &dyn World) -> bool {
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.leaving.is_some() || c.sick || c.asleep || c.order.is_some() || c.mind.active.is_some() || c.hunger < STARVING {
            return false;
        }
        if self.off_board(i) || self.rt.downed.contains(&c.id) || self.fight_holds(i) || w.colonist_pos(c.id).is_none() {
            return false;
        }
        let Some(task) = &c.task else { return true };
        match &task.kind {
            TaskKind::Loiter => true,
            TaskKind::Recreate { .. } => !task.stages.iter().any(|s| matches!(s.action, Action::Feed { .. })),
            TaskKind::Job(key) => !self.emergency_job(i, key) && !matches!(key, JobKey::Operate { .. } | JobKey::Defend { .. }),
            _ => false,
        }
    }

    fn gathers(&self, i: usize) -> bool {
        matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { activity: Activity::Gathering, .. }))
    }

    /// Whether colonist `i` is at, or on the way to, a gathering, which neither its plan nor its bedtime ends.
    pub(crate) fn gathering_holds(&self, i: usize) -> bool {
        self.social.gathering.is_some() && self.gathers(i)
    }

    // ---- gatherings

    fn gathering_pass(&mut self, w: &mut dyn World, now: u64) {
        let Some(mut g) = self.social.gathering.take() else {
            self.plan_gathering(w, now);
            return;
        };
        if self.raids.active.is_some() || !self.still_on(&g.kind) {
            self.put_off(g, now);
            return;
        }
        self.invite(&mut g, w, now);
        let here: Vec<ColonistId> = (0..self.colonists.len())
            .filter(|&i| self.gathers(i))
            .map(|i| self.colonists[i].id)
            .filter(|&id| w.colonist_pos(id).is_some_and(|p| dist2(p, g.at) <= THERE2))
            .collect();
        let over = now >= g.until;
        if !g.began {
            let coming = (0..self.colonists.len()).filter(|&i| self.gathers(i)).count();
            if g.kind.enough(&here) && (over || here.len() == coming) {
                g.began = true;
                g.until = now + g.kind.lasts();
                self.announce(&g.kind);
            } else if over {
                self.put_off(g, now);
                return;
            }
        }
        if g.began {
            for id in &here {
                if !g.came.contains(id) {
                    g.came.push(*id);
                }
            }
            if over && now >= g.until {
                // Guests may leave early; a couple may not.
                let stayed = if matches!(g.kind, GatherKind::Wedding { .. }) { &here } else { &g.came };
                if g.kind.enough(stayed) {
                    self.conclude(g, now);
                } else {
                    self.put_off(g, now);
                }
                return;
            }
        }
        self.social.gathering = Some(g);
    }

    fn announce(&mut self, kind: &GatherKind) {
        let note = match kind {
            GatherKind::Wedding { a, b } => line!("message.foundry_settlements.social_wedding", "The wedding of %s and %s begins.", self.person(*a), self.person(*b)),
            GatherKind::Party => return,
            GatherKind::Funeral { name, .. } => line!("message.foundry_settlements.social_funeral", "The settlement gathers at the grave of %s.", name.clone()),
        };
        self.rt.jail.notes.push(note);
    }

    fn still_on(&self, kind: &GatherKind) -> bool {
        match kind {
            GatherKind::Wedding { a, b } => {
                let here = |id: ColonistId| self.index(id).is_some_and(|i| self.colonists[i].prisoner.is_none());
                here(*a) && here(*b) && kinship::lover_of(&self.kin, *a) == Some(*b) && !self.social.married(*a, *b)
            }
            GatherKind::Party => true,
            GatherKind::Funeral { grave, name, .. } => self.burials.iter().any(|b| b.grave == *grave && b.name == *name),
        }
    }

    /// Sends everyone who can come and is not on the way yet.
    fn invite(&mut self, g: &mut Gathering, w: &mut dyn World, now: u64) {
        // The couple picks its places first.
        let mut order: Vec<usize> = (0..self.colonists.len()).collect();
        order.sort_by_key(|&i| !g.kind.weds(self.colonists[i].id));
        for i in order {
            let id = self.colonists[i].id;
            let asked = g.asked.get(&id).copied().unwrap_or(0);
            let works = g.kind == GatherKind::Party && self.hour_kind(i, &*w) == HourKind::Work;
            let tired = !g.kind.weds(id) && self.bedtime(i, &*w);
            if asked >= ASKS || works || tired || self.gathers(i) || !self.at_liberty(i, &*w) {
                continue;
            }
            g.asked.insert(id, asked + 1);
            let taken: Vec<Pos> = self
                .colonists
                .iter()
                .filter_map(|o| match o.task.as_ref().map(|t| &t.kind) {
                    Some(TaskKind::Recreate { spot, .. }) => Some(*spot),
                    _ => None,
                })
                .collect();
            let from = if g.kind.weds(id) { 1 } else { 2 };
            let spot = (from..=5).flat_map(|r| ring(g.at, r)).flat_map(|p| [p, [p[0], p[1] + 1, p[2]], [p[0], p[1] - 1, p[2]]]).find(|p| !taken.contains(p) && standable(&*w, *p) && !super::infest::forbids(self, &self.colonists[i], *p));
            let Some(spot) = spot else { continue };
            let pick = PlayOption { activity: Activity::Gathering, venue: None, spot, more: Vec::new(), look: Some(centre(g.at)), patient: None, weight: 1 };
            if let Some(task) = self.start_clear_of_hives(i, pick, &*w, now) {
                self.abort(i);
                self.colonists[i].task = Some(task);
            }
        }
    }

    /// One tick of colonist `i` at the gathering; true once it is over.
    pub(crate) fn attend(&mut self, i: usize, w: &mut dyn World, now: u64) -> bool {
        let Some(g) = &self.social.gathering else {
            self.colonists[i].recreation.session = None;
            return true;
        };
        let (label, fun, at) = (g.kind.label(), !matches!(g.kind, GatherKind::Funeral { .. }), centre(g.at));
        let c = &mut self.colonists[i];
        if fun {
            c.recreation.level = (c.recreation.level + GAIN_PER_TICK).min(FULL);
        }
        if c.status != label {
            c.status = label;
        }
        if now % 40 == 0 {
            w.gesture(c.id, at, false);
        }
        false
    }

    fn dismiss(&mut self) {
        for i in 0..self.colonists.len() {
            if self.gathers(i) {
                self.colonists[i].recreation.session = None;
                self.abort(i);
                self.colonists[i].status = idle();
            }
        }
    }

    fn put_off(&mut self, g: Gathering, now: u64) {
        self.dismiss();
        match &g.kind {
            GatherKind::Party => self.social.next_party = now + DAY,
            GatherKind::Wedding { a, b } => {
                self.social.next_ceremony = now + PUT_OFF;
                if g.began {
                    let [first, second] = g.names.clone().unwrap_or_else(|| [self.person(*a), self.person(*b)]);
                    let note = line!("message.foundry_settlements.social_wedding_off", "The wedding of %s and %s was broken off.", first, second);
                    self.rt.jail.notes.push(note);
                }
            }
            GatherKind::Funeral { .. } => self.social.next_ceremony = now + PUT_OFF,
        }
    }

    /// It was held to the end: what everyone takes home from it.
    fn conclude(&mut self, g: Gathering, now: u64) {
        self.dismiss();
        match &g.kind {
            GatherKind::Wedding { a, b } => {
                self.marry(*a, *b, now);
                for &id in g.came.iter().filter(|&&id| !g.kind.weds(id)) {
                    self.feel(id, &WEDDING_GUEST, None, now);
                }
            }
            GatherKind::Party => {
                self.social.next_party = now + PARTY_GAP.at(roll(now ^ self.seed()));
                for &id in &g.came {
                    self.feel(id, &PARTY_GUEST, None, now);
                }
            }
            GatherKind::Funeral { name, person, grave } => {
                self.social.funerals.retain(|f| f.person != *person);
                if let Some(m) = self.memorials.iter_mut().find(|m| m.name == *name && m.buried == Some(*grave)) {
                    m.funeral = true;
                }
                for &id in &g.came {
                    self.ease_grief(id, *person);
                    self.feel(id, &FAREWELL, Some(ColonistId(*person)), now);
                }
            }
        }
        // Each gets closer to whoever stood next to them.
        for pair in g.came.windows(2) {
            self.bond(pair[0], pair[1], 3, CauseKind::Gathering, now);
        }
    }

    fn ease_grief(&mut self, id: ColonistId, dead: u32) {
        let Some(i) = self.index(id) else { return };
        for t in &mut self.colonists[i].thoughts.list {
            if t.source == Some(dead) && GRIEF.contains(&t.key.as_str()) {
                t.raw /= 2;
            }
        }
    }

    fn marry(&mut self, a: ColonistId, b: ColonistId, now: u64) {
        let Some(couple) = self.social.couple_mut(a, b) else { return };
        couple.married = true;
        couple.engaged = None;
        let (first, second) = (self.person(a), self.person(b));
        self.trade.events.festivals.push(FestivalEffect { id: "wedding".into(), until: now + DAY / 4, kind: FestivalKind::Lights });
        let note = line!("message.foundry_settlements.social_married", "%s and %s got married.", first.clone(), second.clone());
        let letter = Letter { key: note.key.to_string(), fallback: "%s and %s got married.".into(), args: vec![LetterArg::Text(first), LetterArg::Text(second)] };
        event_log::record(&mut self.trade.events.log, Entry { id: "wedding".into(), at: now, kind: LetterKind::Good, letter: Some(letter), outcome: Outcome::Done });
        self.rt.jail.notes.push(note);
        self.feel(a, &JUST_MARRIED, Some(b), now);
        self.feel(b, &JUST_MARRIED, Some(a), now);
    }

    fn plan_gathering(&mut self, w: &mut dyn World, now: u64) {
        if self.social.next_party == 0 {
            self.social.next_party = now + PARTY_GAP.at(roll(now ^ self.seed())) / 2;
        }
        let mut waiting = std::mem::take(&mut self.social.funerals);
        waiting.retain(|f| f.lapses > now && self.burials.iter().any(|b| b.grave == f.grave && b.name == f.name));
        self.social.funerals = waiting;
        if self.unsafe_now() {
            return;
        }
        let hour = hour_of(w.day_time());
        if now >= self.social.next_ceremony {
            if FUNERAL_HOURS.contains(&hour) && let Some(f) = self.social.funerals.first().cloned() {
                self.open(GatherKind::Funeral { name: f.name, person: f.person, grave: f.grave }, f.grave, w, now);
                return;
            }
            if WEDDING_HOURS.contains(&hour) {
                let spot = self.wedding_spot(&*w);
                let due = |c: &Couple| !c.married && c.engaged.is_some_and(|t| now >= t + if spot.is_some() { WEDDING_AFTER } else { NO_SPOT_AFTER });
                let couples: Vec<Couple> = self.social.couples.iter().copied().filter(due).collect();
                if couples.iter().any(|c| self.start_wedding(c.a, c.b, w, now)) {
                    return;
                }
            }
        }
        if now >= self.social.next_party && PARTY_HOURS.contains(&hour) {
            self.start_party(w, now);
        }
    }

    fn open(&mut self, kind: GatherKind, at: Pos, w: &mut dyn World, now: u64) {
        let names = match &kind {
            GatherKind::Wedding { a, b } => Some([self.person(*a), self.person(*b)]),
            _ => None,
        };
        let mut g = Gathering { kind, at, began: false, until: now + GATHER_FOR, came: Vec::new(), names, asked: BTreeMap::new() };
        self.invite(&mut g, w, now);
        self.social.gathering = Some(g);
    }

    fn wedding_spot(&self, w: &dyn World) -> Option<Pos> {
        let heart = self.hall.unwrap_or(self.center);
        self.rt.wedding_spots.iter().copied().filter(|&p| w.block(p).id() == Some(WEDDING_SPOT)).min_by_key(|&p| manhattan(p, heart))
    }

    /// Where people meet: a dining table or campfire, else the Tavern, the Town Hall or the middle.
    fn party_place(&self) -> Pos {
        let heart = self.hall.unwrap_or(self.center);
        let table = self.rt.party_spots.iter().copied().min_by_key(|&p| manhattan(p, heart));
        table.or_else(|| self.tavern_spot()).unwrap_or(heart)
    }

    fn start_wedding(&mut self, a: ColonistId, b: ColonistId, w: &mut dyn World, now: u64) -> bool {
        let kind = GatherKind::Wedding { a, b };
        let (Some(ia), Some(ib)) = (self.index(a), self.index(b)) else { return false };
        if !self.still_on(&kind) {
            return false;
        }
        // Two who keep opposite hours are never both up: the one in bed gets up for it.
        let naps = |c: &super::camp::Colonist| c.asleep && !c.sick;
        for (i, other) in [(ia, ib), (ib, ia)] {
            if naps(&self.colonists[i]) && self.at_liberty(other, &*w) {
                let _ = w.sleep(self.colonists[i].id, None);
                self.colonists[i].asleep = false;
                self.abort(i);
                self.colonists[i].status = idle();
            }
        }
        if !self.at_liberty(ia, &*w) || !self.at_liberty(ib, &*w) {
            return false;
        }
        let at = self.wedding_spot(&*w).unwrap_or_else(|| self.party_place());
        self.open(kind, at, w, now);
        true
    }

    fn start_party(&mut self, w: &mut dyn World, now: u64) -> bool {
        let free: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| !self.colonists[i].is_child(now) && self.at_liberty(i, &*w) && self.hour_kind(i, &*w) != HourKind::Work && !self.bedtime(i, &*w))
            .collect();
        let cheerful: Vec<usize> = free.iter().copied().filter(|&i| self.colonists[i].mood >= 0).collect();
        if free.len() < PARTY_MIN || cheerful.is_empty() {
            return false;
        }
        let host = cheerful[(roll(now) % cheerful.len() as u64) as usize];
        let note = line!("message.foundry_settlements.social_party", "%s is throwing a party!", self.colonists[host].name.clone());
        self.rt.jail.notes.push(note);
        self.open(GatherKind::Party, self.party_place(), w, now);
        true
    }

    /// A member asks for a party now.
    pub fn call_party(&mut self, w: &mut dyn World, now: u64) -> Result<(), Line> {
        if self.social.gathering.is_some() {
            return Err(line!("message.foundry_settlements.party_busy", "People are already gathering for something."));
        }
        if self.unsafe_now() {
            return Err(line!("message.foundry_settlements.party_danger", "Nobody wants a party with danger about."));
        }
        if self.social.next_party > now + PARTY_CALL {
            let hours = (self.social.next_party - now - PARTY_CALL).div_ceil(1_000);
            if hours == 1 {
                return Err(line!("message.foundry_settlements.party_soon_one", "People want no party yet; ask again in about an hour."));
            }
            return Err(line!("message.foundry_settlements.party_soon", "People want no party yet; ask again in about %s hours.", hours));
        }
        if !self.start_party(w, now) {
            return Err(line!("message.foundry_settlements.party_few", "Not enough people have time for a party (%s are needed).", PARTY_MIN));
        }
        Ok(())
    }

    /// Test aid: the couple `a` and `b` weds now.
    pub fn wed_now(&mut self, a: ColonistId, b: ColonistId, w: &mut dyn World, now: u64) -> Result<(), Line> {
        if self.social.gathering.is_some() {
            return Err(line!("message.foundry_settlements.party_busy", "People are already gathering for something."));
        }
        if self.social.couple_mut(a, b).is_none() && kinship::lover_of(&self.kin, a) == Some(b) {
            let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            self.social.couples.push(Couple::new(a, b, now / DAY));
        }
        if !self.start_wedding(a, b, w, now) {
            return Err(line!("message.foundry_settlements.wed_cannot", "%s and %s are not an unmarried couple, or cannot come now.", self.person(a), self.person(b)));
        }
        Ok(())
    }

    /// The body of colonist `person`, who had no funeral yet, was buried at `grave`.
    pub(crate) fn await_funeral(&mut self, name: &str, person: u32, grave: Pos, now: u64) {
        self.social.funerals.retain(|f| f.person != person);
        self.social.funerals.push(Funeral { name: name.to_owned(), person, grave, lapses: now + FUNERAL_LAPSES });
        if self.social.funerals.len() > MAX_FUNERALS {
            self.social.funerals.remove(0);
        }
    }

    // ---- couples

    /// Couples asleep side by side in a double bed; `slept` ticks more have just been slept away.
    pub(crate) fn tender_nights(&mut self, now: u64, slept: u64) {
        for k in 0..self.social.couples.len() {
            let Couple { a, b, next_tender, .. } = self.social.couples[k];
            let next = now + TENDER_GAP.at(seed(now, a, b, 0x7E4D));
            if next_tender == 0 {
                self.social.couples[k].next_tender = next;
                continue;
            }
            let (Some(ia), Some(ib)) = (self.index(a), self.index(b)) else { continue };
            let abed = |i: usize| Some(&self.colonists[i]).filter(|c| c.asleep && !c.sick && c.prisoner.is_none()).and_then(|c| c.bed);
            let (Some(x), Some(y)) = (abed(ia), abed(ib)) else { continue };
            if next_tender > now + slept || !self.rt.bed_mates.iter().any(|&m| m == (x, y) || m == (y, x)) {
                continue;
            }
            self.social.couples[k].next_tender = next;
            self.feel(a, &TENDER_NIGHT, Some(b), now);
            self.feel(b, &TENDER_NIGHT, Some(a), now);
            self.bond(a, b, 2, CauseKind::Couple, now);
        }
    }

    // ---- fights

    fn can_brawl(&self, i: usize, w: &dyn World, now: u64) -> bool {
        let c = &self.colonists[i];
        !c.is_child(now) && c.burning.is_none() && self.at_liberty(i, w) && !self.gathers(i) && w.health(c.id).is_none_or(|(h, max)| h >= max * FIT)
    }

    pub fn brawls(&self, id: ColonistId) -> bool {
        self.social.brawl.is_some_and(|f| f.a == id || f.b == id)
    }

    fn rivals_pass(&mut self, w: &mut dyn World, now: u64) {
        if self.social.brawl.is_some() || now < self.social.next_brawl || self.unsafe_now() {
            return;
        }
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            let temper = traits::quarrel_mult(&c.traits);
            if temper <= 0.0 || c.incapable_of_violence() {
                continue;
            }
            let hated = c.bonds.colonists.iter().filter(|(_, s)| standing(**s) == Standing::Rival);
            let start = hated.filter_map(|(&other, &score)| Some((self.index(ColonistId(other))?, score))).find(|&(j, score)| {
                let depth = (-score - 40) as f32 / 60.0;
                unit(seed(now, c.id, self.colonists[j].id, 0xB4A1)) < BRAWL_CHANCE * (1.0 + depth) * temper
                    && self.near(i, j, &*w)
                    && self.can_brawl(i, &*w, now)
                    && self.can_brawl(j, &*w, now)
            });
            if let Some((j, _)) = start {
                self.start_brawl(i, j, w, now);
                return;
            }
        }
    }

    fn near(&self, i: usize, j: usize, w: &dyn World) -> bool {
        let at = |k: usize| w.colonist_pos(self.colonists[k].id);
        at(i).zip(at(j)).is_some_and(|(p, q)| dist2(p, block_of(q)) <= BRAWL_NEAR2)
    }

    fn start_brawl(&mut self, i: usize, j: usize, w: &mut dyn World, now: u64) {
        let (a, b) = (self.colonists[i].id, self.colonists[j].id);
        for k in [i, j] {
            self.abort(k);
            self.colonists[k].recreation.session = None;
            w.stop(self.colonists[k].id);
        }
        let flees = self.colonists[j].incapable_of_violence();
        self.social.brawl = Some(Brawl { a, b, until: now + BRAWL_LASTS, swing: [now, now + SWING_EVERY / 2], flees });
        self.social.next_brawl = now + BRAWL_GAP.at(seed(now, a, b, 0x6A9));
        let note = line!("message.foundry_settlements.social_brawl", "%s started a fight with %s!", self.person(a), self.person(b));
        self.rt.jail.notes.push(note);
    }

    /// Test aid: `a` picks a fight with `b` now, rivals or not.
    pub fn brawl_now(&mut self, a: ColonistId, b: ColonistId, w: &mut dyn World, now: u64) -> Result<(), Line> {
        let able = |i: &usize| self.can_brawl(*i, &*w, now);
        let pair = self.index(a).filter(able).zip(self.index(b).filter(able));
        let ready = pair.filter(|&(i, j)| i != j && self.social.brawl.is_none() && !self.colonists[i].incapable_of_violence());
        let Some((i, j)) = ready else {
            return Err(line!("message.foundry_settlements.brawl_cannot", "%s will not fight %s now.", self.person(a), self.person(b)));
        };
        self.start_brawl(i, j, w, now);
        Ok(())
    }

    /// Ends the fight when one gives up, falls or gets away, or when something worse comes up.
    pub(crate) fn brawl_watch(&mut self, w: &mut dyn World, now: u64) {
        let Some(f) = self.social.brawl else { return };
        let out = |i: usize| {
            let c = &self.colonists[i];
            let away = c.on_caravan() || self.colonist_away_on_pvp(i);
            c.prisoner.is_some() || c.leaving.is_some() || c.drafted || c.asleep || c.mind.active.is_some() || c.burning.is_some() || away
        };
        let place = |id: ColonistId| self.index(id).filter(|&i| !out(i)).zip(w.colonist_pos(id));
        let (Some((ia, pa)), Some((ib, pb))) = (place(f.a), place(f.b)) else {
            self.stop_brawl(f, w);
            return;
        };
        let danger = |p: Vec3| self.rt.threats.iter().any(|t| !self.rt.reach.harmless.contains(&t.handle) && dist2(t.pos, block_of(p)) <= THREAT_NEAR2);
        if self.raids.active.is_some() || danger(pa) || danger(pb) {
            self.stop_brawl(f, w);
            return;
        }
        let beaten = |i: usize| {
            let id = self.colonists[i].id;
            self.rt.downed.contains(&id) || w.health(id).is_some_and(|(h, max)| h <= max * YIELDS)
        };
        let loser = if beaten(ib) { Some(f.b) } else if beaten(ia) { Some(f.a) } else { None };
        let away = f.flees && dist2(pa, block_of(pb)) > AWAY2;
        if loser.is_some() || away || now >= f.until {
            self.stop_brawl(f, w);
            self.after_brawl(f, loser, now);
        }
    }

    fn stop_brawl(&mut self, f: Brawl, w: &mut dyn World) {
        self.social.brawl = None;
        for id in [f.a, f.b] {
            if let Some(i) = self.index(id) {
                w.stop(id);
                self.colonists[i].status = idle();
            }
        }
    }

    fn after_brawl(&mut self, f: Brawl, loser: Option<ColonistId>, now: u64) {
        if let Some(loser) = loser {
            let winner = if loser == f.a { f.b } else { f.a };
            self.feel(winner, &WON_BRAWL, Some(loser), now);
            self.feel(loser, &LOST_BRAWL, Some(winner), now);
        }
        // Nothing is settled with one who only ran.
        let settled = !f.flees && seed(now, f.a, f.b, 0x5E7) % 2 == 0;
        let shift = if settled { AIR_CLEARED } else { BAD_BLOOD };
        for (one, other) in [(f.a, f.b), (f.b, f.a)] {
            if let Some(i) = self.index(one) {
                self.colonists[i].bonds.adjust_colonist(other.0, shift);
                self.colonists[i].bonds.note(other.0, CauseKind::Brawl, now);
            }
        }
        let (a, b) = (self.person(f.a), self.person(f.b));
        self.rt.jail.notes.push(if settled {
            line!("message.foundry_settlements.social_brawl_settled", "%s and %s have fought it out and cleared the air.", a, b)
        } else {
            line!("message.foundry_settlements.social_brawl_over", "%s and %s have stopped fighting, angrier than before.", a, b)
        });
    }

    /// One tick of a fighter; false when colonist `i` is in no fight.
    pub(crate) fn brawl_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) -> bool {
        let id = self.colonists[i].id;
        let Some(f) = self.social.brawl.filter(|f| f.a == id || f.b == id) else { return false };
        let side = usize::from(id == f.b);
        let other = if side == 0 { f.b } else { f.a };
        let Some(foe) = w.colonist_pos(other) else { return false };
        if side == 1 && f.flees {
            self.colonists[i].status = line!("status.foundry_settlements.brawl_flees", "Running from %s", self.person(other));
            let (dx, dz) = (pos[0] - foe[0], pos[2] - foe[2]);
            let far = dx.hypot(dz).max(0.1);
            let to = block_of([pos[0] + dx / far * 10.0, pos[1], pos[2] + dz / far * 10.0]);
            super::infest::civil_walk(self, i, w, to, 1.2);
            return true;
        }
        self.colonists[i].status = line!("status.foundry_settlements.brawling", "Fighting %s", self.person(other));
        if dist2(pos, block_of(foe)) > BRAWL_REACH2 {
            super::infest::civil_walk(self, i, w, block_of(foe), 1.0);
            return true;
        }
        if now >= f.swing[side] {
            if let Some(fight) = &mut self.social.brawl {
                fight.swing[side] = now + SWING_EVERY;
            }
            if let Some(damage) = super::unarmed::live().strike(&self.colonists[i].body, PUNCH) {
                w.punch(id, other, damage);
            }
        }
        true
    }
}

/// Once a day: one whose love has cooled may be found out with someone else.
pub(crate) fn affairs(camp: &mut Camp, now: u64, world_seed: u64) {
    if !camp.rt.rules.romance_enabled {
        return;
    }
    let min = camp.rt.rules.romance_min_opinion;
    let couples: Vec<(ColonistId, ColonistId)> = camp.kin.iter().filter(|t| t.kind == TieKind::Lover).map(|t| (t.a, t.b)).collect();
    for (x, partner) in couples.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]) {
        let home = |id: ColonistId| camp.colonists.iter().find(|c| c.id == id && c.prisoner.is_none() && !c.on_caravan());
        let (Some(c), Some(_)) = (home(x), home(partner)) else { continue };
        if c.bonds.colonist(partner.0) >= COOLED {
            continue;
        }
        let drawn = camp
            .colonists
            .iter()
            .filter(|o| o.id != x && o.id != partner && o.prisoner.is_none() && o.child_until.is_none() && !o.on_caravan())
            .filter(|o| c.bonds.colonist(o.id.0) >= min && o.bonds.colonist(x.0) >= min && !kinship::is_kin(&camp.kin, x, o.id))
            .max_by_key(|o| c.bonds.colonist(o.id.0))
            .map(|o| o.id);
        let Some(third) = drawn else { continue };
        let mut rng = captivity::roll(world_seed, camp.seed(), x.0, u64::from(third.0), PURPOSE_AFFAIR, (now / DAY) as u32);
        if rng.next_u64() % 100 >= AFFAIR_PERCENT {
            continue;
        }
        let note = line!("message.foundry_settlements.social_affair", "%s was found out: an affair with %s.", camp.person(x), camp.person(third));
        camp.rt.jail.notes.push(note);
        for (cheat, hurt) in [(x, Some(partner)), (third, kinship::lover_of(&camp.kin, third))] {
            let Some(i) = hurt.and_then(|h| camp.index(h)) else { continue };
            let id = camp.colonists[i].id;
            camp.colonists[i].bonds.adjust_colonist(cheat.0, AFFAIR_OPINION);
            camp.colonists[i].bonds.note(cheat.0, CauseKind::Affair, now);
            camp.feel(id, &BETRAYED, Some(cheat), now);
        }
        return;
    }
}
