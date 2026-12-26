//! TS4: body parts are carried as items and placed as blocks (never stored in a container), they spoil
//! while held, and food spoils in Sims' hands and in players' inventories.
//!
//! One number, `rot` (0..1, the fraction of the 4-day part life used; [`PART_ROT_DAYS`] = `body::ROT_DAYS`),
//! lives where the part is: on the stack (held by a player), on the Sim (`Colonist.hand`) or in the camp-
//! independent placed-part ledger ([`PartBook`], the block cannot carry data). `PartItem.age_days` is
//! derived from it (`rot * 4`), never a second source.
//!
//! Numbers (all **Foundry choices**, the wiki has none for loose organs): a held part rots at
//! [`HELD_PART_MULT`] = 4x (life one day) unless its holder stands in a freezer room; a placed part rots at
//! `perish::rate(room temperature)` (open air never preserves); player food rots at [`PLAYER_FOOD_MULT`] =
//! 0.25 of a Sim's rate. The rot lives of food are TS2's (wiki Food rows).
//!
//! Pure here; the camp's passes are the `impl Camp` at the end, the engine's are `engine::part_block`.

use super::body::{Condition, Kind, PartItem};
use super::camp::Camp;
use super::perish::{self, rate, DAY};
use super::thoughts::ThoughtDef;
use super::{ColonistId, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Ids of the 15 placed-part blocks start with this (`placed_part_<kind>`).
pub const BLOCK_PREFIX: &str = "foundry_settlements:placed_part_";
/// The part item ids start with this.
pub const ITEM_PREFIX: &str = "foundry_settlements:part_";
/// A held part rots this many times faster than a placed one at rate 1 (life one day).
pub const HELD_PART_MULT: f32 = 4.0;
/// Days a part takes to rot at rate 1 (= `body::ROT_DAYS`).
pub const PART_ROT_DAYS: f32 = perish::PART_ROT_DAYS;
/// The rate of a player's food against a Sim's (owner order 3: the timer is 4x longer for players).
pub const PLAYER_FOOD_MULT: f32 = 0.25;
/// A player is told at this much rot (stale) and at [`WARN_LATE`].
pub const WARN_HALF: f32 = 0.5;
pub const WARN_LATE: f32 = 0.85;
/// A stack that was not settled by a pass catches up at most this many ticks (the vanilla item despawn).
pub const STAMP_CAP: u64 = 6000;
/// A food stack's stamp catches up at most this long (ten days): the stamp of food is written only when its
/// rounded rot changes, which at a cold rate is rarely.
pub const FOOD_STAMP_CAP: u64 = 240_000;
/// The component of a food stack in a player's inventory (`rot`, `stamp`, `rate` as floats and a long).
pub const SPOIL_COMPONENT: &str = "foundry_settlements:spoil";
/// Ticks between passes (the TS2 pass).
pub const PASS: u64 = 120;
/// Placed parts one world keeps (`Rules.max_placed_parts` default).
pub const MAX_PLACED: usize = 256;
/// Outdoor temperature where the world has no climate.
pub const FALLBACK_C: f32 = 15.0;
/// A rotten part stinks at this share of a stinking undead corpse (B-corpses-2 weight 1.0).
pub const STINK_STRENGTH: f32 = 0.25;
/// Blocks within which a rotten part is smelled by a colonist, and the radius where it is at full strength.
pub const STINK_RADIUS: f64 = 8.0;
pub const STINK_FULL: f64 = 3.0;
/// A part must be at most this rotten to be fitted (the walk and the 45 s operation add up to 0.07).
pub const INSTALL_MAX_ROT: f32 = 0.9;
/// Beauty and cleanliness a rotten placed part costs a room (RM3-wiring rows).
pub const ROTTEN_BEAUTY: f32 = -10.0;
pub const ROTTEN_CLEANLINESS: f32 = -2.0;
/// The pseudo block id a rotten placed part reads as in room scans (beauty, cleanliness, classification).
pub const ROTTEN_BLOCK: &str = "foundry_settlements:placed_part_rotten";

/// "Carrying rotten remains": raw -3 for half a day while a Sim holds a rotten part.
pub const CARRYING_ROT: ThoughtDef = ThoughtDef {
    key: "carrying_rot",
    lang: "thought.foundry_settlements.carrying_rot",
    en: "Carrying rotten remains",
    raw: -3,
    span: super::thoughts::DAY / 2,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

/// "Rot stink": a rotten part within [`STINK_RADIUS`] blocks, raw -10 at full strength scaled by
/// [`STINK_STRENGTH`] and by distance (the B-corpses-2 concentration model is not in this build, so one
/// colonist-side thought stands in; it reads [`stink_sources`]).
pub const ROT_STINK: ThoughtDef = ThoughtDef {
    key: "rot_stink",
    lang: "thought.foundry_settlements.rot_stink",
    en: "Rot stink",
    raw: -3,
    span: super::thoughts::DAY / 2,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

/// Whether `item` is one of the natural part items (the ones no container takes).
pub fn is_loose_part(item: &str) -> bool {
    super::body::natural_part_items().contains(&item)
}

/// The placed block of a part item (`part_heart` -> `placed_part_heart`).
pub fn block_of_item(item: &str) -> Option<String> {
    is_loose_part(item).then(|| format!("{BLOCK_PREFIX}{}", item.strip_prefix(ITEM_PREFIX).unwrap_or(item)))
}

/// The part item a placed block is (`placed_part_heart` -> `part_heart`).
pub fn item_of_block(block: &str) -> Option<String> {
    let kind = block.strip_prefix(BLOCK_PREFIX)?;
    let item = format!("{ITEM_PREFIX}{kind}");
    is_loose_part(&item).then_some(item)
}

/// Whether `id` is a placed-part block (or the rotten pseudo id).
pub fn is_part_block(id: &str) -> bool {
    id.starts_with(BLOCK_PREFIX)
}

/// The kind a part item or block stands for.
pub fn kind_of(id: &str) -> Option<Kind> {
    let item = if is_part_block(id) { item_of_block(id)? } else { id.to_owned() };
    Kind::of_item(&item)
}

// ----------------------------------------------------------------------------------------- the clock

/// Where a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// A player's inventory, or an item entity on the ground (it settles lazily).
    HeldPlayer,
    /// A Sim's hand.
    HeldSim,
    /// A block in the world.
    Placed,
}

/// What decides a part's rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartCtx {
    pub w: Where,
    /// The holder (or the block) is in a roofed room below 0 C.
    pub in_freezer_room: bool,
    /// The room's temperature, if it lies in one.
    pub room_c: Option<f32>,
    /// The outdoor temperature (15 where the world has no climate).
    pub out_c: f32,
    /// A placed part on top of an active ice box.
    pub on_cold_shelf: bool,
}

impl PartCtx {
    pub fn new(w: Where) -> PartCtx {
        PartCtx { w, in_freezer_room: false, room_c: None, out_c: FALLBACK_C, on_cold_shelf: false }
    }
}

/// The share of the rate-1 clock a part runs at: 0 in a freezer, [`HELD_PART_MULT`] in warm hands (cold
/// air does not help), the room's `perish::rate` for a placed part, 1 in the open.
pub fn part_rate(c: &PartCtx) -> f32 {
    match c.w {
        Where::HeldPlayer | Where::HeldSim => {
            if c.in_freezer_room { 0.0 } else { HELD_PART_MULT }
        }
        Where::Placed => {
            if c.on_cold_shelf || c.in_freezer_room {
                0.0
            } else {
                match c.room_c {
                    Some(t) => rate(t),
                    None => rate(c.out_c.max(10.0)),
                }
            }
        }
    }
}

/// `rot` after `dt` ticks at `rate` (not clamped: the condition clamps).
pub fn part_advance(rot: f32, rate: f32, dt: u64) -> f32 {
    rot + rate * dt as f32 / (PART_ROT_DAYS * DAY)
}

/// The rate of a player's food: TS2's curve at the temperature times 0.25; 0 in a freezer room and when the
/// rule is off.
pub fn food_rate_player(temp_c: f32, in_freezer_room: bool, rule_on: bool) -> f32 {
    if !rule_on || in_freezer_room { 0.0 } else { rate(temp_c) * PLAYER_FOOD_MULT }
}

/// `rot` of a food item after `dt` ticks at `rate`.
pub fn food_advance(rot: f32, days: f32, rate: f32, dt: u64) -> f32 {
    rot + rate * dt as f32 / (days * DAY)
}

/// The stored value of a food stack's `rot` (two stacks that round alike merge).
pub fn round_rot(rot: f32) -> f32 {
    (rot * 100.0).round() / 100.0
}

/// The part's stage by `rot` (the thresholds of `PartItem::condition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Fresh,
    Stale,
    Rotten,
}

