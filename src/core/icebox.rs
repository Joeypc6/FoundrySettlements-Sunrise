//! TS3-icebox: the ice box block, its ice supply by haulers, the freezer rule for body parts and the
//! complaints (pure; the adapter is `engine/freezer.rs`).
//!
//! An ice box is a 27-slot container block. Ice items inside are **fuel, not stock**: one item burns at
//! a time and keeps the inside cold while it lasts (D8: blue ice 4 days at -10 C, packed ice 2 days at
//! -4 C, plain ice 1 day at -1 C; twice as fast in a room above 25 C). A box that runs low raises a
//! request on the H2 board that haulers answer ([`JobKey::Supply`]). A freezer is an ice box with ice
//! burning, or any room below 0 C. Body parts and corpses are only stored in freezers
//! ([`accepts`]), and a hauler moves ones left elsewhere into a freezer ([`JobKey::Chill`]); with no
//! freezer the camp complains once a day.
//!
//! TS4 (part blocks) changes rules 1-4 of this spec: [`accepts`] says no to a natural part in every
//! container (a part is carried and placed as a block: [`JobKey::ChillPart`]), the planner
//! ([`Camp::plan_freezer`]) moves parts from a placed block or a hand to a free freezer cell (a cell of a room
//! below 0 C, or the top of an active ice box), and the complaint reads "No freezer space". The predicates
//! [`needs_freezer`] / [`is_loose_part`] and the freezer test [`Camp::is_freezer`] stay (corpses still need one).
//!
//! Numbers: the ice box is a Foundry invention, so the table is **unverified and tunable** here.

