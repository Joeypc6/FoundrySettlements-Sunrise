//! B-corpses: a death leaves a corpse that persists (the colony sim: nothing despawns).
//!
//! Design: a **camp record** ([`Corpse`], saved in `Camp.corpses`) plus a **marker block**
//! (`foundry_settlements:corpse`, a body lying on the floor). The record is the truth, the block is how
//! everyone sees it: the room scan already counts the block for beauty and cleanliness (RM3), and a block
//! survives chunk unloads and saves with no entity ticking. A block the world lost (chunk edit, a player
//! breaking it) is laid again from the record, so a corpse is never lost. The record keeps the name,
//! faction, origin and time of death.
//!
//! Rot (TS2 ledger): the corpse's `rot` runs on the ledger's pass and curve ([`perish::rate`]: 0 at or below
//! 0 C, linear to 1 at 10 C), at the temperature of its room (a freezer room stops it). Stages
//! ([`Stage`]): fresh (rot < 1, 2.5 days), rotting (< 2, 2.5 days: it stinks), dessicated (< 3, 10 days,
//! then the remains are gone). Day lengths are B-corpses' ([Co] on the colony-sim wiki Corpse page).
//!
//! Burial: haulers carry a human corpse to a **grave** (`foundry_settlements:grave`, a block the player
//! places; it holds one) with the [`JobKey::Bury`] job; with no grave a corpse lying in a room is carried
//! out of it to a dump cell outside the camp. Mood: [`OBSERVED_CORPSE`] and [`OBSERVED_ROTTING_CORPSE`]
//! (a colonist who sees an unburied human corpse; thrown by [`Camp::observe_corpses`]) and the rot stink
//! ([`ROT_STINK`], [`AWFUL_ROT_STINK`]) for colonists near or in the same room as a rotting corpse.
//!
//! Graveyard (MineColonies, GPL-3.0, ldtteam: `BuildingGraveyard`, `GraveyardManagementModule`,
//! `EntityAIWorkUndertaker`): a built graveyard hut keeps the named-grave positions of its blueprint
//! ([`Camp::grave_spots`]). The colonist hired there is the **Undertaker** ([`JobKey::Undertake`]): he
//! carries each human corpse (colonists first) to a free spot and lays a named gravestone
//! ([`NAMED_GRAVE`]) there. Without an Undertaker or a free spot the haulers use the grave blocks as above.
//!
//! A player may carry one with Carry On ([`Corpse::held_by`], rules in `carried.rs`).
//!
//! Gear: what the dead wore and held stays on the corpse ([`Corpse::apparel`], [`Corpse::gear`]).
//! [`Camp::strip_body`] takes it off onto the ground for the haulers; apparel, armour, tools
//! and weapons are tainted (#350). The pack stacks follow the gear under the same key;
//! players loot them (`cargo_drop`), and a burial drops what is left beside the grave.

use super::camp::{Camp, SOCIAL_EVERY};
use super::jobs::{Detail, Job, JobKey};
use super::perish::{self, DAY as DAY_F};
use super::people::Trait;
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::camp::block_of;
use super::garments::Garment;
use super::Slot;
use super::{BlockView, ColonistId, Loose, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// The marker block of a corpse lying about.
pub const BLOCK: &str = "foundry_settlements:corpse";
/// The grave block a player places for burials.
pub const GRAVE: &str = "foundry_settlements:grave";
/// The gravestone the Undertaker lays on a graveyard spot (MineColonies' named grave).
pub const NAMED_GRAVE: &str = "foundry_settlements:named_grave";
/// Ticks the Undertaker takes to dig and fill a grave (MineColonies' `EFFORT_BURY` 400).
pub const BURY_TICKS: u32 = 200;
pub const STRIP_TICKS: u32 = 60;
/// Ticks before a drop that did not land is tried again.
pub const DROP_RETRY: u64 = 100;
/// Pending drops tried in one tick; the rest take their turn in the next ones.
const DROPS_PER_TICK: usize = 4;

/// Days a corpse is fresh, then rotting, then dessicated before its remains are gone.
pub const FRESH_DAYS: f32 = 2.5;
pub const ROTTING_DAYS: f32 = 2.5;
pub const DESSICATED_DAYS: f32 = 10.0;
/// Most corpses a camp keeps (the oldest dessicated, then the oldest stranger, go first).
pub const MAX_CORPSES: usize = 96;
/// Blocks within which a colonist sees a corpse (the colony sim: 4 tiles; no line of sight, like B-4's witness rule).
pub const OBSERVE_RADIUS: f64 = 4.0;
/// A colonist gets the corpse thought of one corpse at most this often (half a day).
pub const OBSERVE_EVERY: u64 = DAY / 2;
/// Blocks within which a rotting corpse stinks (a colonist in the corpse's room smells it at any distance).
pub const STINK_RADIUS: f64 = 8.0;
/// Rotting corpses in reach that turn "Rot stink" into "Awful rot stink".
pub const AWFUL_AT: usize = 3;
/// Ticks of the stink thought: it is renewed on each social pass.
pub const STINK_SPAN: u64 = 2 * SOCIAL_EVERY;
/// Corpse blocks laid per tick at most.
const LAY_PER_TICK: usize = 4;
/// Corpse blocks checked against the world per ledger pass.
const CHECK_PER_PASS: usize = 8;
/// Blocks around a spot where a body's things fell that haulers still look for them.
const PILE_REACH: i32 = 3;
/// Blocks from the camp's centre haulers look for lying items.
const COLLECT_REACH: i32 = 24;

const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, span: u64, stack_limit: u8, stack_mult: f32, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span, stack_limit, stack_mult, nullified_by }
}