pub fn stage(rot: f32) -> Stage {
    if rot >= 1.0 {
        Stage::Rotten
    } else if rot >= 0.5 {
        Stage::Stale
    } else {
        Stage::Fresh
    }
}

impl Stage {
    /// The blockstate value.
    pub fn name(self) -> &'static str {
        match self {
            Stage::Fresh => "fresh",
            Stage::Stale => "stale",
            Stage::Rotten => "rotten",
        }
    }

    pub fn condition(self) -> Condition {
        match self {
            Stage::Fresh => Condition::Fresh,
            Stage::Stale => Condition::Stale,
            Stage::Rotten => Condition::Rotten,
        }
    }
}

/// The part item a rot value stands for (BP2's view of it).
pub fn part_item(item: &str, hp: f32, rot: f32) -> PartItem {
    PartItem { item: item.to_owned(), hp: hp.clamp(0.0, 1.0), age_days: rot.max(0.0) * PART_ROT_DAYS }
}

/// The rot a BP2 age stands for.
pub fn rot_of_age(age_days: f32) -> f32 {
    (age_days / PART_ROT_DAYS).max(0.0)
}

/// Ticks until a part with `rot` rots at `rate` (None: it does not rot).
pub fn ticks_left(rot: f32, rate: f32) -> Option<u64> {
    (rate > 0.0).then(|| (((1.0 - rot).max(0.0)) * PART_ROT_DAYS * DAY / rate) as u64)
}

