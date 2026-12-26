//! REPAIR-RP4 (`specs/REPAIR.md` 5.2): a damaged building's ghosts become a builder's repair order.

use super::areas::HomeArea;
use super::blueprint::{Blueprint, Part};
use super::camp::{BuildOrder, Camp};
use super::construction::Kind;
use super::damage::{self, GhostBlock, prop};
use super::mobs::enderman::{TERRAIN, TERRAIN_KEY};
use super::{Pos, Work, World, building};

/// A fire this near a building's bounds holds its repair.
pub const FIRE_NEAR: i32 = 8;
const EVERY: u64 = 20;

/// What `/foundry repair now` (and a Repair click) did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ordered {
    pub orders: u32,
    /// Buildings left for later: a fire burns near them.
    pub held: u32,
}

/// Taken terrain sorts behind new work.
const TERRAIN_PRIORITY: i32 = -1;

/// Which building repairs go first (REPAIR.md 5.2); all above new work, unlike terrain (-1).
pub fn priority(building_id: Option<&str>) -> i32 {
    let Some(id) = building_id else { return 3 };
    match (id, building::work_of(id)) {
        ("townhall" | "town_hall", _) => 8,
        ("warehouse", _) | (_, Some(Work::Build)) => 7,
        (_, Some(Work::Farm | Work::Cook | Work::Fish)) => 6,
        ("residence" | "hospital", _) | (_, Some(Work::Doctor)) => 5,
        (_, Some(Work::Guard)) => 4,
        _ => 3,
    }
}

/// Whether builders can put this ghost back: a turned block needs no item; a double slab takes two clicks and is the
/// player's; a door's upper half and a bed's head come with their first half.
fn workable(camp: &Camp, g: &GhostBlock) -> bool {
    if g.turned {
        return true;
    }
    // Without a hub a lost terminal is not owed.
    if g.block == super::net_hub::TERMINAL_BLOCK && !camp.hubbed() {
        return false;
    }
    let second = prop(&g.props, "half") == Some("upper") && g.block.ends_with("_door") || prop(&g.props, "part") == Some("head") && super::blueprint::is_two_part_bed(&g.block);
    let with_first = second && damage::partner(g.pos, &g.block, &g.props).is_some_and(|first| camp.damage.get(first).is_some_and(|f| f.block == g.block));
    g.item.is_some() && prop(&g.props, "type") != Some("double") && !with_first
}

/// The damage-record key a repair order answers to.
fn order_key(o: &BuildOrder) -> Pos {
    if o.blueprint.name == TERRAIN { TERRAIN_KEY } else { o.origin }
}

fn part_of(origin: Pos, g: &GhostBlock) -> Part {
    let facing = prop(&g.props, "facing").and_then(|f| ["south", "west", "north", "east"].iter().position(|s| *s == f)).map(|i| i as u8);
    Part {
        at: [g.pos[0] - origin[0], g.pos[1] - origin[1], g.pos[2] - origin[2]],
        block: g.block.clone(),
        item: g.item.clone().unwrap_or_else(|| g.block.clone()),
        facing,
        props: damage::restorable(&g.props),
    }
}

impl Camp {
    /// The open repair order of the building at `building`.
    pub fn ghost_order(&self, building: Pos) -> Option<&BuildOrder> {
        self.orders.iter().find(|o| o.ghosts && !o.done && order_key(o) == building)
    }

    /// Cancels the building's repair order on the camp's own account (no pause).
    pub(crate) fn drop_ghost_order(&mut self, building: Pos) {
        self.cancel_repairs(|o| order_key(o) == building);
    }

    /// Cancels the repair order covering one ghost.
    pub(crate) fn drop_order_at(&mut self, building: Pos, origin: Pos) {
        self.cancel_repairs(|o| order_key(o) == building && o.origin == origin);
    }

    fn cancel_repairs(&mut self, which: impl Fn(&BuildOrder) -> bool) {
        let ids: Vec<u32> = self.orders.iter().filter(|o| o.ghosts && !o.done && which(o)).map(|o| o.id).collect();
        for id in ids {
            self.cancel_order(id);
        }
    }