/// A human corpse in view [Thoughts]: -4, half a day, stack 3 (x0.5); Psychopath and Bloodlust do not mind.
pub const OBSERVED_CORPSE: ThoughtDef = def("observed_corpse", "thought.foundry_settlements.observed_corpse", "Observed corpse", -4, DAY / 2, 3, 0.5, &[Trait::Psychopath, Trait::Bloodlust]);
/// A rotting human corpse in view [Thoughts]: -6, half a day, stack 5 (x0.5); Bloodlust does not mind.
pub const OBSERVED_ROTTING_CORPSE: ThoughtDef = def("observed_rotting_corpse", "thought.foundry_settlements.observed_rotting_corpse", "Observed rotting corpse", -6, DAY / 2, 5, 0.5, &[Trait::Bloodlust]);
/// The stink of a rotting corpse [Rot stink page]: -10, nobody exempt. It is the same thought as TS4's
/// rotten-part stink (`part_spoil::ROT_STINK`, key `rot_stink`: one stink at a time), renewed here with the
/// corpse's strength ([`ROT_STINK_RAW`]) and the pass's short span.
pub const ROT_STINK_RAW: i32 = -10;
/// Several rotting corpses [Rot stink page]: -16.
pub const AWFUL_ROT_STINK: ThoughtDef = def("awful_rot_stink", "thought.foundry_settlements.awful_rot_stink", "Awful rot stink", -16, STINK_SPAN, 1, DEFAULT_MULT, &[]);

/// Every def of this lane, for `thoughts::KNOWN`.
pub const DEFS: [&ThoughtDef; 3] = [&OBSERVED_CORPSE, &OBSERVED_ROTTING_CORPSE, &AWFUL_ROT_STINK];

/// Who the body was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    Colonist,
    Prisoner,
    Guest,
    Raider,
}

/// How far a corpse has rotted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Fresh,
    Rotting,
    Dessicated,
}

/// A worn or held item left on a body (the stack itself is kept by the world under [`Corpse::gear_key`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    pub item: String,
    pub tainted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
}

impl Gear {
    pub fn from_slot(item: &str, slot: Slot) -> Self {
        Gear { item: item.to_owned(), tainted: super::taint::kinds(item).any(), slot: Some(slot) }
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct CorpseAppearance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_body: Option<super::part_items::BodyData>,
    #[serde(default)]
    pub job: String,
    #[serde(default)]
    pub female: bool,
    #[serde(default)]
    pub variant: u8,
    #[serde(default)]
    pub suffix: u8,
    #[serde(default)]
    pub outfit: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limbs: Vec<u8>,
    #[serde(default)]
    pub head_missing: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub raider_kind: String,
    #[serde(default)]
    pub raider_variant: u8,
    #[serde(default)]
    pub yaw: f32,
}

pub fn look_traits(name: &str, look_uuid: u128) -> (bool, u8, u8) {
    let bits = (look_uuid as u64) ^ ((look_uuid >> 64) as u64);
    (super::people::female(name, look_uuid), (bits % 3) as u8 + 1, ((bits >> 8) % 4) as u8)
}

pub fn yaw_of(seed: u128) -> f32 {
    let bits = (seed as u64) ^ ((seed >> 64) as u64);
    ((bits >> 16) % 360) as f32
}

pub fn appearance_of_colonist(c: &super::camp::Colonist, job: &str, look_uuid: u128) -> CorpseAppearance {
    let (female, variant, suffix) = look_traits(&c.name, look_uuid);
    let outfit = c.apparel.wears(super::apparel::Layer::Middle) && !c.apparel.worn().iter().any(|g| g.layer == super::garments::Layer::Middle);
    let sig = super::body_look::limb_states(&c.body);
    let limbs = if sig.is_natural() { Vec::new() } else { super::body_look::encode(&sig) };
    let head_missing = c
        .body
        .find(super::body::Kind::Head, super::body::Side::Center)
        .is_some_and(|i| matches!(c.body.parts[i].state, super::body::State::Missing));
    CorpseAppearance {
        legacy_body: None,
        job: job.to_owned(),
        female,
        variant,
        suffix,
        outfit,
        limbs,
        head_missing,
        raider_kind: String::new(),
        raider_variant: 0,
        yaw: yaw_of(look_uuid),
    }
}

pub fn appearance_of_guest(name: &str, uuid: u128) -> CorpseAppearance {
    let (female, variant, suffix) = look_traits(name, uuid);
    CorpseAppearance {
        legacy_body: None,
        job: "none".to_owned(),
        female,
        variant,
        suffix,
        outfit: false,
        limbs: Vec::new(),
        head_missing: false,
        raider_kind: String::new(),
        raider_variant: 0,
        yaw: yaw_of(uuid),
    }
}

pub fn appearance_of_raider(kind: &str, uuid: u128) -> CorpseAppearance {
    let bits = (uuid as u64) ^ ((uuid >> 64) as u64);
    CorpseAppearance {
        legacy_body: None,
        job: String::new(),
        female: false,
        variant: 1,
        suffix: 0,
        outfit: false,
        limbs: Vec::new(),
        head_missing: false,
        raider_kind: kind.to_owned(),
        raider_variant: (bits & 0xFF) as u8,
        yaw: yaw_of(uuid),
    }
}

/// A body the camp knows of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corpse {
    pub id: u32,
    pub name: String,
    pub origin: Origin,
    /// Humanlike: the observed-corpse thoughts and burial apply to these only.
    pub human: bool,
    /// The faction it belonged to (a prisoner's or a raider's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<u8>,
    /// Game tick of the death.
    pub died: u64,
    /// Where it lies (or lay, while carried or waiting for a free floor cell).
    pub pos: Pos,
    /// 0..1 fresh, 1..2 rotting, 2..3 dessicated; 3 = gone.
    #[serde(default)]
    pub rot: f32,
    /// Whether its block stands in the world.
    #[serde(default)]
    pub placed: bool,
    /// The tick rot last advanced to.
    #[serde(default)]
    pub last: u64,
    /// The garments it died wearing (already tainted).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apparel: Vec<Garment>,
    /// The armour and held items still on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<Gear>,
    /// Where the world keeps the gear's stacks, then the pack's (0: none).
    #[serde(default)]
    pub gear_key: u128,
    #[serde(default)]
    pub risen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<u32>,
    /// The player who has it in their arms (Carry On); it stays so across a save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_by: Option<u128>,
    /// Snapshot of the dead colonist for revival serum; stripped once dessicated (`rot >= 2.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<super::revival::DeadColonist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<CorpseAppearance>,
    /// Operations ordered on this body (at most `surgery::MAX_BILLS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ops: Vec<super::surgery::OpBill>,
    /// The body after cuts, for a corpse with no revival snapshot (rebuilt from `look.legacy_body` on the first cut).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<super::body::Body>,
    /// The player's "Don't strip" choice; `None` follows the origin (colonists keep their gear).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dont_strip: Option<bool>,
    /// Dug up from its grave: the colony does not bury it again by itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exhumed: bool,
}