/// Ticks until a food stack of `days` life with `rot` rots at `rate` (None: it does not).
pub fn food_ticks_left(rot: f32, days: f32, rate: f32) -> Option<u64> {
    (rate > 0.0).then(|| (((1.0 - rot).max(0.0)) * days * DAY / rate) as u64)
}

/// "0.5 days" from 2400 ticks up, else "N min" (minutes rounded up, at least 1).
pub fn spoil_text(ticks_left: u64) -> String {
    if ticks_left >= 2400 {
        format!("{:.1} days", ticks_left as f32 / DAY)
    } else {
        format!("{} min", ticks_left.div_ceil(1200).max(1))
    }
}

/// [`spoil_text`] as a translatable line.
pub fn spoil_line(ticks_left: u64) -> Line {
    if ticks_left >= 2400 {
        line!("tooltip.foundry_settlements.span_days", "%s days", format!("{:.1}", ticks_left as f32 / DAY))
    } else {
        line!("tooltip.foundry_settlements.span_min", "%s min", ticks_left.div_ceil(1200).max(1))
    }
}

/// Whether a spoil line is red (under 0.1 day).
pub fn urgent(ticks_left: u64) -> bool {
    ticks_left < 2400
}

/// The tooltip line of a part stack: `(line, urgent)`. `held`: in a player's hands or inventory.
pub fn part_tooltip(rot: f32, rate: f32, held: bool) -> (Line, bool) {
    if rot >= 1.0 {
        return (line!("tooltip.foundry_settlements.spoil_rotten", "Rotten"), true);
    }
    match ticks_left(rot, rate) {
        None => (line!("tooltip.foundry_settlements.spoil_frozen", "Frozen: does not spoil"), false),
        Some(t) if held => (line!("tooltip.foundry_settlements.spoil_in_fast", "Spoils in %s (carried: 4x faster)", spoil_line(t)), urgent(t)),
        Some(t) => (line!("tooltip.foundry_settlements.spoil_in", "Spoils in %s", spoil_line(t)), urgent(t)),
    }
}