    /// A player's cancel on a repair accepts the change: drops its ghosts and updates the blueprint.
    pub fn cancel_by_player(&mut self, id: u32) -> bool {
        let repair = self.orders.iter().find(|o| o.id == id && o.ghosts && !o.done).map(|o| {
            let cells: Vec<Pos> = (0..o.blueprint.parts.len()).map(|i| o.part_pos(i)).collect();
            (order_key(o), cells)
        });
        if !self.cancel_order(id) {
            return false;
        }
        if let Some((building, order_cells)) = repair {
            let mut accepted = Vec::new();
            let mut removed = Vec::new();
            for g in self.damage.ghosts().iter().filter(|g| g.building == building) {
                let partner = damage::partner(g.pos, &g.block, &g.props);
                if order_cells.contains(&g.pos) || partner.is_some_and(|p| order_cells.contains(&p)) {
                    accepted.push(g.pos);
                    if !g.turned {
                        removed.push(g.pos);
                    }
                }
            }
            self.accept_ghosts(building, &accepted);
            self.remove_blueprint_cells(building, &removed);
            // Cancelling one terrain block's order says nothing about the other blocks.
            if building != TERRAIN_KEY && !self.damage.paused.contains(&building) && self.damage.ghosts().iter().any(|g| g.building == building) {
                self.damage.paused.push(building);
            }
        }
        true
    }

    /// The Clear button and command: accepts the changes, drops ghosts and repair orders, and updates blueprints.
    pub fn forget_damage(&mut self, building: Option<Pos>) -> usize {
        let mut by_building: std::collections::BTreeMap<Pos, Vec<Pos>> = std::collections::BTreeMap::new();
        for g in self.damage.ghosts().iter().filter(|g| !g.turned && building.is_none_or(|b| b == g.building)) {
            by_building.entry(g.building).or_default().push(g.pos);
        }
        for (origin, cells) in by_building {
            self.remove_blueprint_cells(origin, &cells);
        }
        self.cancel_repairs(|o| building.is_none_or(|b| b == order_key(o)));
        self.clear_damage(building)
    }

    /// The box round the standing building at `building`, else round its ghosts.
    fn building_box(&self, building: Pos) -> (Pos, Pos) {
        if let Some(o) = self.standing_orders().into_iter().find(|o| o.origin == building) {
            return o.bounds();
        }
        let mut cells = self.damage.ghosts().iter().filter(|g| g.building == building).map(|g| g.pos);
        let first = cells.next().unwrap_or(building);
        cells.fold((first, first), |(min, max), p| (std::array::from_fn(|k| min[k].min(p[k])), std::array::from_fn(|k| max[k].max(p[k]))))
    }

    fn fire_near(&self, (min, max): (Pos, Pos)) -> bool {
        self.fires.fires.iter().any(|f| (0..3).all(|k| min[k] - FIRE_NEAR <= f.at[k] && f.at[k] <= max[k] + FIRE_NEAR))
    }

    /// Whether a fire holds the repair of the building at `building`.
    pub fn repair_held(&self, building: Pos) -> bool {
        if self.fires.fires.is_empty() {
            return false;
        }
        if building == TERRAIN_KEY {
            // Terrain is ordered block by block: held only when fire is at every one of them.
            return self.damage.ghosts().iter().filter(|g| g.building == building).all(|g| self.fire_near((g.pos, g.pos)));
        }
        self.fire_near(self.building_box(building))
    }

    /// Whether a fire holds this order: repairs wait, new work does not.
    pub(crate) fn order_held(&self, order: &BuildOrder) -> bool {
        (order.ghosts || order.kind == Kind::Repair) && !self.fires.fires.is_empty() && self.fire_near(order.bounds())
    }