use super::camp::Camp;
use super::jobs::{Action as Act, Detail, Job, JobKey, Stage};
use super::part_spoil::{PartSource, Where};
use super::line::Line;
use super::modules::{Reason as Why, RequestKind, RequestSource, RequestStatus, Scope};
use super::thoughts::{ThoughtDef, DAY};
use super::{manhattan, ColonistId, Counts, Face, Pos, Reason, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// The block's id.
pub const ICE_BOX: &str = "foundry_settlements:ice_box";
/// Slots of the container.
pub const SLOTS: u32 = 27;
/// Stack size used to count free slots (a mixed box is approximated by 64s).
const STACK: u32 = 64;
/// Ticks between passes.
pub const PASS: u64 = 120;
/// A room warmer than this makes the ice burn twice as fast (strict).
pub const HOT_C: f32 = 25.0;
/// Burn multiplier in a hot room.
pub const BURN_HOT: u64 = 2;
/// The ice a refill brings.
pub const REFILL_TARGET: u32 = 4;
/// A box asks for ice when `held + burning <= LOW_ICE`.
pub const LOW_ICE: u32 = 1;
/// Ice items, best first (the box burns blue ice before packed before plain).
pub const ICE_ITEMS: [&str; 3] = ["minecraft:blue_ice", "minecraft:packed_ice", "minecraft:ice"];
/// The item the board request names (any ice fulfils it).
pub const REQUEST_ITEM: &str = "minecraft:packed_ice";
/// A request open this long with no ice in stock makes haulers unhappy.
pub const STARVE_TICKS: u64 = 12_000;
/// The "No freezer" complaint is raised at most once per this many ticks.
pub const COMPLAIN_EVERY: u64 = DAY;
/// Food moves into an ice box only when it has more free slots than this (room for the ice).
pub const FOOD_FREE_SLOTS: u32 = 6;
/// Part moves in flight at once.
pub const MAX_CHILL: usize = 4;
/// Food moves in flight at once.
pub const MAX_FOOD_CHILL: usize = 2;
/// Items one move job carries.
const CARRY: u32 = 16;
/// Walking searches a store trip spends once it knows one whole route.
const ROUTE_SEARCHES: usize = 4;

/// "No ice for the ice box": raw -1 (x2 scale) while a request starves (unverified, speccer choice).
pub const NO_ICE: ThoughtDef = ThoughtDef {
    key: "no_ice",
    lang: "thought.foundry_settlements.no_ice",
    en: "No ice for the ice box",
    raw: -1,
    span: DAY,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

/// "Remains lying about": raw -2 while a "No freezer" complaint is open (unverified, speccer choice).
pub const REMAINS: ThoughtDef = ThoughtDef {
    key: "remains_about",
    lang: "thought.foundry_settlements.remains_about",
    en: "Remains lying about",
    raw: -2,
    span: DAY,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceKind {
    Ice,
    Packed,
    Blue,
}

impl IceKind {
    pub fn item(self) -> &'static str {
        match self {
            IceKind::Ice => "minecraft:ice",
            IceKind::Packed => "minecraft:packed_ice",
            IceKind::Blue => "minecraft:blue_ice",
        }
    }

    pub fn of_item(item: &str) -> Option<IceKind> {
        match item {
            "minecraft:ice" => Some(IceKind::Ice),
            "minecraft:packed_ice" => Some(IceKind::Packed),
            "minecraft:blue_ice" => Some(IceKind::Blue),
            _ => None,
        }
    }
}

/// Ticks one ice item lasts at normal conditions.
pub fn life(k: IceKind) -> u64 {
    match k {
        IceKind::Ice => DAY,
        IceKind::Packed => 2 * DAY,
        IceKind::Blue => 4 * DAY,
    }
}

/// The temperature inside the box while that ice burns.
pub fn internal_c(k: IceKind) -> f32 {
    match k {
        IceKind::Ice => -1.0,
        IceKind::Packed => -4.0,
        IceKind::Blue => -10.0,
    }
}

/// Whether `item` is one of the ice items.
pub fn is_ice(item: &str) -> bool {
    IceKind::of_item(item).is_some()
}

/// Ice items held in `held`.
pub fn ice_held(held: &Counts) -> u32 {
    ICE_ITEMS.iter().map(|i| held.get(*i).copied().unwrap_or(0)).sum()
}

/// The best ice in `held` (blue, packed, plain).
pub fn best(held: &Counts) -> Option<IceKind> {
    ICE_ITEMS.iter().find(|i| held.get(**i).copied().unwrap_or(0) > 0).and_then(|i| IceKind::of_item(i))
}

/// Free slots of a 27-slot box holding `held` (stacks of 64; an approximation for odd stack sizes).
pub fn free_slots(held: &Counts) -> u32 {
    SLOTS.saturating_sub(held.values().map(|n| n.div_ceil(STACK)).sum::<u32>())
}

/// Items only a freezer keeps: natural body parts and corpses (TS2's predicate, `perish::needs_freezer`).
pub fn needs_freezer(item: &str) -> bool {
    super::perish::needs_freezer(item)
}

/// A natural part item (TS4: these are the ones that may not go in any container).
pub fn is_loose_part(item: &str) -> bool {
    super::part_spoil::is_loose_part(item)
}

/// Food that keeps longer in an ice box, shortest rot life first (TS2: the real rot lives, raw fish
/// before the rest of a tie; only food that rots within 15 days is worth the haul).
pub fn perishable_rank(item: &str) -> Option<u8> {
    super::perish::chill_rank(item)
}

/// Whether a container may take `item` (`is_freezer`: whether it is a freezer). A natural part goes in no
/// container (TS4: carried as an item, placed as a block); a corpse needs a freezer; the rest goes anywhere.
pub fn accepts(is_freezer: bool, item: &str) -> bool {
    !is_loose_part(item) && (!needs_freezer(item) || is_freezer)
}

/// What one pass of a box did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// Take one of these out of the container; it burns now.
    Consume(IceKind),
    /// The last ice just ran out.
    Dry,
}

/// One ice box in the camp.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IceBox {
    pub pos: Pos,
    /// The ice burning now.
    #[serde(default)]
    pub kind: Option<IceKind>,
    /// Ticks left of it.
    #[serde(default)]
    pub left: u64,
    /// Burn ticks of the ice still held, as of the last pass (not saved; for Jade).
    #[serde(default, skip)]
    pub queued: u64,
}

impl IceBox {
    pub fn new(pos: Pos) -> IceBox {
        IceBox { pos, kind: None, left: 0, queued: 0 }
    }