/// The tooltip line of a food stack: `(line, urgent)`; `rate` already includes [`PLAYER_FOOD_MULT`].
pub fn food_tooltip(rot: f32, days: f32, rate: f32) -> (Line, bool) {
    match food_ticks_left(rot, days, rate) {
        None => (line!("tooltip.foundry_settlements.spoil_cold_food", "Kept fresh by the cold"), false),
        Some(t) => (line!("tooltip.foundry_settlements.spoil_in_food", "Spoils in %s", spoil_line(t)), urgent(t)),
    }
}

/// What Jade shows over a placed part: its state and, unless frozen or rotten, whether it is spoiling.
pub fn jade_lines(name: &str, rot: f32, rate: f32) -> Vec<Line> {
    if rot >= 1.0 {
        return vec![line!("message.foundry_settlements.jade_part_rotten", "%s: rotten", name)];
    }
    match ticks_left(rot, rate) {
        None => vec![line!("message.foundry_settlements.jade_part_frozen", "%s: frozen, does not spoil", name)],
        Some(t) => vec![
            line!("message.foundry_settlements.jade_part", "%s: spoils in %s", name, spoil_line(t)),
            line!("message.foundry_settlements.jade_part_warm", "Not in a freezer: spoiling"),
        ],
    }
}

/// What Jade shows over a Sim that carries a part.
pub fn jade_carrying(item: &str, rot: f32, rate: f32) -> Line {
    let name = crate::core::Arg::item(item);
    match ticks_left(rot, rate).filter(|_| rot < 1.0) {
        Some(t) => line!("message.foundry_settlements.jade_carrying_part", "Carrying %s (%s)", name.clone(), spoil_line(t)),
        None if rot >= 1.0 => line!("message.foundry_settlements.jade_carrying_part", "Carrying %s (%s)", name.clone(), line!("tooltip.foundry_settlements.spoil_rotten", "Rotten")),
        None => line!("message.foundry_settlements.jade_carrying_part", "Carrying %s (%s)", name.clone(), line!("tooltip.foundry_settlements.spoil_frozen", "Frozen: does not spoil")),
    }
}

/// A player's one-time warning on a part: at stale, at late, at rotten (each once per part per carry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warn {
    Half,
    Late,
    Spoiled,
}

/// The warnings crossed going from `before` to `after`.
pub fn warnings(before: f32, after: f32) -> Vec<Warn> {
    let mut out = Vec::new();
    for (at, w) in [(WARN_HALF, Warn::Half), (WARN_LATE, Warn::Late), (1.0, Warn::Spoiled)] {
        if before < at && after >= at {
            out.push(w);
        }
    }
    out
}

/// Whether a part counts as a stink source and its strength.
pub fn stink_strength(rot: f32) -> f32 {
    if rot >= 1.0 { STINK_STRENGTH } else { 0.0 }
}

/// The stink a colonist at distance `d` blocks (0..) from a rotten part smells: 1 within [`STINK_FULL`],
/// linear to 0 at [`STINK_RADIUS`], times the strength.
pub fn stink_at(strength: f32, d: f64) -> f32 {
    if strength <= 0.0 || d >= STINK_RADIUS {
        return 0.0;
    }
    let fall = if d <= STINK_FULL { 1.0 } else { ((STINK_RADIUS - d) / (STINK_RADIUS - STINK_FULL)) as f32 };
    strength * fall
}

