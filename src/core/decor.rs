//! RM4: decor by request (MINECOLONIES-PLAN.md). Nothing is placed by itself: a colonist whose
//! bedroom lets them down ASKS, on the request board, for one thing that would lift the room, and the
//! player (or an artist or builder they order) gives it.
//!
//! * **When** - once a game day per colonist ([`DAY`]), a colonist raises at most one open decor
//!   request if (a) their bedroom's impressiveness gives no mood (raw <= 0, the "awful"/"dull" rows of
//!   The colony sim's table), or (b) their "beauty around me" need is below the neutral band, or (c) they have
//!   high expectations: a good mood in a camp whose rooms are worth enough that their bedroom should be
//!   better ([`expected`]). At most [`MAX_OPEN`] decor requests are open at once.
//! * **What** - the kind that raises the room's impressiveness the most per unit of material
//!   ([`Kind`]: sculpture, plant pot, carpet, better bed), using `beauty.rs` values and `rooms::impressiveness`.
//!   A kind the room already has enough of ([`Kind::limit`]) is not asked for again.
//! * **Where** - a free floor cell of the bedroom, away from its door and furniture ([`spot`]); the room
//!   and the cell are kept with the request and shown on the Requests page.
//! * **Fulfilment** - the player places a block of the wanted kind in that room (seen when the room
//!   holds more of an id than when the request was raised), or clicks the request to order it: a
//!   sculpture goes to the sculptors ([`sculpture::order_sculpture_at`]); a pot, carpet or bed to a
//!   builder (a [`Furnish`] order; without a builder the player is told).
//! * **Reward** - thanks in chat and +[`BUMP`] mood (Foundry points: the colony sim's +2 times the camp's
//!   scale of 2, see `room_mood::SCALE`) for [`BUMP_FOR`] ticks (two days). A request not met within
//!   [`EXPIRES`] drops with no penalty.
//!
//! Pure data over [`Camp`]; the modules' tick calls [`tick`], the Requests page calls [`lore`] and
//! [`order_from_click`].