    /// One pass of `dt` ticks with `held` in the container at room temperature `ambient`. The caller
    /// removes the item of a [`Action::Consume`] from the container.
    pub fn tick(&mut self, held: &Counts, ambient: f32, dt: u64) -> Action {
        if self.left == 0 {
            return match best(held) {
                Some(k) => {
                    self.kind = Some(k);
                    self.left = life(k);
                    Action::Consume(k)
                }
                None if self.kind.take().is_some() => Action::Dry,
                None => Action::None,
            };
        }
        let burn = if ambient > HOT_C { BURN_HOT } else { 1 };
        self.left = self.left.saturating_sub(dt * burn);
        if self.left == 0 && best(held).is_none() {
            self.kind = None;
            return Action::Dry;
        }
        Action::None
    }

    /// Whether ice is burning (the box is a freezer).
    pub fn cold(&self) -> bool {
        self.left > 0
    }

    /// The temperature inside: the ice's while it burns, else the room's.
    pub fn temp(&self, ambient: f32) -> f32 {
        match self.kind {
            Some(k) if self.left > 0 => internal_c(k),
            _ => ambient,
        }
    }

    /// Whether the box wants a refill: `held + burning <= LOW_ICE`.
    pub fn wants_ice(&self, held: &Counts) -> bool {
        ice_held(held) + u32::from(self.left > 0) <= LOW_ICE
    }

    /// Burn ticks of the ice in `held`.
    pub fn queued_ticks(held: &Counts) -> u64 {
        ICE_ITEMS.iter().filter_map(|i| IceKind::of_item(i).map(|k| life(k) * u64::from(held.get(*i).copied().unwrap_or(0)))).sum()
    }

    /// Days of ice left (burning item plus held), at the normal burn rate, for Jade and `/foundry icebox`.
    pub fn days_left(&self, held: &Counts) -> f32 {
        (self.left + Self::queued_ticks(held)) as f32 / DAY as f32
    }
}

/// The camp's boxes (saved) and the pass clock (not).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Freezer {
    #[serde(default)]
    pub boxes: Vec<IceBox>,
    /// When the "No freezer" complaint was last raised.
    #[serde(default)]
    pub complaint: Option<u64>,
    /// When the last pass ran (not saved).
    #[serde(default, skip)]
    pub last: Option<u64>,
}

impl Freezer {
    pub fn at(&self, pos: Pos) -> Option<&IceBox> {
        self.boxes.iter().find(|b| b.pos == pos)
    }
}

/// "Ice box at (x y z)" for the Requests screen.
pub fn station_line(pos: Pos) -> Line {
    line!("screen.foundry_settlements.req_from_station", "Ice box at (%s %s %s)", pos[0], pos[1], pos[2])
}

/// Jade's lines over an ice box block (state as of the last pass).
pub fn jade_lines(camp: &Camp, pos: Pos) -> Vec<Line> {
    if camp.is_electric_freezer(pos) {
        return if camp.is_powered_electric_freezer(pos) {
            vec![line!(
                "message.foundry_settlements.jade_electric_freezer_cold",
                "Electric freezer: %s C (powered)",
                crate::core::line::signed(&format!("{:.0}", super::power_machines::ELECTRIC_FREEZER_TEMP_C))
            )]
        } else {
            vec![line!("message.foundry_settlements.jade_electric_freezer_warm", "Electric freezer: unpowered (warm)")]
        };
    }
    let Some(b) = camp.freezer.at(pos) else { return Vec::new() };
    if b.cold() {
        let c = b.kind.map_or(0.0, internal_c);
        let days = (b.left + b.queued) as f32 / DAY as f32;
        vec![line!("message.foundry_settlements.jade_icebox", "Cold: %s C, ice left %s days", crate::core::line::signed(&format!("{c:.0}")), format!("{days:.1}"))]
    } else {
        vec![line!("message.foundry_settlements.jade_icebox_warm", "Warm: needs ice")]
    }
}