// ------------------------------------------------------------------------------------ what holds a part

/// A part in a Sim's hand: the item, its health share, its rot and when it was last settled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldPart {
    pub item: String,
    pub hp: f32,
    pub rot: f32,
    #[serde(default)]
    pub stamp: u64,
}

impl HeldPart {
    pub fn new(item: &str, hp: f32, rot: f32, now: u64) -> HeldPart {
        HeldPart { item: item.to_owned(), hp, rot, stamp: now }
    }
}

/// A part standing as a block: the camp-independent ledger row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedPart {
    pub pos: Pos,
    pub item: String,
    pub hp: f32,
    pub rot: f32,
    /// When it was last settled.
    pub last: u64,
    #[serde(default)]
    pub owner: Option<u128>,
}

impl PlacedPart {
    pub fn held(&self, now: u64) -> HeldPart {
        HeldPart { item: self.item.clone(), hp: self.hp, rot: self.rot, stamp: now }
    }
}

/// Why a part could not be placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookError {
    /// The cap of placed parts is reached.
    Full,
    /// A part already stands there.
    Taken,
}

/// The world's placed parts, saved with the level (older saves load empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartBook {
    #[serde(default)]
    pub parts: Vec<PlacedPart>,
}

impl PartBook {
    pub fn at(&self, pos: Pos) -> Option<&PlacedPart> {
        self.parts.iter().find(|p| p.pos == pos)
    }

    pub fn add(&mut self, part: PlacedPart, cap: usize) -> Result<(), BookError> {
        if self.at(part.pos).is_some() {
            return Err(BookError::Taken);
        }
        if self.parts.len() >= cap {
            return Err(BookError::Full);
        }
        self.parts.push(part);
        Ok(())
    }

    pub fn remove(&mut self, pos: Pos) -> Option<PlacedPart> {
        let i = self.parts.iter().position(|p| p.pos == pos)?;
        Some(self.parts.remove(i))
    }

    /// Settles the row at `pos` up to `now` at `rate`; the new stage.
    pub fn settle(&mut self, pos: Pos, rate: f32, now: u64) -> Option<Stage> {
        let p = self.parts.iter_mut().find(|p| p.pos == pos)?;
        let dt = now.saturating_sub(p.last);
        p.last = now;
        p.rot = part_advance(p.rot, rate, dt);
        Some(stage(p.rot))
    }
}

/// What a stack-held part settles to after `dt` ticks (the player pass and the lazy settle): the new
/// rot. `dt` of a stamped stack is capped by [`STAMP_CAP`].
pub fn settle_held(rot: f32, rate: f32, dt: u64) -> f32 {
    part_advance(rot, rate, dt)
}

/// The ticks a stack that was not settled by a pass catches up: `min(now - stamp, STAMP_CAP)`.
pub fn lazy_dt(now: u64, stamp: u64) -> u64 {
    now.saturating_sub(stamp).min(STAMP_CAP)
}

/// The ticks a food stack catches up (see [`FOOD_STAMP_CAP`]); a player's first pass of a session counts one
/// pass only (the time offline never rots).
pub fn lazy_dt_food(now: u64, stamp: u64, first_pass: bool) -> u64 {
    if first_pass { PASS.min(now.saturating_sub(stamp)) } else { now.saturating_sub(stamp).min(FOOD_STAMP_CAP) }
}

/// Where a Sim fetches a part from and the source a freezer move takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PartSource {
    /// A placed block.
    Block(Pos),
    /// A Sim's hand (only that Sim may do the move).
    Hand(ColonistId),
}