use super::beauty;
use super::camp::Camp;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::line::Line;
use super::mind::BuffKind;
use super::modules::{Reason, Request, RequestKind, RequestSource, RequestStatus, Scope};
use super::room_mood::{SCALE, impressiveness_mood};
use super::rooms::{Role, Room, impressiveness};
use super::sculpture::{self, Material, Size};
use super::{BlockView, ColonistId, Pos, Reason as Stall, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A game day in ticks.
pub const DAY: u64 = 24_000;
/// Open decor requests at once, camp-wide.
pub const MAX_OPEN: usize = 3;
/// A request not met after this long drops.
pub const EXPIRES: u64 = 5 * DAY;
/// After a request ends (met, expired or withdrawn) the colonist waits this long before asking again.
pub const COOLDOWN: u64 = 2 * DAY;
/// The thanks: Foundry mood points (the colony sim +2, doubled by [`SCALE`]) and how long it lasts.
pub const BUMP: i32 = 2 * SCALE;
pub const BUMP_FOR: u64 = 2 * DAY;
/// A "beauty around me" need below this is below the neutral band (35..65).
pub const LOW_NEED: f32 = beauty::NEUTRAL.0;
/// Foundry mood from which a colonist counts as in a good mood.
pub const HIGH_MOOD: i32 = 30;

/// What is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Sculpture,
    PlantPot,
    Carpet,
    Bed,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Sculpture, Kind::PlantPot, Kind::Carpet, Kind::Bed];

    /// The request's `item` field.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Sculpture => "sculpture",
            Kind::PlantPot => "plant_pot",
            Kind::Carpet => "carpet",
            Kind::Bed => "better_bed",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == s)
    }

    /// "a sculpture", for the request's reason (stored untranslated like every [`Reason::Wants`]).
    pub fn english(self) -> &'static str {
        match self {
            Kind::Sculpture => "a sculpture",
            Kind::PlantPot => "a plant pot",
            Kind::Carpet => "a carpet",
            Kind::Bed => "a better bed",
        }
    }

    pub fn phrase(self) -> Line {
        match self {
            Kind::Sculpture => line!("decor.foundry_settlements.sculpture", "a sculpture"),
            Kind::PlantPot => line!("decor.foundry_settlements.plant_pot", "a plant pot"),
            Kind::Carpet => line!("decor.foundry_settlements.carpet", "a carpet"),
            Kind::Bed => line!("decor.foundry_settlements.better_bed", "a better bed"),
        }
    }

    /// Beauty it adds to the room (`beauty.rs`; a better bed swaps one bed for another: none).
    pub fn beauty(self) -> f32 {
        match self {
            Kind::Sculpture => beauty::base_beauty(Size::Small.block()),
            Kind::PlantPot => beauty::base_beauty("minecraft:flower_pot"),
            Kind::Carpet => beauty::base_beauty("minecraft:white_carpet"),
            Kind::Bed => 0.0,
        }
    }

    /// Wealth it adds (`rooms.rs`' placeholder values: a pot or carpet 4, the upgrade of a bed 40;
    /// a sculpture 100).
    pub fn wealth(self) -> f32 {
        match self {
            Kind::Sculpture => 100.0,
            Kind::PlantPot | Kind::Carpet => 4.0,
            Kind::Bed => 40.0,
        }
    }

    /// Material units it costs, to rank "most cheaply": a small wooden sculpture's planks, a pot's
    /// bricks, a carpet's wool, a bed's planks and wool.
    pub fn cost(self) -> u32 {
        match self {
            Kind::Sculpture => sculpture::cost(Size::Small, Material::Wood),
            Kind::PlantPot => 3,
            Kind::Carpet => 2,
            Kind::Bed => 6,
        }
    }

    /// How many of it a room may hold before the colonist stops asking for more.
    pub fn limit(self) -> u32 {
        match self {
            Kind::Sculpture => 1,
            Kind::PlantPot | Kind::Carpet => 2,
            Kind::Bed => u32::MAX,
        }
    }

    /// The item a builder sets down (a sculpture is carved, not placed from stock).
    pub fn item(self) -> Option<&'static str> {
        match self {
            Kind::Sculpture => None,
            Kind::PlantPot => Some("minecraft:flower_pot"),
            Kind::Carpet => Some("minecraft:white_carpet"),
            Kind::Bed => Some("foundry_settlements:single_bed"),
        }
    }

    /// Whether a placed block counts for this kind.
    pub fn matches(self, id: &str) -> bool {
        let name = id.rsplit(':').next().unwrap_or(id);
        match self {
            Kind::Sculpture => Size::of_block(id).is_some(),
            Kind::PlantPot => name == "flower_pot" || name == "decorated_pot" || name.starts_with("potted_"),
            Kind::Carpet => name.ends_with("_carpet"),
            Kind::Bed => name.ends_with("_bed"),
        }
    }
}

/// Why the colonist asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    /// Their bedroom gives no mood.
    Bedroom,
    /// Their beauty need is below neutral.
    Beauty,
    /// They expect better of a rich camp.
    Expects,
}

impl Why {
    pub fn line(self) -> Line {
        match self {
            Why::Bedroom => line!("screen.foundry_settlements.decor_why_bedroom", "Their bedroom does nothing for them"),
            Why::Beauty => line!("screen.foundry_settlements.decor_why_beauty", "They long for something beautiful"),
            Why::Expects => line!("screen.foundry_settlements.decor_why_expects", "They expect better of such a camp"),
        }
    }
}

/// The impressiveness a colonist in a camp whose rooms add up to `wealth` expects of their bedroom
/// (0: no expectations yet). The colony sim's expectations rise with colony wealth the same way.
pub fn expected(wealth: f32) -> f32 {
    match wealth {
        w if w >= 6000.0 => 85.0,
        w if w >= 3000.0 => 65.0,
        w if w >= 1500.0 => 40.0,
        _ => 0.0,
    }
}

/// What one open request keeps beside the board's entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub colonist: ColonistId,
    pub kind: Kind,
    pub why: Why,
    /// The bedroom (its lowest corner) and the free cell the thing should stand in.
    pub room: Pos,
    pub target: Pos,
    /// How many blocks of each matching id the room held when the request was raised.
    pub baseline: BTreeMap<String, u32>,
    pub expires: u64,
    /// A sculptor or builder has been ordered to make it.
    pub ordered: bool,
}