/// One `/foundry icebox` line.
pub fn report_line(b: &IceBox, held: &Counts, ambient: f32) -> String {
    let kind = b.kind.map_or("none", |k| super::short(k.item()));
    format!("({} {} {}) {} {kind}, {} ticks left, {} ice held, {:.1} C", b.pos[0], b.pos[1], b.pos[2], if b.cold() { "cold" } else { "warm" }, b.left, ice_held(held), b.temp(ambient))
}

fn up(p: Pos) -> Pos {
    [p[0], p[1] + 1, p[2]]
}

impl Camp {
    /// Whether the container at `pos` is an ice box of the camp.
    pub fn is_icebox(&self, pos: Pos) -> bool {
        self.freezer.at(pos).is_some()
    }

    pub fn is_electric_freezer(&self, pos: Pos) -> bool {
        self.rt.electric_freezers.contains(&pos) || self.rt.powered_freezers.contains(&pos)
    }

    pub fn is_powered_electric_freezer(&self, pos: Pos) -> bool {
        self.rt.powered_freezers.contains(&pos)
    }

    /// Ice inside a box is fuel, not stock.
    pub(crate) fn is_ice_stock(&self, pos: Pos, item: &str) -> bool {
        is_ice(item) && self.is_icebox(pos)
    }

    /// The room temperature at a container: its own cell, else the cell above or beside it (a chest is
    /// solid, so rooms don't list its cell).
    fn ambient_at(&self, w: &dyn World, pos: Pos) -> Option<f32> {
        let near = [pos, up(pos), [pos[0] + 1, pos[1], pos[2]], [pos[0] - 1, pos[1], pos[2]], [pos[0], pos[1], pos[2] + 1], [pos[0], pos[1], pos[2] - 1]];
        near.iter().find_map(|p| self.rt.rooms.room_at(*p).and_then(|r| r.t_c)).or_else(|| w.climate_at(pos).map(|c| super::temperature::outdoor_c(&c)))
    }

    /// The room a container lies in, by its cell or a neighbour.
    pub(crate) fn room_t(&self, pos: Pos) -> Option<f32> {
        [pos, up(pos), [pos[0] + 1, pos[1], pos[2]], [pos[0] - 1, pos[1], pos[2]], [pos[0], pos[1], pos[2] + 1], [pos[0], pos[1], pos[2] - 1]].iter().find_map(|p| self.rt.rooms.room_at(*p).and_then(|r| r.t_c))
    }

    /// Whether the cell above `pos` is the top of an active ice box (the cold shelf for parts).
    pub fn on_active_icebox(&self, pos: Pos) -> bool {
        let below = [pos[0], pos[1] - 1, pos[2]];
        self.freezer.at(below).is_some_and(IceBox::cold) || self.is_powered_electric_freezer(below)
    }

    /// Where a part keeps (rot stops): a freezer, or on the cold shelf (TS4).
    pub fn part_freezer(&self, pos: Pos) -> bool {
        self.is_freezer(pos) || self.on_active_icebox(pos) || self.room_t(pos).is_some_and(|t| t < 0.0)
    }

    /// A freezer: an ice box with ice burning, or a container in a roofed room below 0 C (outdoors is not).
    pub fn is_freezer(&self, pos: Pos) -> bool {
        self.freezer.at(pos).is_some_and(IceBox::cold)
            || self.is_powered_electric_freezer(pos)
            || (!self.is_icebox(pos) && !self.is_electric_freezer(pos) && self.room_t(pos).is_some_and(|t| t < 0.0))
    }

    /// The temperature inside the container at `pos`: an ice box's while its ice burns (the TS2 ledger
    /// reads this), else the room's.
    pub fn container_temp(&self, w: &dyn World, pos: Pos) -> Option<f32> {
        if self.is_powered_electric_freezer(pos) {
            return Some(super::power_machines::ELECTRIC_FREEZER_TEMP_C);
        }
        let ambient = self.ambient_at(w, pos);
        match self.freezer.at(pos) {
            Some(b) if b.cold() => Some(b.temp(ambient.unwrap_or(20.0))),
            _ => ambient,
        }
    }

