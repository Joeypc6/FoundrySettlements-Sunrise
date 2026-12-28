//! RM2: what the rooms a colonist uses do to its mood (the colony sim's rules).
//!
//! * The impressiveness of its bedroom (after it slept), of the dining room it ate in and of the rec
//!   room it relaxed in gives a mood thought from the colony sim's table ([`impressiveness_mood`]).
//! * Sleeping thoughts: its own bedroom, a shared bedroom, barracks, outside, on the ground.
//! * The "beauty around me" need: a meter ticked from the beauty the colonist perceives (its room's
//!   beauty indoors, the blocks around it outdoors) and turned into a thought by
//!   [`beauty::mood_for_need`]. It replaces the old camp-wide "art lifts everyone up to +5".
//!
//! The colony sim's thoughts are worth -15..+40 on a mood of 0..100; Foundry's mood runs -100..100, so every
//! raw value is doubled ([`SCALE`], the same factor `mind.rs` uses for the catharsis: 40 -> 80).
//! Observation only: nothing here steers a colonist, and the camp needs no hook in the eating or
//! playing code (a meal is a rise of the hunger meter, play a rise of recreation or a running session,
//! seen at the social pass every 200 ticks).

use super::beauty;
use super::camp::{Camp, Colonist, block_of};
use super::line::Line;
use crate::line;
use super::rooms::{Role, Room, RoomBook, impressiveness_name};
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};

/// The colony sim mood points to Foundry mood points.
pub const SCALE: i32 = 2;
/// How long a meal's or a game's thought lasts, and a night's.
pub const DINED_FOR: u64 = 24_000;
pub const RELAXED_FOR: u64 = 24_000;
pub const SLEPT_FOR: u64 = 24_000;
/// Squared radius of the blocks a colonist perceives outdoors (241 cells, the colony sim's count).
pub const SIGHT_SQ: i32 = 79;
/// Raw values of the sleeping thoughts that are no room's impressiveness. The colony sim: barracks -1;
/// outside and on the ground are Foundry's choice (-3, -4), a shared bedroom takes one off its table.
pub const BARRACKS: i32 = -1;
pub const OUTSIDE: i32 = -3;
pub const GROUND: i32 = -4;
pub const SHARED: i32 = -1;
/// A meal counts when the hunger meter rose by this much since the last pass.
const ATE_RISE: f32 = 1.0;
/// Play counts when the recreation meter rose by this much, or a session runs.
const PLAYED_RISE: f32 = 1.0;
/// A colonist counts as in a room when it is within this many blocks of the room's box.
const NEAR: i32 = 1;

/// The colony sim's impressiveness thoughts (raw). `bedroom`: the two bedroom-only stages (awful -2,
/// mediocre +1) apply; for dining and rec rooms they are 0.
pub fn impressiveness_mood(i: f32, bedroom: bool) -> i32 {
    match i.floor() as i32 {
        i32::MIN..=19 => if bedroom { -2 } else { 0 },
        20..=29 => 0,
        30..=39 => if bedroom { 1 } else { 0 },
        40..=49 => 2,
        50..=64 => 3,
        65..=84 => 4,
        85..=119 => 5,
        120..=169 => 6,
        170..=239 => 7,
        _ => 8,
    }
}

/// Which night the colonist had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slept {
    Own,
    Shared,
    Barracks,
    Outside,
    Ground,
}

/// A timed thought: its raw value and when it ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thought {
    pub raw: i32,
    pub until: u64,
    /// The room's impressiveness behind it (0 when none).
    pub impressiveness: f32,
}

/// The colonist's room mood state; saved with it (an old save has the default).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomMood {
    /// The "beauty around me" meter, 0..=100.
    pub beauty_need: f32,
    /// Tick of the last pass (0: none yet).
    #[serde(default)]
    pub last: u64,
    #[serde(default)]
    pub slept: Option<(Slept, Thought)>,
    #[serde(default)]
    pub dined: Option<Thought>,
    #[serde(default)]
    pub relaxed: Option<Thought>,
    #[serde(default)]
    prev_hunger: Option<f32>,
    #[serde(default)]
    prev_play: Option<f32>,
    /// All of it in Foundry mood points, as of the last pass.
    #[serde(skip)]
    pub mood: i32,
}