/// The rot value at which the remains are gone.
pub const GONE_AT: f32 = 3.0;

/// The stage of a rot value (0..1 fresh, 1..2 rotting, from 2 dessicated until [`GONE_AT`]).
pub fn stage_of(rot: f32) -> Stage {
    if rot < 1.0 {
        Stage::Fresh
    } else if rot < 2.0 {
        Stage::Rotting
    } else {
        Stage::Dessicated
    }
}

/// Rots `rot` by `dt` ticks at rot rate `rate` ([`perish::rate`]), crossing as many stages as the time covers
/// (a body that was unloaded for days catches up in one call). Shared by corpse records and animal bodies.
pub fn advance(rot: &mut f32, rate: f32, dt: u64) {
    if !(rate > 0.0) || dt == 0 || !rot.is_finite() {
        return;
    }
    let mut left = f64::from(rate) * dt as f64;
    while left > 0.0 && *rot < GONE_AT {
        let (days, edge) = match stage_of(*rot) {
            Stage::Fresh => (FRESH_DAYS, 1.0_f32),
            Stage::Rotting => (ROTTING_DAYS, 2.0),
            Stage::Dessicated => (DESSICATED_DAYS, GONE_AT),
        };
        let span = f64::from(days) * f64::from(DAY_F);
        let room = f64::from(edge - *rot) * span;
        if left < room {
            *rot += (left / span) as f32;
            return;
        }
        left -= room;
        *rot = edge;
    }
}

impl Corpse {
    pub fn stage(&self) -> Stage {
        stage_of(self.rot)
    }

    /// Rots by `dt` ticks at rot rate `rate` ([`perish::rate`]).
    pub fn advance(&mut self, rate: f32, dt: u64) {
        advance(&mut self.rot, rate, dt);
        if self.rot >= 2.0 {
            self.snapshot = None;
        }
    }

    /// Whether anything is left to strip.
    pub fn dressed(&self) -> bool {
        !self.apparel.is_empty() || !self.gear.is_empty() || self.gear_key != 0
    }

    /// Whether this body is marked "Don't strip".
    pub fn kept_dressed(&self) -> bool {
        self.dont_strip.unwrap_or(self.origin == Origin::Colonist)
    }

    /// Nothing is left of it.
    pub fn gone(&self) -> bool {
        self.rot >= GONE_AT
    }
}

/// How one try at dropping a body's things went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spilled {
    pub any: bool,
    pub all: bool,
}

/// What came off a body and has not landed in the world yet: saved, and tried again until it does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingDrop {
    /// Where the world still keeps the stacks that did not land (0: none).
    pub key: u128,
    pub at: Pos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apparel: Vec<Garment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<Gear>,
    #[serde(default)]
    pub next_try: u64,
}

/// A corpse laid in a grave: the grave is taken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Burial {
    pub name: String,
    pub grave: Pos,
    pub died: u64,
    pub buried: u64,
    /// The graveyard hut it rests in; none for a grave block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hut: Option<u32>,
    /// The body as it was laid to rest, for exhuming (none in older saves).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Box<Corpse>>,
}

impl Burial {
    /// The epitaph (the gravestone's tooltip and right-click): the name and the game day of death.
    pub fn epitaph(&self) -> [super::Line; 2] {
        [
            line!("message.foundry_settlements.grave_here_lies", "Here lies %s", self.name.clone()),
            line!("message.foundry_settlements.grave_died_day", "Died on day %s", self.died / DAY),
        ]
    }
}

/// Whether a colonist at `me` smells a rotting corpse at `it` (`same_room`: both in one room).
pub fn stinks(me: Pos, it: Pos, same_room: bool) -> bool {
    let d = [(me[0] - it[0]) as f64, (me[1] - it[1]) as f64, (me[2] - it[2]) as f64];
    same_room || d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= STINK_RADIUS * STINK_RADIUS
}

fn within(a: Pos, b: Pos, radius: f64) -> bool {
    let d = [(a[0] - b[0]) as f64, (a[1] - b[1]) as f64, (a[2] - b[2]) as f64];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= radius * radius
}