/// A builder's order to set `item` down at `pos` for request `request`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Furnish {
    pub id: u32,
    pub request: u32,
    pub item: String,
    pub pos: Pos,
}

/// The camp's decor asks (saved with its modules).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DecorBook {
    /// Per colonist (id): when they may next be considered.
    pub next_ask: BTreeMap<u32, u64>,
    /// Per request id.
    pub asks: BTreeMap<u32, Ask>,
    pub orders: Vec<Furnish>,
    next_order: u32,
}

// ---------------------------------------------------------------------------------------------
// The rules
// ---------------------------------------------------------------------------------------------

/// Cells a room weighs its beauty over (`rooms.rs`).
fn weight(room: &Room) -> f32 {
    let size = room.floor as f32;
    if size > 40.0 { size } else { 20.0 + size / 2.0 }
}

/// How much `kind` would add to the room's impressiveness.
pub fn gain(room: &Room, kind: Kind) -> f32 {
    let s = &room.stats;
    // Both ends from the formula, so a stale stored value can't skew the comparison.
    let before = impressiveness(s.wealth, s.beauty, s.space, s.cleanliness);
    let after = impressiveness(s.wealth + kind.wealth(), s.beauty + kind.beauty() / weight(room), s.space, s.cleanliness);
    after - before
}

/// Whether the colonist asks, and why: `wealth` is the camp's rooms' wealth. `None`: content.
pub fn why(mood: i32, beauty_need: f32, room: &Room, wealth: f32) -> Option<Why> {
    let i = room.stats.impressiveness;
    if impressiveness_mood(i, true) <= 0 {
        Some(Why::Bedroom)
    } else if beauty_need < LOW_NEED {
        Some(Why::Beauty)
    } else if mood >= HIGH_MOOD && i < expected(wealth) {
        Some(Why::Expects)
    } else {
        None
    }
}

/// The kind that lifts the room most per unit of material, among those the room still has room for
/// (`have`: how many of each it holds) and that have a free spot (`spots`). `None`: nothing helps.
pub fn pick(room: &Room, have: &BTreeMap<Kind, u32>, spots: impl Fn(Kind) -> bool) -> Option<Kind> {
    let mut best: Option<(f32, Kind)> = None;
    for kind in Kind::ALL {
        let n = have.get(&kind).copied().unwrap_or(0);
        // A better bed only makes sense where there is a bed.
        if n >= kind.limit() || (kind == Kind::Bed && n == 0) || !spots(kind) {
            continue;
        }
        let g = gain(room, kind);
        if g <= 0.0 {
            continue;
        }
        let score = g / kind.cost() as f32;
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, kind));
        }
    }
    best.map(|(_, k)| k)
}

/// A free floor cell of `room` for `kind`: not furniture, not beside a door, not in `taken`, and
/// `free` (the world has air there); for a bed one with a free neighbour too. The cell nearest the
/// room's centre wins, ties by position.
pub fn spot(room: &Room, kind: Kind, taken: &[Pos], free: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    let furniture = |p: Pos| room.beds.iter().chain(&room.cots).chain(&room.tables).chain(&room.chairs).chain(&room.rec).chain(&room.cooking).chain(&room.work).chain(&room.shelves).any(|f| *f == p);
    let by_door = |p: Pos| room.doors.iter().any(|d| (d[0] - p[0]).abs() + (d[2] - p[2]).abs() <= 1 && (d[1] - p[1]).abs() <= 1);
    let ok = |p: Pos| {
        room.cells.contains(&p)
            && !room.cells.contains(&[p[0], p[1] - 1, p[2]])
            && room.cells.contains(&[p[0], p[1] + 1, p[2]])
            && !furniture(p)
            && !by_door(p)
            && !taken.contains(&p)
            && free(p)
    };
    let centre = room.centre();
    let mut cells: Vec<Pos> = room.cells.iter().copied().filter(|p| ok(*p)).collect();
    cells.sort_by_key(|p| ((p[0] - centre[0]).abs() + (p[2] - centre[2]).abs(), *p));
    cells.into_iter().find(|p| kind != Kind::Bed || [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| ok([p[0] + d[0], p[1], p[2] + d[1]])))
}