    /// Whether the camp's container at `pos` takes `item` ([`accepts`] with the freezer test).
    pub fn accepts(&self, pos: Pos, item: &str) -> bool {
        accepts(self.is_freezer(pos), item)
    }

    /// The nearest stockpile container to `near` that takes `item`, else the nearest of `spare`;
    /// not one that lately was out of reach or had no room for it.
    pub(crate) fn deposit_dest(&self, item: &str, near: Pos, spare: &[Pos]) -> Option<Pos> {
        let nearest = |list: &[Pos]| {
            list.iter()
                .copied()
                .filter(|p| self.accepts(*p, item) && self.reachable(*p) && !self.rt.no_room.contains_key(&(*p, item.to_owned())))
                .min_by_key(|p| manhattan(*p, near))
        };
        nearest(&self.rt.stockpiles).or_else(|| nearest(spare))
    }

    /// Where colonist `id` stores `item`: as [`Camp::deposit_dest`], but only where it may put things,
    /// and the shortest walk first; `spare` serves only when no stockpile does.
    pub(crate) fn deposit_by_route(&self, w: &dyn World, id: ColonistId, item: &str, spare: &[Pos]) -> Option<Pos> {
        self.route_store(w, id, item, spare).map(|(p, _)| p)
    }

    /// [`Camp::deposit_by_route`], plus whether the walk beat the store nearest in a straight line.
    pub(crate) fn route_store(&self, w: &dyn World, id: ColonistId, item: &str, spare: &[Pos]) -> Option<(Pos, bool)> {
        let at = w.colonist_pos(id);
        let near = at.map(super::camp::block_of).unwrap_or(self.center);
        let read = super::reach::reader(w);
        let ability = w.traversal(id);
        // Where the walking grid can't place the colonist, no route is known and distance decides.
        let from = at.filter(|&a| super::pathing::start_cell(&read, a).is_some());
        let shortest = |list: &[Pos]| {
            let mut open: Vec<Pos> = list.iter().copied()
                .filter(|p| self.accepts(*p, item) && self.reachable(*p) && !self.rt.no_room.contains_key(&(*p, item.to_owned())))
                .filter(|p| !w.is_colony_storage(*p) || self.may_use_colony_chest(w, *p))
                .collect();
            if let Some(barrel) = self.mash_barrel(w, item, near) {
                return Some((barrel, false));
            }
            open.sort_by_key(|p| manhattan(*p, near));
            let Some(from) = from else { return open.first().map(|&p| (p, false)) };
            let nearest = open.first().copied();
            // Whether the path only goes part of the way, then its length.
            let mut best: Option<((bool, u32), Pos)> = None;
            for (searched, p) in open.into_iter().enumerate() {
                if let Some((cost, _)) = best.filter(|(cost, _)| !cost.0) {
                    if searched >= ROUTE_SEARCHES {
                        break;
                    }
                    // No walk is shorter than the straight run, less the step beside the chest.
                    if (p[0].abs_diff(near[0])).max(p[2].abs_diff(near[2])).saturating_sub(1) >= cost.1 {
                        continue;
                    }
                }
                let Some(path) = super::pathing::find_with_traversal(&read, from, p, ability) else { continue };
                let cost = (!path.complete, if path.complete { path.nodes.len() as u32 - 1 } else { manhattan(p, near) });
                if best.is_none_or(|(old, _)| cost < old) {
                    best = Some((cost, p));
                }
            }
            best.map(|(_, p)| (p, Some(p) != nearest))
        };
        shortest(&self.rt.stockpiles).or_else(|| shortest(spare))
    }

    /// Keeps the box list in step with the blocks the scan found (`found`): new boxes join, boxes whose
    /// block is gone leave. A box out of the scan's reach stays while its block is still there.
    pub(crate) fn sync_iceboxes(&mut self, found: &[Pos], w: &dyn World) {
        self.freezer.boxes.retain(|b| found.contains(&b.pos) || matches!(w.block(b.pos), super::BlockView::Unloaded) || w.block(b.pos).id() == Some(ICE_BOX));
        for p in found {
            if !self.is_icebox(*p) {
                self.freezer.boxes.push(IceBox::new(*p));
            }
        }
        self.freezer.boxes.sort_by_key(|b| b.pos);
    }