/// Blocks a part may not stand on: no sturdy full top face. The check of the world is the block's own
/// survival (snow template); the camp's cell search uses this to avoid planning impossible moves.
pub fn sturdy_top(id: &str) -> bool {
    let s = super::short(id);
    if is_part_block(id) || super::hazard(id) {
        return false;
    }
    const NO: [&str; 22] = [
        "fence", "wall", "hopper", "lantern", "chain", "bars", "door", "trapdoor", "carpet", "bed", "snow", "torch", "pane", "sign", "banner", "button", "plate", "rail", "ladder", "vine", "glass_pane", "candle",
    ];
    !NO.iter().any(|n| s.contains(n))
}

// --------------------------------------------------------------------------------------------- the camp

impl Camp {
    /// The part clock's context at `pos` for a part of kind `w`.
    pub fn part_ctx(&self, world: &dyn World, pos: Pos, w: Where) -> PartCtx {
        let out_c = world.climate_at(pos).map(|c| super::temperature::outdoor_c(&c)).unwrap_or(FALLBACK_C);
        self.part_ctx_at(pos, w, out_c)
    }

    /// [`Self::part_ctx`] with the outdoor temperature given (the engine has none to hand: outdoors never
    /// preserves, so any value gives the same rate).
    pub fn part_ctx_at(&self, pos: Pos, w: Where, out_c: f32) -> PartCtx {
        let room_c = self.room_t(pos);
        let below = [pos[0], pos[1] - 1, pos[2]];
        PartCtx {
            w,
            in_freezer_room: room_c.is_some_and(|t| t < 0.0),
            room_c,
            out_c,
            on_cold_shelf: w == Where::Placed && self.freezer.at(below).is_some_and(super::icebox::IceBox::cold),
        }
    }

    /// Whether `pos` is inside one of this camp's rooms.
    pub fn in_rooms(&self, pos: Pos) -> bool {
        self.room_t(pos).is_some() || self.rt.rooms.room_at(pos).is_some()
    }

    /// The rate a part at `pos` runs at (see [`part_rate`]).
    pub fn part_rate_at(&self, world: &dyn World, pos: Pos, w: Where) -> f32 {
        part_rate(&self.part_ctx(world, pos, w))
    }

    /// Free freezer cells: air with a sturdy top below, in a room below 0 C, and the cell above an active ice
    /// box. Cells the claimed moves already go to are left out. Nearest `near` first.
    pub fn freezer_cells(&self, w: &dyn World, near: Pos) -> Vec<Pos> {
        let taken: Vec<Pos> = self.rt.claims.keys().filter_map(|k| if let super::jobs::JobKey::ChillPart { to, .. } = k { Some(*to) } else { None }).collect();
        let mut cells: Vec<Pos> = Vec::new();
        for room in self.rt.rooms.rooms.iter().filter(|r| r.t_c.is_some_and(|t| t < 0.0)) {
            for &c in room.cells.iter() {
                if taken.contains(&c) || w.block(c) != super::BlockView::Air {
                    continue;
                }
                let below = [c[0], c[1] - 1, c[2]];
                if matches!(w.block(below), super::BlockView::Block { ref id, .. } if sturdy_top(id)) {
                    cells.push(c);
                }
            }
        }
        for b in self.freezer.boxes.iter().filter(|b| b.cold()) {
            let c = [b.pos[0], b.pos[1] + 1, b.pos[2]];
            if !taken.contains(&c) && w.block(c) == super::BlockView::Air {
                cells.push(c);
            }
        }
        cells.sort_by_key(|c| (super::manhattan(*c, near), *c));
        cells.dedup();
        cells
    }

    /// The TS4 pass (every [`PASS`] ticks): hands, hauled food, smell.
    pub(crate) fn step_parts(&mut self, w: &mut dyn World, now: u64) {
        if self.rt.last_parts.is_some_and(|t| now >= t && now < t + PASS) {
            return;
        }
        self.rt.last_parts = Some(now);
        self.step_hands(w, now);
        self.step_carry(w, now);
        self.stink_pass(w, now);
    }