/// How many blocks of each id in `room` count for `kind` (what the world holds now).
fn ids_of(room: &Room, w: &dyn World, kind: Kind) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for p in &room.cells {
        if let BlockView::Block { id, .. } = w.block(*p) {
            if kind.matches(&id) {
                *out.entry(id).or_default() += 1;
            }
        }
    }
    out
}

/// Whether the room holds more of some id than `baseline`.
fn grew(now: &BTreeMap<String, u32>, baseline: &BTreeMap<String, u32>) -> bool {
    now.iter().any(|(id, n)| *n > baseline.get(id).copied().unwrap_or(0))
}

// ---------------------------------------------------------------------------------------------
// The camp's tick
// ---------------------------------------------------------------------------------------------

/// The room a request is about: the colonist's bedroom now, else the room at the request's cell.
fn room_of<'a>(camp: &'a Camp, ask: &Ask) -> Option<&'a Room> {
    camp.bedroom_of(ask.colonist).filter(|r| r.role == Role::Bedroom).or_else(|| camp.rt.rooms.room_at(ask.target))
}

/// Whether any asker is still around.
fn has_colonist(camp: &Camp, id: ColonistId) -> bool {
    camp.colonists.iter().any(|c| c.id == id)
}

/// The camp's upkeep of decor: settle the open requests (met, expired, withdrawn), then let colonists
/// ask. Called from `modules::tick` (every [`super::modules::EVERY`] ticks).
pub fn tick(camp: &mut Camp, w: &dyn World, now: u64) {
    settle(camp, w, now);
    raise_due(camp, w, now);
}

fn settle(camp: &mut Camp, w: &dyn World, now: u64) {
    let ids: Vec<u32> = camp.modules.decor.asks.keys().copied().collect();
    for id in ids {
        let Some(ask) = camp.modules.decor.asks.get(&id).cloned() else { continue };
        match camp.modules.board.get(id).map(|r| r.status) {
            // Withdrawn by the player (or pruned): no thanks, a rest.
            None | Some(RequestStatus::Cancelled) => end(camp, id, &ask, now),
            // Delivered some other way (a hand-in through the board's own call).
            Some(RequestStatus::Fulfilled) => {
                thank(camp, &ask, now);
                end(camp, id, &ask, now);
            }
            Some(_) => {
                let met = room_of(camp, &ask).is_some_and(|r| grew(&ids_of(r, w, ask.kind), &ask.baseline));
                if !has_colonist(camp, ask.colonist) || now >= ask.expires {
                    // Dropped, no penalty.
                    let _ = camp.modules.board.cancel(id, now);
                    end(camp, id, &ask, now);
                } else if met {
                    let _ = camp.modules.board.fulfil(id, u32::MAX, now);
                    thank(camp, &ask, now);
                    end(camp, id, &ask, now);
                }
            }
        }
    }
}

/// Forgets a request's decor state and gives the colonist a rest.
fn end(camp: &mut Camp, id: u32, ask: &Ask, now: u64) {
    camp.modules.decor.asks.remove(&id);
    camp.modules.decor.orders.retain(|o| o.request != id);
    camp.modules.decor.next_ask.insert(ask.colonist.0, now + COOLDOWN);
}

/// Thanks in chat and the mood bump (one at a time: a second one renews it).
fn thank(camp: &mut Camp, ask: &Ask, now: u64) {
    let Some(c) = camp.colonists.iter_mut().find(|c| c.id == ask.colonist) else { return };
    c.mind.buffs.retain(|b| b.kind != BuffKind::Decor);
    c.mind.add_buff(BuffKind::Decor, BUMP, now, BUMP_FOR);
    let name = c.name.clone();
    camp.rt.jail.notes.push(line!("message.foundry_settlements.decor_thanks", "%s thanks you for %s in their bedroom.", name, ask.kind.phrase()));
}