    /// The ice pass (every [`PASS`] ticks): burns and consumes ice, raises or closes the supply request,
    /// tells the owner when a box runs dry.
    pub(crate) fn step_iceboxes(&mut self, w: &mut dyn World) {
        let now = w.time();
        if self.freezer.last.is_some_and(|t| now >= t && now < t + PASS) {
            return;
        }
        let dt = self.freezer.last.filter(|t| now >= *t).map_or(PASS, |t| (now - t).min(PASS * 5));
        self.freezer.last = Some(now);
        for i in 0..self.freezer.boxes.len() {
            let pos = self.freezer.boxes[i].pos;
            let Some(held) = w.container(pos) else { continue };
            let ambient = self.ambient_at(w, pos).unwrap_or(15.0);
            let act = self.freezer.boxes[i].tick(&held, ambient, dt);
            self.freezer.boxes[i].queued = IceBox::queued_ticks(&held) - if let Action::Consume(k) = act { life(k) } else { 0 };
            match act {
                Action::Consume(k) => {
                    if w.stock_take(pos, k.item(), 1) == 0 {
                        // Nothing could be taken out: the box is not burning.
                        self.freezer.boxes[i].kind = None;
                        self.freezer.boxes[i].left = 0;
                    }
                }
                Action::Dry => self.rt.jail.notes.push(line!("message.foundry_settlements.icebox_dry", "The ice box at (%s %s %s) has run out of ice.", pos[0], pos[1], pos[2])),
                Action::None => {}
            }
        }
        self.ice_requests(w, now);
    }

    fn open_ice_request(&self, pos: Pos) -> Option<(u32, u32, u64, bool)> {
        self.modules.board.list(Scope::From(RequestSource::Station(pos))).iter().find(|r| r.kind == RequestKind::Item && is_ice(&r.item)).map(|r| (r.id, r.qty, r.raised, matches!(r.status, RequestStatus::Claimed(_))))
    }

    /// Raises the ice request of boxes that run low, closes it when the box is stocked, cancels it
    /// when the box is gone, and gives the starved-haulers thought.
    fn ice_requests(&mut self, w: &dyn World, now: u64) {
        let live: Vec<Pos> = self.freezer.boxes.iter().map(|b| b.pos).collect();
        let stale: Vec<u32> = self.modules.board.list(Scope::Kind(RequestKind::Item)).iter().filter(|r| matches!(r.from, RequestSource::Station(p) if is_ice(&r.item) && !live.contains(&p))).map(|r| r.id).collect();
        for id in stale {
            let _ = self.modules.board.cancel(id, now);
        }
        let in_stock: u32 = ICE_ITEMS.iter().map(|i| self.stock(w, i)).sum();
        let mut starved = false;
        for b in self.freezer.boxes.clone() {
            let Some(held) = w.container(b.pos) else { continue };
            let have = ice_held(&held);
            let open = self.open_ice_request(b.pos);
            let wants = b.wants_ice(&held) || (open.is_some() && have + u32::from(b.cold()) < REFILL_TARGET);
            match (wants, open) {
                (true, _) => {
                    let from = RequestSource::Station(b.pos);
                    if open.is_none() && self.modules.board.snoozed(from, REQUEST_ITEM, now) {
                        continue;
                    }
                    let qty = REFILL_TARGET.saturating_sub(have).max(1);
                    self.modules.board.raise(from, RequestKind::Item, REQUEST_ITEM, qty, Why::Note("The ice box is running low on ice".into()), now);
                    if let Some((_, _, raised, _)) = self.open_ice_request(b.pos) {
                        starved |= now >= raised + STARVE_TICKS && in_stock == 0;
                    }
                }
                (false, Some((id, ..))) => {
                    let _ = self.modules.board.fulfil(id, u32::MAX, now);
                }
                _ => {}
            }
        }
        if starved {
            self.thought_haulers(&NO_ICE, now);
        }
    }