    /// The stages of a move of a part to the freezer cell `to`.
    pub(crate) fn stage_chill_part(&self, from: PartSource, to: Pos, w: &dyn World, stages: &mut Vec<super::jobs::Stage>) -> Result<(), super::Reason> {
        use super::jobs::{Action as Act, Stage};
        if w.block(to) != super::BlockView::Air {
            return Err(super::Reason::Refused("the freezer cell is taken".into()));
        }
        match from {
            PartSource::Block(pos) => {
                if !w.placed_parts().iter().any(|p| p.pos == pos) {
                    return Err(super::Reason::Refused("the part is gone".into()));
                }
                stages.push(Stage::new(pos, Act::TakePart { pos }));
            }
            PartSource::Hand(id) => {
                if self.index(id).and_then(|i| self.colonists[i].hand.as_ref()).is_none() {
                    return Err(super::Reason::Refused("nothing in the hand".into()));
                }
            }
        }
        stages.push(Stage::new(to, Act::PlacePart { pos: to }));
        Ok(())
    }

    /// Picks the placed part at `pos` up into colonist `i`'s hand.
    pub(crate) fn do_take_part(&mut self, i: usize, w: &mut dyn World, pos: Pos, now: u64) -> Result<bool, super::Reason> {
        if self.colonists[i].hand.is_some() {
            return Err(super::Reason::Refused("the hand is full".into()));
        }
        let id = self.colonists[i].id;
        let mut part = w.take_part(id, pos)?;
        part.stamp = now;
        self.colonists[i].hand = Some(part);
        Ok(true)
    }

    /// Sets the part in colonist `i`'s hand down at `pos`.
    pub(crate) fn do_place_part(&mut self, i: usize, w: &mut dyn World, pos: Pos, now: u64) -> Result<bool, super::Reason> {
        let id = self.colonists[i].id;
        let Some(mut part) = self.colonists[i].hand.take() else { return Ok(true) };
        part.stamp = now;
        if let Err(e) = w.place_part(id, pos, &part) {
            self.colonists[i].hand = Some(part);
            return Err(e);
        }
        Ok(true)
    }