fn raise_due(camp: &mut Camp, w: &dyn World, now: u64) {
    if camp.modules.board.list(Scope::Kind(RequestKind::Decor)).len() >= MAX_OPEN {
        return;
    }
    let wealth: f32 = camp.rt.rooms.rooms.iter().map(|r| r.stats.wealth).sum();
    let askers: Vec<ColonistId> = camp.colonists.iter().filter(|c| c.prisoner.is_none() && !c.sick).map(|c| c.id).collect();
    for id in askers {
        if camp.modules.board.list(Scope::Kind(RequestKind::Decor)).len() >= MAX_OPEN {
            return;
        }
        // The first look comes within a day of the colonist joining, spread by id.
        let due = *camp.modules.decor.next_ask.entry(id.0).or_insert(now + u64::from(id.0) * 7_919 % DAY);
        if now < due {
            continue;
        }
        camp.modules.decor.next_ask.insert(id.0, now + DAY);
        let Some(plan) = plan(camp, w, id, wealth) else { continue };
        let name = camp.colonists.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default();
        let reason = Reason::Wants(plan.kind.english().to_owned());
        if camp.modules.board.raise(RequestSource::Colonist(id), RequestKind::Decor, plan.kind.key(), 1, reason, now).is_none() {
            continue;
        }
        let rid = camp.modules.board.list(Scope::From(RequestSource::Colonist(id))).iter().find(|r| r.kind == RequestKind::Decor).map(|r| r.id);
        let Some(rid) = rid else { continue };
        camp.modules.decor.asks.insert(rid, Ask { colonist: id, kind: plan.kind, why: plan.why, room: plan.room, target: plan.target, baseline: plan.baseline, expires: now + EXPIRES, ordered: false });
        camp.rt.jail.notes.push(line!("message.foundry_settlements.decor_asks", "%s would like %s in their bedroom.", name, plan.kind.phrase()));
    }
}

struct Plan {
    why: Why,
    kind: Kind,
    room: Pos,
    target: Pos,
    baseline: BTreeMap<String, u32>,
}

/// What `id` would ask for now, if anything.
fn plan(camp: &Camp, w: &dyn World, id: ColonistId, wealth: f32) -> Option<Plan> {
    let c = camp.colonists.iter().find(|c| c.id == id)?;
    // One open decor request per colonist.
    if camp.modules.board.list(Scope::From(RequestSource::Colonist(id))).iter().any(|r| r.kind == RequestKind::Decor) {
        return None;
    }
    let room = camp.bedroom_of(id).filter(|r| r.role == Role::Bedroom)?;
    let why = why(c.mood, c.room_mood.beauty_need, room, wealth)?;
    let taken: Vec<Pos> = camp.modules.decor.asks.values().map(|a| a.target).collect();
    let free = |p: Pos| w.block(p) == BlockView::Air;
    let ids: BTreeMap<Kind, BTreeMap<String, u32>> = Kind::ALL.into_iter().map(|k| (k, ids_of(room, w, k))).collect();
    let have: BTreeMap<Kind, u32> = ids.iter().map(|(k, m)| (*k, m.values().sum())).collect();
    let kind = pick(room, &have, |k| spot(room, k, &taken, &free).is_some())?;
    let target = spot(room, kind, &taken, &free)?;
    Some(Plan { why, kind, room: room.min, target, baseline: ids.get(&kind).cloned().unwrap_or_default() })
}

// ---------------------------------------------------------------------------------------------
// Ordering it made
// ---------------------------------------------------------------------------------------------

/// Whether request `id` is one of the colonists' decor asks.
pub fn is_decor(camp: &Camp, id: u32) -> bool {
    camp.modules.board.get(id).is_some_and(|r| r.kind == RequestKind::Decor && r.status.is_open())
}

/// Whether a builder works in the camp (a hut of the build work with someone in it).
pub fn has_builder(camp: &Camp) -> bool {
    camp.workplaces.iter().any(|h| h.work == Work::Build && camp.colonists.iter().any(|c| c.workplace == Some(h.id)))
}