impl Default for RoomMood {
    fn default() -> Self {
        RoomMood { beauty_need: 50.0, last: 0, slept: None, dined: None, relaxed: None, prev_hunger: None, prev_play: None, mood: 0 }
    }
}

impl RoomMood {
    /// The raw (the colony sim) thoughts in force at `now`, with their lines.
    pub fn thoughts(&self, now: u64) -> Vec<(Line, i32)> {
        let mut v = Vec::new();
        if let Some((kind, t)) = self.slept.filter(|(_, t)| t.until > now) {
            let line = match kind {
                Slept::Own => Line::new("thought.foundry_settlements.slept_own", "Slept in their own bedroom (%s)").with(impressiveness_name(t.impressiveness)),
                Slept::Shared => Line::new("thought.foundry_settlements.slept_shared", "Slept in a shared bedroom (%s)").with(impressiveness_name(t.impressiveness)),
                Slept::Barracks => Line::new("thought.foundry_settlements.slept_barracks", "Slept in barracks"),
                Slept::Outside => Line::new("thought.foundry_settlements.slept_outside", "Slept outside"),
                Slept::Ground => Line::new("thought.foundry_settlements.slept_ground", "Slept on the ground"),
            };
            v.push((line, t.raw));
        }
        if let Some(t) = self.dined.filter(|t| t.until > now) {
            v.push((Line::new("thought.foundry_settlements.dined", "Ate in a dining room (%s)").with(impressiveness_name(t.impressiveness)), t.raw));
        }
        if let Some(t) = self.relaxed.filter(|t| t.until > now) {
            v.push((Line::new("thought.foundry_settlements.relaxed", "Relaxed in a rec room (%s)").with(impressiveness_name(t.impressiveness)), t.raw));
        }
        let b = beauty::mood_for_need(self.beauty_need);
        if b != 0 {
            v.push((Line::new("thought.foundry_settlements.beauty", "%s").with(beauty::thought_label(b)), b));
        }
        v
    }

    /// Foundry mood points of every thought in force at `now`.
    pub fn total(&self, now: u64) -> i32 {
        self.thoughts(now).iter().map(|(_, r)| r).sum::<i32>() * SCALE
    }
}

/// Whether `p` is in or at the walls of `r`.
fn near(r: &Room, p: Pos) -> bool {
    (0..3).all(|k| p[k] >= r.min[k] - NEAR && p[k] <= r.max[k] + NEAR)
}

/// The nearest room of `role` that holds the colonist.
fn room_with<'a>(rooms: &'a RoomBook, role: Role, p: Pos) -> Option<&'a Room> {
    rooms.rooms.iter().find(|r| r.role == role && near(r, p))
}

/// Last night's thought for a colonist asleep in `bed` (None: no thought, e.g. a hospital bed).
pub fn sleep_thought(rooms: &RoomBook, bed: Option<Pos>, now: u64) -> Option<(Slept, Thought)> {
    let thought = |kind, raw, i| Some((kind, Thought { raw, until: now + SLEPT_FOR, impressiveness: i }));
    let Some(bed) = bed else { return thought(Slept::Ground, GROUND, 0.0) };
    match rooms.sleeping_room(bed) {
        Some(r) => match r.role {
            Role::Bedroom if r.bed_count() > 1 => thought(Slept::Shared, impressiveness_mood(r.stats.impressiveness, true) + SHARED, r.stats.impressiveness),
            Role::Bedroom => thought(Slept::Own, impressiveness_mood(r.stats.impressiveness, true), r.stats.impressiveness),
            Role::Barracks => thought(Slept::Barracks, BARRACKS, 0.0),
            // Hospital and prison beds have no thought.
            _ => None,
        },
        // A bed in no room is under the open sky (once the rooms are known at all).
        None if rooms.scans > 0 => thought(Slept::Outside, OUTSIDE, 0.0),
        None => None,
    }
}