    /// The camp's pass over Sims' hands (every [`PASS`] ticks): hands rot, a rotten part in a hand is a thought.
    pub(crate) fn step_hands(&mut self, w: &mut dyn World, now: u64) {
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            let Some(mut hand) = self.colonists[i].hand.take() else { continue };
            let pos = w.colonist_pos(id).map(super::camp::block_of);
            let rate = pos.map_or(HELD_PART_MULT, |p| self.part_rate_at(w, p, Where::HeldSim));
            let dt = now.saturating_sub(hand.stamp).min(PASS * 5);
            hand.stamp = now;
            hand.rot = settle_held(hand.rot, rate, dt);
            if hand.rot >= 1.0 {
                let traits = self.colonists[i].traits.clone();
                if !self.colonists[i].thoughts.list.iter().any(|t| t.key == CARRYING_ROT.key && t.until > now) {
                    self.colonists[i].thoughts.add(&CARRYING_ROT, now, &traits);
                }
            }
            self.colonists[i].hand = Some(hand);
        }
    }

    /// The rotten parts of this camp as `(pos, strength)`: the placed ones the world lists and the ones in
    /// Sims' hands. B-corpses-2's stink model reads this.
    pub fn stink_sources(&self, w: &dyn World) -> Vec<(Pos, f32)> {
        let mut out: Vec<(Pos, f32)> = w.placed_parts().iter().filter(|p| p.rot >= 1.0).map(|p| (p.pos, STINK_STRENGTH)).collect();
        for c in &self.colonists {
            if c.hand.as_ref().is_some_and(|h| h.rot >= 1.0) {
                if let Some(v) = w.colonist_pos(c.id) {
                    out.push((super::camp::block_of(v), STINK_STRENGTH));
                }
            }
        }
        out
    }

    /// Colonists near a rotten part smell it (thought "Rot stink"), once per half day each.
    pub(crate) fn stink_pass(&mut self, w: &dyn World, now: u64) {
        let sources = self.stink_sources(w);
        if sources.is_empty() {
            return;
        }
        for i in 0..self.colonists.len() {
            let Some(v) = w.colonist_pos(self.colonists[i].id) else { continue };
            let smell: f32 = sources.iter().map(|(p, s)| stink_at(*s, super::dist2(v, *p).sqrt())).sum();
            if smell > 0.0 {
                let traits = self.colonists[i].traits.clone();
                if !self.colonists[i].thoughts.list.iter().any(|t| t.key == ROT_STINK.key && t.until > now) {
                    self.colonists[i].thoughts.add(&ROT_STINK, now, &traits);
                }
            }
        }
    }

    /// Food in hauler's hands rots by the haul time (TS4 swaps TS2's "a haul takes no rot time"): each lot
    /// in `rt.carry` advances at the rate of the cell its holder stands in; spoiled food leaves the hands.
    pub(crate) fn step_carry(&mut self, w: &mut dyn World, now: u64) {
        let dt = self.rt.last_carry.filter(|t| now >= *t).map_or(PASS, |t| (now - t).min(PASS * 5));
        self.rt.last_carry = Some(now);
        let scale = if self.rt.rot_scale > 0.0 { self.rt.rot_scale as f64 } else { 1.0 };
        let dt = perish::carry_time((dt as f64 * scale) as u64);
        let who: Vec<ColonistId> = self.rt.carry.keys().copied().collect();
        for id in who {
            let Some(v) = w.colonist_pos(id) else { continue };
            self.trim_carry(id, &w.cargo(id));
            let pos = super::camp::block_of(v);
            let r = rate(self.temp_at(w, pos).unwrap_or(FALLBACK_C));
            let mut spoiled: Vec<(String, u32)> = Vec::new();
            if let Some(items) = self.rt.carry.get_mut(&id) {
                for (item, lots) in items.iter_mut() {
                    let Some(days) = perish::rot_days(item).filter(|_| perish::is_food(item)) else { continue };
                    for l in lots.iter_mut() {
                        l.rot = food_advance(l.rot, days, r, dt);
                    }
                    let n: u32 = lots.iter().filter(|l| l.rot >= 1.0).map(|l| l.n).sum();
                    if n > 0 {
                        lots.retain(|l| l.rot < 1.0);
                        spoiled.push((item.clone(), n));
                    }
                }
                items.retain(|_, l| !l.is_empty());
            }
            for (item, n) in spoiled {
                let mut gone = 0;
                for _ in 0..n {
                    if w.consume(id, &item).is_ok() {
                        gone += 1;
                    }
                }
                self.rt.spoiled += gone;
                self.rt.jail.notes.push(line!("message.foundry_settlements.rot_spoiled", "%s %s spoiled at (%s %s %s).", gone, super::modules::item_name(&item), pos[0], pos[1], pos[2]));
            }
        }
    }

    /// Parts that cannot be stored are never stock: the placed ones the world lists, free of the colony's
    /// stock counts. (`Camp::stock` counts containers only, so this is for Jade and the operations page.)
    pub fn free_parts(&self, w: &dyn World, item: &str, max_rot: f32) -> Vec<PlacedPart> {
        w.placed_parts().into_iter().filter(|p| p.item == item && p.rot <= max_rot && !self.rt.claims.keys().any(|k| matches!(k, super::jobs::JobKey::ChillPart { from: PartSource::Block(b), .. } if *b == p.pos))).collect()
    }
}

#[cfg(test)]
#[path = "tests/part_spoil_tests.rs"]
mod tests;