/// Orders request `id` made: a sculpture goes to the sculptors, anything else to a builder.
pub fn order(camp: &mut Camp, id: u32) -> Result<Line, Line> {
    let ask = camp.modules.decor.asks.get(&id).cloned().ok_or_else(|| line!("error.foundry_settlements.decor_gone", "That request is gone."))?;
    if ask.ordered {
        return Err(line!("error.foundry_settlements.decor_ordered_already", "It is ordered already."));
    }
    let name = camp.colonists.iter().find(|c| c.id == ask.colonist).map(|c| c.name.clone()).ok_or_else(|| line!("error.foundry_settlements.decor_gone", "That request is gone."))?;
    let done = match ask.kind.item() {
        None => {
            if camp.rt.sculpt_tables.is_empty() {
                return Err(line!("error.foundry_settlements.decor_no_table", "Build a sculptor's table first, or place a sculpture there yourself."));
            }
            sculpture::order_sculpture_at(camp, Some(ask.colonist), Size::Small, Material::Wood, ask.target)?;
            line!("message.foundry_settlements.decor_sculpt_ordered", "A sculpture is ordered for %s's bedroom.", name)
        }
        Some(item) => {
            if !has_builder(camp) {
                return Err(line!("error.foundry_settlements.decor_no_builder", "No builder to place it: hire one at a builder's hut, or place it yourself."));
            }
            let d = &mut camp.modules.decor;
            d.next_order += 1;
            let o = Furnish { id: d.next_order, request: id, item: item.to_owned(), pos: ask.target };
            d.orders.push(o);
            line!("message.foundry_settlements.decor_builder_ordered", "A builder will place %s in %s's bedroom.", ask.kind.phrase(), name)
        }
    };
    if let Some(a) = camp.modules.decor.asks.get_mut(&id) {
        a.ordered = true;
    }
    Ok(done)
}

/// A left click on the request: order it, and tell the owner how it went.
pub fn order_from_click(camp: &mut Camp, id: u32, _now: u64) {
    let note = order(camp, id).unwrap_or_else(|e| e);
    camp.rt.jail.notes.push(note);
}

// ---------------------------------------------------------------------------------------------
// The Requests page
// ---------------------------------------------------------------------------------------------

/// The lore lines a decor request shows (after its asker and reason): the room and spot, why, the
/// state, and what the clicks do.
pub fn lore(camp: &Camp, r: &Request) -> Vec<Line> {
    let Some(ask) = camp.modules.decor.asks.get(&r.id) else {
        return vec![line!("screen.foundry_settlements.decor_click", "Left click: order it made, right click: dismiss")];
    };
    let name = camp.colonists.iter().find(|c| c.id == ask.colonist).map(|c| c.name.clone()).unwrap_or_default();
    let now = camp.rt.last_tick.unwrap_or(0);
    let days = ask.expires.saturating_sub(now).div_ceil(DAY);
    let at = format!("{} {} {}", ask.target[0], ask.target[1], ask.target[2]);
    vec![
        line!("screen.foundry_settlements.decor_where", "In %s's bedroom, at %s", name, at),
        ask.why.line(),
        if ask.ordered {
            line!("screen.foundry_settlements.decor_ordered", "Ordered, waiting for it to be made")
        } else {
            line!("screen.foundry_settlements.decor_expires", "Asks for %s more days", days)
        },
        line!("screen.foundry_settlements.decor_click", "Left click: order it made, right click: dismiss"),
    ]
}

// ---------------------------------------------------------------------------------------------
// The builder's job
// ---------------------------------------------------------------------------------------------

impl Camp {
    /// A builder's job for each waiting furnish order whose cell is still free.
    pub(crate) fn plan_furnish(&self, w: &dyn World, board: &mut Vec<Job>) {
        for o in &self.modules.decor.orders {
            if w.block(o.pos) == BlockView::Air {
                board.push(Job { key: JobKey::Furnish { order: o.id }, at: o.pos, urgent: false, detail: Detail::Furnish { order: o.id, item: o.item.clone() } });
            }
        }
    }

    /// Stages: fetch the item from stock, set it down at the order's cell.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stage_furnish(
        &mut self,
        i: usize,
        order: u32,
        item: &str,
        w: &dyn World,
        cargo: &super::Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Stall> {
        let o = self.modules.decor.orders.iter().find(|o| o.id == order).cloned().ok_or_else(|| Stall::Refused("order withdrawn".into()))?;
        self.fetch(w, item, 1, o.pos, cargo, stages, reserved)?;
        let stand = self.stand_spot(w, o.pos, [o.pos[0] + 1, o.pos[1], o.pos[2]], i);
        stages.push(Stage::timed(stand, Action::Place { pos: o.pos, item: item.to_owned(), block: String::new(), yaw: None, props: Vec::new() }, 8));
        Ok(())
    }
}