/// The beauty the colonist perceives at `pos`: its room's beauty indoors, else the blocks around it.
pub fn perceived_beauty(rooms: &RoomBook, w: &dyn World, pos: Pos) -> f32 {
    if let Some(r) = rooms.room_at(pos) {
        return r.stats.beauty;
    }
    let r = (SIGHT_SQ as f32).sqrt() as i32;
    let materials = w.material_data();
    let mut sum = 0.0f32;
    let mut n = 0u32;
    for dx in -r..=r {
        for dz in -r..=r {
            if dx * dx + dz * dz > SIGHT_SQ {
                continue;
            }
            n += 1;
            // What stands at the feet plus the ground under it (the colony sim sums a cell's things).
            for dy in [0, -1] {
                if let BlockView::Block { id, .. } = w.block([pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
                    // FILTH-FL3: cells outside every room show filth at its outdoor value.
                    let cell = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                    sum += if beauty::is_filth_block(&id) && rooms.room_at(cell).is_none() { beauty::outdoor_beauty_of(&id) } else { beauty::beauty_with(&id, None, &materials) };
                }
            }
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// One colonist's pass: `c` is read, the new state returned.
fn pass(c: &Colonist, rooms: &RoomBook, w: &dyn World, now: u64) -> RoomMood {
    let mut rm = c.room_mood.clone();
    let ticks = if rm.last == 0 || now < rm.last { 0 } else { (now - rm.last).min(u32::MAX as u64) as u32 };
    rm.last = now;
    let Some(p) = w.colonist_pos(c.id) else { return rm };
    let at = block_of(p);
    // Sleeping: the thought for the night is set while asleep (it holds a day after waking).
    if c.asleep && !c.sick {
        let lies = super::bed_convert::sleep_bed(c).or(c.bed);
        if let Some(mut s) = sleep_thought(rooms, lies, now) {
            if let Some(bed) = lies.and_then(|p| w.block(p).id().and_then(super::beds::definition)) {
                s.1.raw += ((bed.comfort - 1.0) * 4.0).round() as i32;
            }
            rm.slept = Some(s);
        }
    }
    // Eating: the hunger meter rose since the last pass while the colonist is at a dining room.
    if let Some(h) = rm.prev_hunger {
        if c.hunger >= h + ATE_RISE && !c.asleep {
            if let Some(r) = room_with(rooms, Role::Dining, at) {
                rm.dined = Some(Thought { raw: impressiveness_mood(r.stats.impressiveness, false), until: now + DINED_FOR, impressiveness: r.stats.impressiveness });
            }
        }
    }
    rm.prev_hunger = Some(c.hunger);
    // Relaxing: the recreation meter rose, or a session runs, at a rec room.
    let playing = c.recreation.session.is_some() || rm.prev_play.is_some_and(|l| c.recreation.level >= l + PLAYED_RISE);
    if playing && !c.asleep {
        if let Some(r) = room_with(rooms, Role::Rec, at) {
            rm.relaxed = Some(Thought { raw: impressiveness_mood(r.stats.impressiveness, false), until: now + RELAXED_FOR, impressiveness: r.stats.impressiveness });
        }
    }
    rm.prev_play = Some(c.recreation.level);
    // The beauty need, sampled once per pass (the camp's social pass runs every 200 ticks).
    if ticks > 0 {
        rm.beauty_need = beauty::tick_need(rm.beauty_need, perceived_beauty(rooms, w, at), ticks, !c.asleep);
    }
    rm.mood = rm.total(now);
    rm
}

impl Colonist {
    /// Everything on this colonist's mind and what it does to the mood: its thoughts, tonics, then rooms and beauty.
    pub fn mood_lines(&self, now: u64) -> Vec<(Line, i32)> {
        let mut lines = self.thoughts.lines(now);
        lines.extend(self.tonics.mood_lines(now));
        if self.tainted_on > 0 {
            lines.push((line!("thought.foundry_settlements.tainted_clothes", "Tainted clothes"), super::garments::tainted_mood(self.tainted_on.into())));
        }
        lines.extend(self.room_mood.thoughts(now).into_iter().map(|(line, raw)| (line, raw * SCALE)));
        lines
    }
}

impl Camp {
    /// RM2: refreshes every colonist's room mood (called from the social pass).
    pub fn room_mood_pass(&mut self, w: &dyn World, now: u64) {
        let updated: Vec<RoomMood> = self.colonists.iter().map(|c| pass(c, &self.rt.rooms, w, now)).collect();
        for (c, rm) in self.colonists.iter_mut().zip(updated) {
            c.room_mood = rm;
        }
    }
}