    fn damaged_buildings(&self) -> Vec<Pos> {
        let mut out: Vec<Pos> = self.damage.ghosts().iter().map(|g| g.building).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn other_order_at(&self, building: Pos) -> bool {
        self.orders.iter().any(|o| !o.done && !o.ghosts && o.origin == building)
    }

    /// The ghosts of `building` the open order has no part for yet, as parts; `within` leaves out the rest.
    fn new_parts(&self, building: Pos, within: Option<&HomeArea>) -> Vec<Part> {
        let planned: Vec<Pos> = self.ghost_order(building).map(|o| (0..o.blueprint.parts.len()).map(|i| o.part_pos(i)).collect()).unwrap_or_default();
        self.damage.ghosts().iter().filter(|g| g.building == building && !planned.contains(&g.pos) && within.is_none_or(|home| home.contains(g.pos)) && workable(self, g)).map(|g| part_of(building, g)).collect()
    }

    /// Adds the ghosts to the building's repair order, making one if there is none; whether an order was made.
    /// The camp's own repairs (`home`) keep to the home area; a player's order does not.
    fn order_ghosts(&mut self, building: Pos, home: bool) -> bool {
        if building == TERRAIN_KEY {
            return self.order_terrain(home);
        }
        let parts = self.new_parts(building, home.then(|| self.home_area()).as_ref());
        if parts.is_empty() {
            return false;
        }
        self.rt.last_plan = None;
        if let Some(o) = self.orders.iter_mut().find(|o| o.ghosts && !o.done && o.origin == building) {
            o.blueprint.parts.extend(parts);
            return false;
        }
        let (name, style, reserve, id) = match self.standing_orders().into_iter().find(|o| o.origin == building) {
            Some(o) => (o.blueprint.name.clone(), o.blueprint.style.clone(), o.plot(), o.blueprint.building_id()),
            None => ("town_hall".to_owned(), None, self.building_box(building), Some("townhall".to_owned())),
        };
        let blueprint = Blueprint { name, parts, style, graves: Vec::new(), volume: None };
        self.push_repair(building, blueprint, reserve, priority(id.as_deref()));
        true
    }

    /// One order per taken block, standing at that block, behind new construction and building repairs.
    fn order_terrain(&mut self, home: bool) -> bool {
        let within = home.then(|| self.home_area());
        let open = |pos: Pos| self.orders.iter().any(|o| o.ghosts && !o.done && o.origin == pos && order_key(o) == TERRAIN_KEY);
        let wanted: Vec<(Pos, Part)> = self
            .damage
            .ghosts()
            .iter()
            .filter(|g| g.building == TERRAIN_KEY && within.as_ref().is_none_or(|home| home.contains(g.pos)) && !open(g.pos) && workable(self, g) && !(!self.fires.fires.is_empty() && self.fire_near((g.pos, g.pos))))
            .map(|g| (g.pos, part_of(g.pos, g)))
            .collect();
        let made = !wanted.is_empty();
        for (pos, part) in wanted {
            self.rt.last_plan = None;
            let blueprint = Blueprint { name: TERRAIN.to_owned(), parts: vec![part], style: None, graves: Vec::new(), volume: None };
            self.push_repair(pos, blueprint, (pos, pos), TERRAIN_PRIORITY);
        }
        made
    }

    fn push_repair(&mut self, origin: Pos, blueprint: Blueprint, reserve: (Pos, Pos), priority: i32) {
        let order = BuildOrder {
            id: self.next(),
            blueprint,
            origin,
            rot: 0,
            staging: None,
            urgent: false,
            done: false,
            clear: false,
            builders: Vec::new(),
            reserve: Some(reserve),
            stage: Default::default(),
            kind: Kind::Repair,
            priority,
            claimed_by: None,
            claimed_hut: None,
            ghosts: true,
            clear_total: 0,
            fill_total: 0,
        };
        self.orders.push(order);
    }

    /// Orders one damaged building's repair now, lifting any pause; ignores `repair_auto` and delay, not fire.
    pub fn repair_building(&mut self, building: Pos) -> bool {
        if !self.damage.ghosts().iter().any(|g| g.building == building) || self.other_order_at(building) {
            return false;
        }
        self.damage.paused.retain(|b| *b != building);
        if self.ghost_order(building).is_none() && self.repair_held(building) {
            return false;
        }
        self.order_ghosts(building, false)
    }

    /// Orders every damaged building's repair now, pauses lifted, whatever the delay and `repair_auto` say; not past fire.
    pub fn repair_now(&mut self) -> Ordered {
        let mut done = Ordered::default();
        for building in self.damaged_buildings() {
            if self.other_order_at(building) {
                continue;
            }
            self.damage.paused.retain(|b| *b != building);
            if self.ghost_order(building).is_none() && self.repair_held(building) {
                done.held += 1;
            } else {
                done.orders += u32::from(self.order_ghosts(building, false));
            }
        }
        done
    }

    /// Open repairs take the new damage; with `repair_auto`, a building left alone for the delay gets one.
    pub(crate) fn repair_tick(&mut self, now: u64) {
        if self.damage.ghosts().is_empty() || self.rt.damage.last_repair.is_some_and(|t| now >= t && now < t + EVERY) {
            return;
        }
        self.rt.damage.last_repair = Some(now);
        let damage::Settings { auto, delay, .. } = self.rt.damage.settings;
        for building in self.damaged_buildings() {
            if self.other_order_at(building) {
                self.drop_ghost_order(building);
                continue;
            }
            if self.ghost_order(building).is_none() {
                let last = self.damage.ghosts().iter().filter(|g| g.building == building).map(|g| g.at).max().unwrap_or(0);
                if !auto || self.damage.paused.contains(&building) || now < last + delay || self.repair_held(building) {
                    continue;
                }
            }
            self.order_ghosts(building, true);
        }
    }

    /// Whether part `i` of `order` stands as the order wants it.
    pub fn part_done(&self, w: &dyn World, order: &BuildOrder, i: usize) -> bool {
        let pos = order.part_pos(i);
        w.block(pos).id().is_some_and(|id| super::blueprint::same_block(id, &order.blueprint.parts[i].block) || self.cable_here(pos, id)) && !(order.ghosts && self.still_turned(w, pos))
    }
}