    /// The thought for colonists with Haul priority.
    fn thought_haulers(&mut self, def: &ThoughtDef, now: u64) {
        for c in &mut self.colonists {
            if c.priorities.get(Work::Haul).is_some() {
                let traits = c.traits.clone();
                if !c.thoughts.list.iter().any(|t| t.key == def.key && t.until > now) {
                    c.thoughts.add(def, now, &traits);
                }
            }
        }
    }

    /// Supply jobs (ice to boxes that asked) and Chill jobs (parts to freezers, food to ice boxes),
    /// and the "No freezer" complaint.
    pub(crate) fn plan_freezer(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let now = w.time();
        // Supply: the best ice in stock to each open request.
        let asks: Vec<(Pos, u32)> = self.modules.board.list(Scope::Kind(RequestKind::Item)).iter().filter_map(|r| match r.from {
            RequestSource::Station(p) if is_ice(&r.item) => Some((p, r.qty)),
            _ => None,
        }).collect();
        for (pos, qty) in asks {
            let Some(item) = ICE_ITEMS.iter().find(|i| self.stock(w, i) > 0) else { continue };
            let n = qty.min(self.stock(w, item)).min(CARRY);
            if n == 0 {
                continue;
            }
            board.push(Job { key: JobKey::Supply { station: pos, item: (*item).to_owned() }, at: pos, urgent: false, detail: Detail::Supply { item: (*item).to_owned(), count: n } });
        }
        // Parts (TS4): a placed part or one in a hand that is not kept cold goes to a free freezer cell.
        let mut parts = self.rt.claims.keys().filter(|k| matches!(k, JobKey::ChillPart { .. })).count();
        let flying = |camp: &Camp, food: bool| camp.rt.claims.keys().filter(|k| matches!(k, JobKey::Chill { item, .. } if perishable_rank(item).is_some() == food)).count();
        let mut meals = flying(self, true);
        let mut stuck: Option<(Pos, String)> = None;
        let mut cells = self.freezer_cells(w, self.center);
        let mut movers: Vec<(PartSource, Pos, String)> = Vec::new();
        for p in w.placed_parts() {
            let claimed = self.rt.claims.keys().any(|k| matches!(k, JobKey::ChillPart { from: PartSource::Block(b), .. } if *b == p.pos));
            if claimed || p.rot >= 1.0 || manhattan(p.pos, self.center) > self.radius.max(0) as u32 || self.part_rate_at(w, p.pos, Where::Placed) <= 0.0 {
                continue;
            }
            movers.push((PartSource::Block(p.pos), p.pos, p.item));
        }
        for c in &self.colonists {
            let (Some(h), Some(v)) = (c.hand.as_ref(), w.colonist_pos(c.id)) else { continue };
            let at = super::camp::block_of(v);
            let claimed = self.rt.claims.keys().any(|k| matches!(k, JobKey::ChillPart { from: PartSource::Hand(id), .. } if *id == c.id));
            if claimed || h.rot >= 1.0 || self.part_rate_at(w, at, Where::HeldSim) <= 0.0 {
                continue;
            }
            movers.push((PartSource::Hand(c.id), at, h.item.clone()));
        }
        movers.sort();
        for (from, at, item) in movers {
            let Some(k) = (0..cells.len()).min_by_key(|&k| manhattan(cells[k], at)) else {
                stuck.get_or_insert((at, item));
                continue;
            };
            if parts >= MAX_CHILL {
                continue;
            }
            let to = cells.remove(k);
            parts += 1;
            board.push(Job { key: JobKey::ChillPart { from, to }, at, urgent: true, detail: Detail::ChillPart { item, to } });
        }
        // Food into ice boxes that have ice and room to spare.
        let cold_boxes: Vec<Pos> = self.freezer.boxes.iter().filter(|b| b.cold()).map(|b| b.pos).filter(|p| self.rt.stockpiles.contains(p)).filter(|p| w.container(*p).is_some_and(|c| ice_held(&c) > 0 && free_slots(&c) > FOOD_FREE_SLOTS)).collect();
        if !cold_boxes.is_empty() && meals < MAX_FOOD_CHILL {
            let mut food: Vec<(u8, Pos, String, u32)> = Vec::new();
            for &p in &self.rt.stockpiles {
                if self.is_freezer(p) || (w.is_colony_storage(p) && !self.may_use_colony_chest(w, p)) {
                    continue;
                }
                for (item, n) in w.container(p).unwrap_or_default() {
                    if let Some(rank) = perishable_rank(&item) {
                        if self.available(w, p, &item) > 0 {
                            food.push((rank, p, item, n));
                        }
                    }
                }
            }
            food.sort();
            for (_, from, item, n) in food {
                if meals >= MAX_FOOD_CHILL {
                    break;
                }
                let Some(to) = cold_boxes.iter().copied().min_by_key(|d| manhattan(*d, from)) else { break };
                meals += 1;
                board.push(Job { key: JobKey::Chill { from, to, item: item.clone() }, at: from, urgent: false, detail: Detail::Chill { item, count: n.min(CARRY) } });
            }
        }
        self.freezer_complaint(stuck, now);
    }