impl Camp {
    /// A body died at `at`: it is recorded now and its block is laid on the next tick's pass.
    pub(crate) fn add_corpse(&mut self, name: String, origin: Origin, human: bool, faction: Option<u8>, at: Pos, now: u64) -> u32 {
        let pos = if at == [0, 0, 0] { self.center } else { at };
        self.next_corpse += 1;
        let id = self.next_corpse;
        self.corpses.push(Corpse { id, name, origin, human, faction, died: now, pos, rot: 0.0, placed: false, last: now, apparel: Vec::new(), gear: Vec::new(), gear_key: 0, risen: false, person: None, held_by: None, snapshot: None, look: None, ops: Vec::new(), cut: None, dont_strip: None, exhumed: false });
        while self.corpses.len() > MAX_CORPSES {
            // Dessicated remains first, then a stranger's, then the oldest; never one in a player's arms.
            let first = |f: fn(&Corpse) -> bool| self.corpses.iter().position(|c| c.held_by.is_none() && f(c));
            let Some(drop) = first(|c| c.stage() == Stage::Dessicated).or_else(|| first(|c| c.origin != Origin::Colonist)).or_else(|| first(|_| true)) else { break };
            let gone = self.corpses.remove(drop);
            self.rt.removals.push(gone);
        }
        id
    }