    /// "No freezer" (once a day) while a part lies in a non-freezer container and no freezer has room;
    /// withdrawn when the trouble is gone. Colonists with Doctor or Haul priority dislike the remains.
    fn freezer_complaint(&mut self, stuck: Option<(Pos, String)>, now: u64) {
        let open: Vec<(u32, Pos)> = self.modules.board.list(Scope::Kind(RequestKind::Item)).iter().filter(|r| r.item == ICE_BOX).filter_map(|r| match r.from {
            RequestSource::Station(p) => Some((r.id, p)),
            _ => None,
        }).collect();
        let Some((pos, item)) = stuck else {
            for (id, _) in open {
                let _ = self.modules.board.cancel(id, now);
            }
            return;
        };
        if open.is_empty() && self.freezer.complaint.is_none_or(|t| now >= t + COMPLAIN_EVERY || now < t) {
            self.freezer.complaint = Some(now);
            let what = super::modules::item_name(&item);
            let why = Why::Note(format!("No freezer space for the remains of {what}"));
            if self.modules.board.raise(RequestSource::Station(pos), RequestKind::Item, ICE_BOX, 1, why, now).is_some() {
                self.rt.jail.notes.push(line!("message.foundry_settlements.no_freezer", "No freezer space for the remains of %s.", what));
            }
        }
        if !open.is_empty() {
            let doctors: Vec<usize> = (0..self.colonists.len()).filter(|&i| self.colonists[i].priorities.get(Work::Doctor).is_some() || self.colonists[i].priorities.get(Work::Haul).is_some()).collect();
            for i in doctors {
                let c = &mut self.colonists[i];
                let traits = c.traits.clone();
                if !c.thoughts.list.iter().any(|t| t.key == REMAINS.key && t.until > now) {
                    c.thoughts.add(&REMAINS, now, &traits);
                }
            }
        }
    }

    /// Fetch `count` ice, walk to the box, put it in.
    pub(crate) fn stage_supply(&self, station: Pos, item: &str, count: u32, w: &dyn World, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        if !self.is_icebox(station) {
            return Err(Reason::NoStation);
        }
        self.fetch(w, item, count, station, cargo, stages, reserved)?;
        stages.push(Stage::new(station, Act::Put { to: station, face: Face::Up, item: item.to_owned(), count }));
        Ok(())
    }

    /// Take `count` of `item` from `from`, put it into `to` (a freezer).
    pub(crate) fn stage_chill(&self, from: Pos, to: Pos, item: &str, count: u32, w: &dyn World, reserved: &mut Vec<(Pos, String, u32)>, stages: &mut Vec<Stage>) -> Result<(), Reason> {
        let n = count.min(self.available(w, from, item));
        if n == 0 {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        if w.container(to).is_none() {
            return Err(Reason::NoStation);
        }
        stages.push(self.supply_take_stage(w, from, item.to_owned(), n));
        reserved.push((from, item.to_owned(), n));
        stages.push(Stage::new(to, Act::Put { to, face: Face::Up, item: item.to_owned(), count: n }));
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/icebox_tests.rs"]
mod tests;