    /// The armour and held items of the body `corpse`, whose stacks the world keeps under `key`.
    pub fn set_corpse_gear(&mut self, corpse: u32, key: u128, gear: Vec<Gear>) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) {
            c.gear_key = key;
            c.gear = gear;
        }
    }

    pub fn set_corpse_person(&mut self, corpse: u32, person: u32) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) {
            c.person = Some(person);
        }
    }

    pub fn set_corpse_snapshot(&mut self, corpse: u32, snapshot: super::revival::DeadColonist) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) {
            c.snapshot = Some(snapshot);
        }
    }

    pub fn set_corpse_look(&mut self, corpse: u32, look: CorpseAppearance) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) {
            c.look = Some(look);
        }
    }

    /// The Strip action: everything on the body `corpse` comes off onto the ground beside it, for the
    /// haulers; the garments wait in limbo until their items are in a stockpile. The pieces taken off.
    pub fn strip_body(&mut self, corpse: u32, w: &mut dyn World) -> Result<usize, super::Reason> {
        let Some(k) = self.corpses.iter().position(|c| c.id == corpse) else { return Err(super::Reason::Refused("no corpse".into())) };
        if self.corpse_aloft(&self.corpses[k]) {
            return Err(super::Reason::Refused("carried by someone".into()));
        }
        let c = &self.corpses[k];
        if !c.dressed() {
            return Ok(0);
        }
        let (at, n) = (c.pos, c.apparel.len() + c.gear.len());
        self.shed(k, at, w)?;
        Ok(n)
    }

    /// Drops everything off corpse `k` at `at`, saving what does not land; `Err` (not loaded) leaves the body as it was.
    fn shed(&mut self, k: usize, at: Pos, w: &mut dyn World) -> Result<(), super::Reason> {
        let c = &self.corpses[k];
        // Inside a transaction nothing was tried, so it is due again at once.
        let next_try = w.time() + if w.can_drop() { DROP_RETRY } else { 0 };
        let mut things = PendingDrop { key: c.gear_key, at, apparel: c.apparel.clone(), gear: c.gear.clone(), next_try };
        let landed = self.try_drop(w, &mut things)?;
        let c = &mut self.corpses[k];
        c.gear.clear();
        c.gear_key = 0;
        c.apparel.clear();
        if !landed {
            self.pending_drops.push(things);
        }
        Ok(())
    }

    /// One try at dropping `things`: landed garments leave it and wait in limbo; `Ok(false)` means something is left.
    fn try_drop(&mut self, w: &mut dyn World, things: &mut PendingDrop) -> Result<bool, super::Reason> {
        if w.block(things.at) == BlockView::Unloaded {
            return Err(super::Reason::Unloaded);
        }
        let before = things.apparel.clone();
        let spilled = w.spill_gear(things.key, things.at, &mut things.apparel, &things.gear);
        if matches!(spilled, Err(super::Reason::Unloaded)) {
            return Err(super::Reason::Unloaded);
        }
        self.keep_in_limbo(before.into_iter().filter(|g| !things.apparel.iter().any(|l| l.id == g.id)).collect());
        let Ok(spilled) = spilled else { return Ok(false) };
        if spilled.any {
            self.note_body_pile(things.at);
            self.rt.drops_landed = true;
        }
        Ok(spilled.all)
    }

    /// Moves what removed bodies still carry into the saved drops, so a save before the next pass keeps it.
    pub(crate) fn stash_removals(&mut self) {
        for gone in self.rt.removals.iter_mut().filter(|c| c.dressed()) {
            self.pending_drops.push(PendingDrop {
                key: std::mem::take(&mut gone.gear_key),
                at: gone.pos,
                apparel: std::mem::take(&mut gone.apparel),
                gear: std::mem::take(&mut gone.gear),
                next_try: 0,
            });
        }
    }

    /// Tries the first [`DROPS_PER_TICK`] drops that are due; one that fails goes to the back and waits [`DROP_RETRY`] ticks.
    pub(crate) fn retry_drops(&mut self, w: &mut dyn World) {
        // The camp step cannot drop: a try there would only push the drop past the server tick end that can.
        if !w.can_drop() {
            return;
        }
        let now = w.time();
        for _ in 0..DROPS_PER_TICK {
            let Some(k) = self.pending_drops.iter().position(|d| d.next_try <= now) else { return };
            let mut things = self.pending_drops.remove(k);
            if !matches!(self.try_drop(w, &mut things), Ok(true)) {
                things.next_try = now + DROP_RETRY;
                self.pending_drops.push(things);
            }
        }
    }

    fn note_body_pile(&mut self, at: Pos) {
        if !self.body_piles.contains(&at) {
            self.body_piles.push(at);
        }
        if self.body_piles.len() > MAX_CORPSES {
            self.body_piles.remove(0);
        }
    }

    /// A product left at `at`: remembered when it lies where haulers would not look.
    pub(crate) fn note_far_drop(&mut self, at: Pos) {
        // `World::items` looks six blocks up and down, whatever the radius.
        let within = |from: Pos, reach: i32| (at[0] - from[0]).abs() <= reach && (at[2] - from[2]).abs() <= reach && (at[1] - from[1]).abs() <= 5;
        if !within(self.center, self.radius.min(COLLECT_REACH) - 1) && !self.body_piles.iter().any(|&p| within(p, PILE_REACH - 2)) {
            self.note_body_pile(at);
        }
    }

    /// Lying items the haulers are sent for: those near the camp, and a body's things and bills' products
    /// wherever they lie.
    pub(crate) fn collectable(&self, w: &dyn World) -> Vec<Loose> {
        let mut out = w.items(self.center, self.radius.min(COLLECT_REACH));
        for &pile in &self.body_piles {
            for item in w.items(pile, PILE_REACH) {
                if out.iter().all(|l| l.handle != item.handle) {
                    out.push(item);
                }
            }
        }
        out.retain(|l| !self.cooking_for_order(crate::core::camp::block_of(l.pos), &l.item));
        out
    }

    /// Whether anyone in the camp takes hauling work, so a body can be stripped at all.
    fn has_stripper(&self) -> bool {
        self.colonists.iter().any(|c| c.prisoner.is_none() && c.priorities.get(super::Work::Haul).is_some())
    }

    /// The body nearest `at` within `radius` blocks that still wears or holds something.
    pub fn strippable_near(&self, at: Pos, radius: u32) -> Option<u32> {
        self.corpses
            .iter()
            .filter(|c| c.dressed() && !self.corpse_aloft(c) && super::manhattan(c.pos, at) <= radius)
            .min_by_key(|c| super::manhattan(c.pos, at))
            .map(|c| c.id)
    }

    /// Whether colonists are to strip `c` before anyone buries it.
    pub(crate) fn wants_strip(&self, c: &Corpse) -> bool {
        self.strip_before_bury && c.dressed() && !c.kept_dressed() && !self.revival_marks.contains(&c.id)
    }

    pub fn set_corpse_dont_strip(&mut self, corpse: u32, on: bool) -> bool {
        let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) else { return false };
        c.dont_strip = Some(on);
        true
    }

    /// One haul job per body to be stripped.
    pub(crate) fn plan_stripping(&self, board: &mut Vec<Job>) {
        for c in self.corpses.iter().filter(|c| c.placed && !self.corpse_aloft(c) && self.wants_strip(c)) {
            board.push(Job { key: JobKey::Strip { corpse: c.id }, at: c.pos, urgent: false, detail: Detail::Strip });
        }
    }

    /// The end of a strip job; a rule or mark changed meanwhile leaves the body as it is.
    pub(crate) fn finish_strip(&mut self, corpse: u32, w: &mut dyn World) -> Result<bool, super::Reason> {
        if self.corpses.iter().any(|c| c.id == corpse && self.wants_strip(c)) {
            self.strip_body(corpse, w)?;
        }
        Ok(true)
    }

    /// Off the ground: a colonist or a player has it.
    pub(crate) fn corpse_aloft(&self, c: &Corpse) -> bool {
        c.held_by.is_some() || self.rt.carried_corpse.contains_key(&c.id)
    }

    /// A human raider or traveller died at `at` (the raid system's death seam): leaves a corpse.
    pub fn raider_died(&mut self, name: &str, faction: Option<u8>, at: Pos, now: u64) {
        self.add_corpse(name.to_owned(), Origin::Raider, true, faction, at, now);
    }

    /// A free floor cell for a body that fell at `at` (it may have died in the air).
    fn corpse_cell(w: &dyn World, at: Pos) -> Option<Pos> {
        [0, -1, -2, -3, 1].iter().find_map(|dy| super::spill_cell(w, [at[0], at[1] + dy, at[2]]))
    }

    /// Lays the blocks of corpses that have none, re-lays ones the world lost, takes away the blocks of
    /// removed records. Cheap: it only walks the corpses that need work.
    pub(crate) fn corpse_pass(&mut self, w: &mut dyn World) {
        for at in std::mem::take(&mut self.rt.revival_bursts) {
            w.revival_burst(at);
        }
        // A pickup that left the block standing never happened.
        for id in std::mem::take(&mut self.rt.corpse_lifted) {
            if let Some(c) = self.corpses.iter_mut().find(|c| c.id == id && c.held_by.is_some()) {
                if w.block(c.pos).id() == Some(BLOCK) {
                    c.held_by = None;
                    c.placed = true;
                }
            }
        }
        for (id, clicked) in std::mem::take(&mut self.rt.corpse_delivered) {
            self.bury_delivered(w, id, clicked);
        }
        // Remains that are gone leave what they wore and held on the ground.
        self.stash_removals();
        for gone in std::mem::take(&mut self.rt.removals) {
            if !gone.placed {
                continue;
            }
            match w.block(gone.pos) {
                BlockView::Unloaded => self.rt.removals.push(gone),
                BlockView::Block { id, .. } if id == BLOCK => {
                    let _ = w.clear_block(gone.pos, BLOCK);
                }
                _ => {}
            }
        }
        self.retry_drops(w);
        let mut laid = 0;
        for k in 0..self.corpses.len() {
            let c = &self.corpses[k];
            if c.placed || self.corpse_aloft(c) || laid >= LAY_PER_TICK {
                continue;
            }
            laid += 1;
            let Some(cell) = Self::corpse_cell(w, c.pos) else { continue };
            if w.spill(cell, BLOCK).is_ok() {
                self.corpses[k].pos = cell;
                self.corpses[k].placed = true;
            }
        }
    }

    /// Every ledger pass: the corpses rot at their room's temperature, the lost remains are removed, and
    /// a few blocks are checked against the world.
    pub(crate) fn step_corpses(&mut self, w: &mut dyn World) {
        let now = w.time();
        self.step_graves(w, now);
        let scale = if self.rt.rot_scale > 0.0 { self.rt.rot_scale as f64 } else { 1.0 };
        for k in 0..self.corpses.len() {
            let (pos, last) = (self.corpses[k].pos, self.corpses[k].last);
            let dt = (now.saturating_sub(last) as f64 * scale) as u64;
            self.corpses[k].last = now;
            let rate = perish::rate(self.temp_at(w, pos).unwrap_or(15.0));
            self.corpses[k].advance(rate, dt);
        }
        let (kept, gone): (Vec<Corpse>, Vec<Corpse>) = std::mem::take(&mut self.corpses).into_iter().partition(|c| !c.gone() || c.held_by.is_some());
        self.corpses = kept;
        self.rt.removals.extend(gone);
        self.body_piles.retain(|&p| w.block(p) == BlockView::Unloaded || !w.items(p, PILE_REACH).is_empty());
        // The world may have lost a block (a player broke it, a chunk edit): lay it again.
        let n = self.corpses.len();
        for j in 0..CHECK_PER_PASS.min(n) {
            let k = (self.rt.corpse_cursor + j) % n;
            let c = &self.corpses[k];
            if !c.placed || self.rt.carried_corpse.contains_key(&c.id) {
                continue;
            }
            match w.block(c.pos) {
                BlockView::Unloaded => {}
                BlockView::Block { id, .. } if id == BLOCK => {}
                _ => self.corpses[k].placed = false,
            }
        }
        if n > 0 {
            self.rt.corpse_cursor = (self.rt.corpse_cursor + CHECK_PER_PASS) % n;
        }
    }

    /// B-4's seam: `viewer` saw an unburied human corpse.
    pub fn observed_corpse(&mut self, viewer: ColonistId, now: u64) {
        self.give_def(viewer, &OBSERVED_CORPSE, now);
    }

    /// `viewer` saw a rotting human corpse.
    pub fn observed_rotting_corpse(&mut self, viewer: ColonistId, now: u64) {
        self.give_def(viewer, &OBSERVED_ROTTING_CORPSE, now);
    }

    fn give_def(&mut self, id: ColonistId, def: &ThoughtDef, now: u64) {
        if let Some(i) = self.index(id) {
            let traits = self.colonists[i].traits.clone();
            self.colonists[i].thoughts.add_def(def, def.raw, now, &traits, None);
        }
    }

    /// The social pass (every [`SOCIAL_EVERY`] ticks, the throttle): over the corpse index, each awake
    /// colonist who can see and is within [`OBSERVE_RADIUS`] of an unburied human corpse feels it, once
    /// per [`OBSERVE_EVERY`] per corpse; a colonist within reach of a rotting corpse smells it.
    pub(crate) fn observe_corpses(&mut self, w: &dyn World, now: u64) {
        let live: Vec<u32> = self.corpses.iter().map(|c| c.id).collect();
        self.rt.corpse_seen.retain(|(_, c), _| live.contains(c));
        if self.corpses.is_empty() && self.rt.rotting_animals.is_empty() {
            return;
        }
        let rate_at = |camp: &Camp, p: Pos| perish::rate(camp.temp_at(w, p).unwrap_or(15.0));
        let stinking: Vec<(Pos, bool)> = self
            .corpses
            .iter()
            .filter(|c| c.placed && c.stage() == Stage::Rotting && !self.rt.carried_corpse.contains_key(&c.id) && rate_at(self, c.pos) > 0.0)
            .map(|c| (c.pos, true))
            .chain(self.rt.rotting_animals.iter().map(|p| (*p, true)))
            .collect();
        let room_of = |camp: &Camp, p: Pos| camp.rt.rooms.room_at(p).map(|r| (r.building, r.min));
        let mut seen: Vec<(ColonistId, bool, u32)> = Vec::new();
        let mut smells: Vec<(ColonistId, usize)> = Vec::new();
        for c in self.colonists.iter().filter(|c| c.prisoner.is_none()) {
            let Some(pos) = w.colonist_pos(c.id).map(block_of) else { continue };
            let sees = !c.asleep && c.capacities().sight > 0.0;
            for corpse in self.corpses.iter().filter(|k| k.placed && k.human && k.stage() != Stage::Dessicated && !self.rt.carried_corpse.contains_key(&k.id)) {
                if sees && within(pos, corpse.pos, OBSERVE_RADIUS) && self.rt.corpse_seen.get(&(c.id, corpse.id)).is_none_or(|t| now >= t + OBSERVE_EVERY || now < *t) {
                    seen.push((c.id, corpse.stage() == Stage::Rotting, corpse.id));
                }
            }
            let mine = room_of(self, pos);
            let n = stinking.iter().filter(|(p, _)| stinks(pos, *p, mine.is_some() && mine == room_of(self, *p))).count();
            if n > 0 {
                smells.push((c.id, n));
            }
        }
        for (id, rotting, corpse) in seen {
            self.rt.corpse_seen.insert((id, corpse), now);
            if rotting {
                self.observed_rotting_corpse(id, now);
            } else {
                self.observed_corpse(id, now);
            }
        }
        for (id, n) in smells {
            if n >= AWFUL_AT {
                self.give_def(id, &AWFUL_ROT_STINK, now);
            } else if let Some(i) = self.index(id) {
                let key = super::part_spoil::ROT_STINK.key;
                self.colonists[i].thoughts.add_raw(key, ROT_STINK_RAW, STINK_SPAN, 1, DEFAULT_MULT, now, None);
            }
        }
    }

    // ---------------------------------------------------------------- burial

    /// The graveyard huts with an Undertaker, as (workplace, its named-grave spots).
    fn graveyards(&self) -> impl Iterator<Item = (u32, &Vec<(Pos, u8)>)> {
        self.workplaces
            .iter()
            .filter(|p| p.building_id() == "graveyard" && super::modules::enabled(self, p.id))
            .filter(|p| self.colonists.iter().any(|c| c.workplace == Some(p.id) && c.prisoner.is_none()))
            .filter_map(|p| self.grave_spots.get(&p.id).map(|s| (p.id, s)))
    }

    /// Whether `c` is the Undertaker of the graveyard that has the spot `to`.
    pub(crate) fn undertakes(&self, c: ColonistId, to: Pos) -> bool {
        let Some(wp) = self.index(c).and_then(|i| self.colonists[i].workplace) else { return false };
        self.grave_spots.get(&wp).is_some_and(|s| s.iter().any(|(p, _)| *p == to))
    }

    /// The graveyard spot at `p`, when it is one: its hut and facing.
    pub fn spot_at(&self, p: Pos) -> Option<(u32, u8)> {
        self.grave_spots.iter().find_map(|(hut, s)| s.iter().find(|(q, _)| *q == p).map(|(_, f)| (*hut, *f)))
    }

    /// The burial whose grave stands at `p` (the latest, where a broken gravestone's spot was used again).
    pub fn burial_at(&self, p: Pos) -> Option<&Burial> {
        self.burials.iter().rev().find(|b| b.grave == p)
    }

    /// For each human corpse lying about, colonists first: a free spot of a graveyard with an Undertaker
    /// (his job), else a free grave block, else a corpse in a room is carried out to a dump cell outside
    /// the camp. Corpses in a freezer room stay (the morgue's job).
    pub(crate) fn plan_burials(&self, w: &dyn World, board: &mut Vec<Job>) {
        let claimed = |id: u32| {
            self.rt.claims.keys().find_map(|k| match k {
                JobKey::Bury { corpse, to } | JobKey::Undertake { corpse, to } if *corpse == id => Some(*to),
                _ => None,
            })
        };
        // Cells another claimed run is heading for.
        let heading: Vec<Pos> = self.rt.claims.keys().filter_map(|k| if let JobKey::Bury { to, .. } | JobKey::Undertake { to, .. } = k { Some(*to) } else { None }).collect();
        let mut taken: Vec<Pos> = self.burials.iter().map(|b| b.grave).collect();
        // A graveyard spot is free while no gravestone stands there (MineColonies).
        let mut spots: Vec<Pos> = self.graveyards().flat_map(|(_, s)| s.iter().map(|(p, _)| *p)).filter(|p| w.block(*p) == BlockView::Air && !heading.contains(p)).collect();
        let mut lying: Vec<&Corpse> = self.corpses.iter().filter(|c| c.placed && c.human && !c.exhumed && c.ops.is_empty() && !self.rt.carried_corpse.contains_key(&c.id) && !(self.wants_strip(c) && self.has_stripper())).collect();
        lying.sort_by_key(|c| (c.origin != Origin::Colonist, c.died, c.id));
        for c in lying {
            if self.temp_at(w, c.pos).is_some_and(|t| t < 0.0) {
                continue;
            }
            let urgent = c.stage() != Stage::Fresh;
            let mine = claimed(c.id);
            let spot = match mine {
                Some(to) => self.spot_at(to).map(|_| to),
                // MineColonies picks a random free spot.
                None if !spots.is_empty() => Some(spots.remove((c.id as usize).wrapping_mul(7919) % spots.len())),
                None => None,
            };
            if let Some(to) = spot {
                board.push(Job { key: JobKey::Undertake { corpse: c.id, to }, at: c.pos, urgent: true, detail: Detail::Bury { to, grave: true } });
                continue;
            }
            let grave = mine.filter(|to| self.rt.graves.contains(to)).or_else(|| self.rt.graves.iter().copied().filter(|g| !taken.contains(g) && !heading.contains(g)).min_by_key(|g| super::manhattan(*g, c.pos)));
            let (to, is_grave) = match grave {
                Some(g) => (g, true),
                None => match self.dump_cell(w, c) {
                    Some(d) => (d, false),
                    None => continue,
                },
            };
            if is_grave {
                taken.push(to);
            }
            board.push(Job { key: JobKey::Bury { corpse: c.id, to }, at: c.pos, urgent, detail: Detail::Bury { to, grave: is_grave } });
        }
    }

    /// Where a corpse with no grave goes: out of its room, a few blocks beyond the camp's edge. `None` when
    /// it already lies outdoors, or no cell there has floor.
    fn dump_cell(&self, w: &dyn World, c: &Corpse) -> Option<Pos> {
        self.rt.rooms.room_at(c.pos)?;
        let far = self.radius + 3;
        let ctr = self.center;
        let (dx, dz) = (c.pos[0] - ctr[0], c.pos[2] - ctr[2]);
        let side = if dx.abs() >= dz.abs() { [if dx < 0 { -1 } else { 1 }, 0] } else { [0, if dz < 0 { -1 } else { 1 }] };
        let at = [ctr[0] + side[0] * far, c.pos[1], ctr[2] + side[1] * far];
        Self::corpse_cell(w, at)
    }

    /// One haul run: the first lifts the corpse (its block comes up), the second, at `to`, buries it in the
    /// grave there or sets it down at the dump.
    pub(crate) fn haul_corpse(&mut self, carrier: ColonistId, w: &mut dyn World, corpse: u32, to: Pos, grave: bool, now: u64) -> Result<bool, super::Reason> {
        let Some(k) = self.corpses.iter().position(|c| c.id == corpse) else { return Ok(true) };
        if self.corpses[k].held_by.is_some() {
            return Err(super::Reason::Refused("carried by a player".into()));
        }
        match self.rt.carried_corpse.get(&corpse).copied() {
            None => {
                if self.corpses[k].placed {
                    if w.block(self.corpses[k].pos).id() == Some(BLOCK) {
                        w.clear_block(self.corpses[k].pos, BLOCK)?;
                    }
                    self.corpses[k].placed = false;
                }
                self.rt.carried_corpse.insert(corpse, carrier);
                Ok(true)
            }
            Some(by) if by != carrier => Err(super::Reason::Refused("carried by someone else".into())),
            Some(_) => {
                self.rt.carried_corpse.remove(&corpse);
                // A graveyard spot takes a named gravestone; a grave block holds one body.
                if grave && (self.spot_at(to).is_some() || w.block(to).id() == Some(GRAVE) && !self.burials.iter().any(|b| b.grave == to)) {
                    self.lay_to_rest(w, k, to, now)?;
                } else {
                    // A dump cell, or the grave was taken meanwhile: it is set down here.
                    self.corpses[k].pos = to;
                    self.corpses[k].placed = false;
                }
                Ok(true)
            }
        }
    }

    /// Buries record `k` at `to`: a graveyard spot gets its named gravestone, a grave block takes it as it stands.
    fn lay_to_rest(&mut self, w: &mut dyn World, k: usize, to: Pos, now: u64) -> Result<(), super::Reason> {
        let named = self.spot_at(to);
        // What was not looted drops beside the grave.
        if self.corpses[k].dressed() {
            self.shed(k, [to[0], to[1] + 1, to[2]], w)?;
        }
        if let Some((_, facing)) = named {
            w.lay_grave(to, facing, &self.corpses[k].name, self.corpses[k].died / DAY)?;
        }
        // A spot whose stone was broken is used again: the body under the old one comes back first.
        self.exhume(to, now);
        let mut c = self.corpses.remove(k);
        if let Some(m) = self.memorials.iter_mut().find(|m| m.name == c.name && m.died == c.died) {
            m.buried = Some(to);
            // One funeral each, however often the body is moved: only one that was held counts.
            if let Some(person) = c.person.filter(|_| c.origin == Origin::Colonist && !m.funeral) {
                self.await_funeral(&c.name, person, to, now);
            }
        }
        self.rt.jail.notes.push(line!("message.foundry_settlements.buried", "%s was laid to rest.", c.name.clone()));
        c.pos = to;
        c.placed = false;
        c.exhumed = false;
        c.ops.clear();
        self.burials.push(Burial { name: c.name.clone(), grave: to, died: c.died, buried: now, hut: named.map(|n| n.0), body: Some(Box::new(c)) });
        // Only the latest graves keep their body, so saves stay bounded.
        if self.burials.iter().filter(|b| b.body.is_some()).count() > MAX_CORPSES {
            if let Some(oldest) = self.burials.iter_mut().find(|b| b.body.is_some()) {
                oldest.body = None;
            }
        }
        Ok(())
    }

    /// The body buried at `grave` comes back as it was laid to rest; the next pass lays it beside the grave.
    fn exhume(&mut self, grave: Pos, now: u64) -> bool {
        let Some(k) = self.burials.iter().rposition(|b| b.grave == grave && b.body.is_some()) else { return false };
        let Some(mut body) = self.burials.remove(k).body else { return false };
        body.placed = false;
        body.last = now;
        body.exhumed = true;
        if let Some(m) = self.memorials.iter_mut().find(|m| m.name == body.name && m.died == body.died) {
            m.buried = None;
        }
        self.rt.jail.notes.push(line!("message.foundry_settlements.exhumed", "%s was dug up.", body.name.clone()));
        self.corpses.push(*body);
        true
    }

    /// A broken grave block or gravestone gives its body back.
    fn step_graves(&mut self, w: &dyn World, now: u64) {
        let open: Vec<Pos> = self
            .burials
            .iter()
            .filter(|b| b.body.is_some())
            .map(|b| b.grave)
            .filter(|&p| match w.block(p) {
                BlockView::Unloaded => false,
                BlockView::Air => true,
                BlockView::Block { id, .. } => id != GRAVE && id != NAMED_GRAVE,
            })
            .collect();
        for grave in open {
            self.exhume(grave, now);
        }
    }

    /// A player set the body down on `clicked`: on a free grave block, or in or on a graveyard hut, it is buried.
    fn bury_delivered(&mut self, w: &mut dyn World, corpse: u32, clicked: Pos) {
        let Some(k) = self.corpses.iter().position(|c| c.id == corpse && c.placed && !self.corpse_aloft(c)) else { return };
        let at = self.corpses[k].pos;
        let free_grave = w.block(clicked).id() == Some(GRAVE) && !self.burials.iter().any(|b| b.grave == clicked);
        let to = if free_grave {
            clicked
        } else {
            let hut = self
                .workplaces
                .iter()
                .filter(|p| p.building_id() == "graveyard")
                .find(|p| [at, clicked].iter().any(|q| self.building_at(*q) == Some(p.origin)));
            let Some(spots) = hut.and_then(|p| self.grave_spots.get(&p.id)) else { return };
            let Some((spot, _)) = spots.iter().find(|(p, _)| *p == at || w.block(*p) == BlockView::Air) else {
                let name = self.corpses[k].name.clone();
                self.rt.jail.notes.push(line!("message.foundry_settlements.graveyard_full", "The graveyard has no free grave for %s.", name));
                return;
            };
            *spot
        };
        let now = w.time();
        if self.lay_to_rest(w, k, to, now).is_ok() && at != to && w.block(at).id() == Some(BLOCK) {
            let _ = w.clear_block(at, BLOCK);
        }
    }

    /// A carrier gave up the job (or went away): the corpse is laid down again where it was lifted.
    pub(crate) fn drop_corpse(&mut self, corpse: u32) {
        self.rt.carried_corpse.remove(&corpse);
    }
}
