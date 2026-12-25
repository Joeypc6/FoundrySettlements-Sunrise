//! NET7/NET10 (#485, #488): the Network Hub hut and the building terminals of a networked colony.

use super::blueprint::{self, Blueprint, Part};
use super::camp::{Camp, overlaps};
use super::claims::{self, Claim};
use super::construction::Kind;
use super::jobs::BlockOrderKind;
use super::net_cable::CABLE_BLOCK;
use super::permissions::Action;
use super::research_tree::{self, NETWORKED_COLONY};
use super::{BlockView, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::HashSet;

/// The hub's building id.
pub const HUB: &str = "networkhub";
pub const HUB_BLOCK: &str = "foundry_settlements:hut_networkhub";
pub const TERMINAL_BLOCK: &str = "foundry_settlements:building_terminal";
/// Terminals players set down themselves, per colony.
pub const MAX_LOOSE: usize = 64;
/// How far from its hut block a terminal is looked for first.
pub const REACH: i32 = 5;
/// Ticks before a hut with no free floor cell is looked at again.
const RETRY: u64 = 1200;
#[cfg(test)]
thread_local!(pub(crate) static HELD_SCANS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// The ground each order holds, tagged by its hut.
type Held = Vec<(Pos, (Pos, Pos))>;

/// The colony's building terminals (saved).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetHub {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub huts: Vec<HutTerminal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loose: Vec<Pos>,
}

impl NetHub {
    pub fn is_empty(&self) -> bool {
        self.huts.is_empty() && self.loose.is_empty()
    }
}

/// One hut's terminal cell, chosen once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HutTerminal {
    /// The hut's origin (its hut block).
    pub hut: Pos,
    pub at: Pos,
    /// Whether the terminal stood there when last seen.
    #[serde(default)]
    pub standing: bool,
}

/// Whether the hub may be built or upgraded: AE2 installed and the networked colony researched.
pub fn hub_gate(camp: &Camp) -> Result<(), Line> {
    if !camp.rt.ae2 {
        return Err(line!(
            "error.foundry_settlements.needs_ae2",
            "the Network Hub needs AE2"
        ));
    }
    if !research_tree::networked_unlocked(camp) {
        return Err(line!(
            "error.foundry_settlements.needs_research",
            "the %s needs the %s research",
            super::building::title(HUB),
            super::research_text::node_by_id(NETWORKED_COLONY)
        ));
    }
    Ok(())
}

/// A player uses the terminal at `pos`: the colony holding it must let them in and be networked.
pub fn use_terminal(camps: &mut [Camp], player: u128, pos: Pos) -> Result<(), Line> {
    let list: Vec<Claim> = camps.iter().map(Claim::of).collect();
    let Some(i) = claims::claimed_by(&list, pos) else {
        return Err(line!(
            "message.foundry_settlements.net_off_land",
            "This terminal only works on a colony's land."
        ));
    };
    if !list[i].admits(player) || !list[i].can(player, Action::OpenContainer) {
        return Err(line!(
            "message.foundry_settlements.net_no_access",
            "You may not use this colony's network."
        ));
    }
    if !research_tree::networked_unlocked(&camps[i]) {
        return Err(line!(
            "message.foundry_settlements.net_not_networked",
            "This colony is not networked: research Networked Colony first."
        ));
    }
    camps[i].track_terminal(pos);
    Ok(())
}

/// A full block the network cable can be laid in place of.
pub fn full_block(id: &str) -> bool {
    const NOT: [&str; 9] = [
        "stairs", "slab", "_wall", "fence", "door", "pane", "torch", "button", "plate",
    ];
    const FULL: [&str; 22] = [
        "_planks",
        "_log",
        "_wood",
        "stone",
        "bricks",
        "dirt",
        "grass_block",
        "_concrete",
        "terracotta",
        "andesite",
        "diorite",
        "granite",
        "deepslate",
        "_tiles",
        "_tile",
        "basalt",
        "tuff",
        "quartz_block",
        "timber_frame",
        "podzol",
        "netherrack",
        "wart_block",
    ];
    let name = id.rsplit(':').next().unwrap_or(id);
    !NOT.iter().any(|n| name.contains(n)) && FULL.iter().any(|f| name.ends_with(f))
}

/// Whether the terminal stands at `p`; None where the chunk isn't loaded.
fn stands(w: &dyn World, p: Pos) -> Option<bool> {
    match w.block(p) {
        BlockView::Unloaded => None,
        b => Some(b.id() == Some(TERMINAL_BLOCK)),
    }
}

fn step(p: Pos, d: Pos) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

fn beside(p: Pos) -> [Pos; 4] {
    [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]].map(|d| step(p, d))
}

impl Camp {
    /// The building terminal of the hut whose workstation is `hut`, once it stands in a networked colony; the
    /// network cable goes in the cell below it.
    pub fn network_terminal(&self, hut: Pos) -> Option<Pos> {
        if !research_tree::networked_unlocked(self) {
            return None;
        }
        let origin = self.workplaces.iter().find(|wp| wp.station == hut)?.origin;
        self.net
            .huts
            .iter()
            .find(|t| t.hut == origin && t.standing)
            .map(|t| t.at)
    }

    /// Whether the hub's network is powered and working (written by the engine each tick).
    pub fn network_online(&self) -> bool {
        research_tree::networked_unlocked(self) && self.rt.net_online
    }

    /// The standing terminal of the Network Hub, where the engine reads the network's state.
    pub fn hub_terminal(&self) -> Option<Pos> {
        let hub = self.workplaces.iter().find(|wp| wp.building_id() == HUB)?;
        self.network_terminal(hub.station)
    }

    /// Every terminal that is a node of the colony's network.
    pub fn terminals(&self) -> impl Iterator<Item = Pos> + '_ {
        let huts = self.net.huts.iter().filter(|t| t.standing).map(|t| t.at);
        huts.chain(self.net.loose.iter().copied())
    }

    /// Whether `p` holds a hut's terminal, which an upgrade must not clear.
    pub fn keeps_terminal(&self, p: Pos) -> bool {
        self.net.huts.iter().any(|t| t.standing && t.at == p)
    }

    /// Remembers the terminal at `p` (set down or used by a player) so it joins the network.
    pub fn track_terminal(&mut self, p: Pos) {
        if let Some(t) = self.net.huts.iter_mut().find(|t| t.at == p) {
            t.standing = true;
        } else if !self.net.loose.contains(&p) && self.net.loose.len() < MAX_LOOSE {
            self.net.loose.push(p);
        }
    }

    /// Whether every hut is owed a terminal: a networked colony (AE2 loaded) with a Network Hub.
    pub fn hubbed(&self) -> bool {
        research_tree::networked_unlocked(self)
            && self.workplaces.iter().any(|wp| wp.building_id() == HUB)
    }

    /// Under a hub a hut's new order holds its terminal, in the hut's own cell if free; else it holds none.
    pub(super) fn fit_terminal(&self, bp: &mut Blueprint, origin: Pos, rot: u8) {
        if !spoke(bp) {
            return;
        }
        if !self.hubbed() {
            bp.parts.retain(|p| p.block != TERMINAL_BLOCK);
            return;
        }
        if bp.parts.iter().any(|p| p.block == TERMINAL_BLOCK) {
            return;
        }
        let site = Site::of(bp, origin, rot);
        // A terminal that already stands takes no new ground.
        let kept = self
            .net
            .huts
            .iter()
            .find(|t| t.hut == origin)
            .filter(|t| site.free(t.at) && !self.restricted(t.at))
            .filter(|t| t.standing || !self.anothers(&self.held_by_orders(), origin, t.at))
            .map(|t| t.at);
        let Some(at) = kept.or_else(|| self.planned_slot(&site, origin)) else {
            return;
        };
        bp.parts.push(Part {
            at: offset(origin, rot, at),
            block: TERMINAL_BLOCK.into(),
            item: TERMINAL_BLOCK.into(),
            facing: None,
            props: Vec::new(),
        });
    }

    /// Once the hub is gone no hut waits for a terminal: open orders drop the one that does not stand.
    pub(super) fn drop_terminal_parts(&mut self, w: &dyn World) {
        if self.hubbed() {
            return;
        }
        for o in 0..self.orders.len() {
            let order = &self.orders[o];
            if order.done || order.kind == Kind::Remove || !spoke(&order.blueprint) {
                continue;
            }
            let parts = &order.blueprint.parts;
            let Some(i) = parts.iter().position(|p| p.block == TERMINAL_BLOCK) else {
                continue;
            };
            if stands(w, order.part_pos(i)) == Some(true) {
                continue;
            }
            let id = order.id;
            self.drop_order_work(id);
            self.orders[o].blueprint.parts.remove(i);
            self.rt.last_plan = None;
        }
    }

    /// The terminal part of the hut's standing blueprint, as (order, part).
    fn terminal_part(&self, origin: Pos) -> Option<(usize, usize)> {
        let o = self
            .orders
            .iter()
            .rposition(|o| o.done && !o.ghosts && o.origin == origin)?;
        let parts = &self.orders[o].blueprint.parts;
        let i = parts.iter().position(|p| p.block == TERMINAL_BLOCK)?;
        Some((o, i))
    }

    /// Notes which terminals stand, and under a hub has a builder give every standing hut one.
    pub(super) fn plan_net(&mut self, w: &dyn World) {
        self.sync_terminals(w);
        if !self.hubbed() {
            let cells = self.net.huts.iter().map(|t| t.at).collect();
            self.drop_terminal_orders(&cells);
            self.rt.net_why.clear();
            return;
        }
        let Some(hub) = self
            .workplaces
            .iter()
            .find(|wp| wp.building_id() == HUB)
            .map(|wp| wp.origin)
        else {
            return;
        };
        // The hub's terminal is part of its blueprint.
        let part = self
            .orders
            .iter()
            .rev()
            .filter(|o| o.done && !o.ghosts && o.origin == hub)
            .find_map(|o| {
                o.blueprint
                    .parts
                    .iter()
                    .position(|p| p.block == TERMINAL_BLOCK)
                    .map(|i| o.part_pos(i))
            });
        if let Some(at) = part {
            self.set_terminal(w, hub, at);
        }
        let huts: Vec<(Pos, Pos)> = self
            .workplaces
            .iter()
            .filter(|wp| wp.building_id() != HUB && wp.upgrading.is_none())
            .map(|wp| (wp.origin, wp.station))
            .collect();
        let now = w.time();
        // Gathered at most once a pass: it reads every blueprint.
        let held = OnceCell::<Held>::new();
        for (origin, station) in huts {
            if self.orders.iter().any(|o| !o.done && o.origin == origin) {
                self.rt.net_why.remove(&origin);
                continue;
            }
            // A cell another hut has taken since is left, unless the terminal already stands there.
            let usable = |at: &Pos| match w.block(*at) {
                BlockView::Unloaded => true,
                BlockView::Air => {
                    !self.anothers(held.get_or_init(|| self.held_by_orders()), origin, *at)
                }
                _ => stands(w, *at) == Some(true),
            };
            let own = self.terminal_part(origin);
            let kept = own
                .map(|(o, i)| self.orders[o].part_pos(i))
                .filter(usable)
                .or_else(|| {
                    let entry = self.net.huts.iter().find(|t| t.hut == origin);
                    entry.map(|t| t.at).filter(usable)
                });
            let at = match kept {
                Some(at) => at,
                None => {
                    if self
                        .rt
                        .net_retry
                        .get(&origin)
                        .is_some_and(|&until| now < until)
                    {
                        continue;
                    }
                    let held = held.get_or_init(|| self.held_by_orders());
                    let Some(at) = self.terminal_slot(w, held, origin, station) else {
                        self.rt.net_retry.insert(origin, now + RETRY);
                        let why = line!(
                            "message.foundry_settlements.net_terminal_no_cell",
                            "No free floor spot for this hut's network terminal. It is tried again."
                        );
                        self.rt.net_why.insert(origin, why);
                        continue;
                    };
                    at
                }
            };
            self.set_terminal(w, origin, at);
            // A moved terminal moves in the standing blueprint too, so a repair wants it where it is.
            if let Some((o, i)) = own {
                let order = &mut self.orders[o];
                order.blueprint.parts[i].at = offset(order.origin, order.rot, at);
            }
            if w.block(at) != BlockView::Air {
                if stands(w, at) == Some(true) {
                    self.rt.net_why.remove(&origin);
                }
                continue;
            }
            let ordered = self
                .block_orders
                .iter()
                .any(|o| o.pos == at && orders_terminal(&o.kind));
            let refused = if ordered {
                None
            } else {
                let place = BlockOrderKind::Place {
                    item: TERMINAL_BLOCK.into(),
                    block: TERMINAL_BLOCK.into(),
                };
                self.add_block_order(w, self.owner, at, place).err()
            };
            match refused {
                // Asked again at the next pass.
                Some(reason) => {
                    let why = line!(
                        "message.foundry_settlements.net_terminal_refused",
                        "The order for this hut's network terminal was refused (%s). It is tried again.",
                        reason.line()
                    );
                    self.rt.net_why.insert(origin, why);
                }
                None => {
                    self.rt.net_why.remove(&origin);
                }
            }
        }
    }

    /// Drops the entries of huts that are gone and reads which terminals still stand.
    fn sync_terminals(&mut self, w: &dyn World) {
        let origins: HashSet<Pos> = self.workplaces.iter().map(|wp| wp.origin).collect();
        let gone: HashSet<Pos> = self
            .net
            .huts
            .iter()
            .filter(|t| !origins.contains(&t.hut))
            .map(|t| t.at)
            .collect();
        self.drop_terminal_orders(&gone);
        self.net.huts.retain(|t| origins.contains(&t.hut));
        self.rt.net_why.retain(|hut, _| origins.contains(hut));
        for t in &mut self.net.huts {
            if let Some(standing) = stands(w, t.at) {
                t.standing = standing;
            }
        }
        self.net.loose.retain(|&p| stands(w, p) != Some(false));
    }

    /// Withdraws the terminal orders at `cells`; whatever else is ordered there stays.
    fn drop_terminal_orders(&mut self, cells: &HashSet<Pos>) {
        self.block_orders
            .retain(|o| !(cells.contains(&o.pos) && orders_terminal(&o.kind)));
    }

    /// Reads every blueprint, so a pass over the huts gathers it once.
    fn held_by_orders(&self) -> Held {
        #[cfg(test)]
        HELD_SCANS.set(HELD_SCANS.get() + 1);
        let orders = self.orders.iter().filter(|o| !o.ghosts);
        orders
            .flat_map(|o| o.held().map(move |ground| (o.origin, ground)))
            .collect()
    }

    /// Whether another hut holds `c`, so the terminal of the hut at `origin` may not take it.
    fn anothers(&self, held: &Held, origin: Pos, c: Pos) -> bool {
        held.iter()
            .any(|&(hut, ground)| hut != origin && overlaps(ground, (c, c)))
            || self.net.huts.iter().any(|t| t.hut != origin && t.at == c)
    }

    fn set_terminal(&mut self, w: &dyn World, hut: Pos, at: Pos) {
        let standing = stands(w, at);
        match self.net.huts.iter_mut().find(|t| t.hut == hut) {
            Some(t) => {
                t.standing = standing.unwrap_or(t.standing && t.at == at);
                t.at = at;
            }
            None => self.net.huts.push(HutTerminal {
                hut,
                at,
                standing: standing.unwrap_or(false),
            }),
        }
        self.net.loose.retain(|&p| p != at);
    }

    /// A free floor cell in or beside the hut over a full block: the hut's own floor, under a roof and against
    /// a wall before anything else.
    fn terminal_slot(&self, w: &dyn World, held: &Held, origin: Pos, station: Pos) -> Option<Pos> {
        let mut parts = HashSet::new();
        let mut floor = HashSet::new();
        for o in self
            .orders
            .iter()
            .filter(|o| o.done && !o.ghosts && o.origin == origin)
        {
            for (i, part) in o.blueprint.parts.iter().enumerate() {
                let at = o.part_pos(i);
                parts.insert(at);
                let turn = part.facing.map(|f| (f + o.rot) % 4);
                parts.extend(blueprint::second_half(&part.block, at, turn).map(|half| half.0));
                if full_block(&part.block) {
                    floor.insert(at);
                }
            }
        }
        let claim = Claim::of(self);
        let by_station = beside(station);
        let mut ways = super::net_road::WaysOut::new(w, &parts);
        let mut best: Option<((bool, bool, bool, bool, bool, i32, usize, Pos), Pos)> = None;
        for (rank, dy) in [0, -1, 1, -2, 2].into_iter().enumerate() {
            for dx in -REACH..=REACH {
                for dz in -REACH..=REACH {
                    let c = step(origin, [dx, dy, dz]);
                    let below = step(c, [0, -1, 0]);
                    if parts.contains(&c) || self.anothers(held, origin, c) {
                        continue;
                    }
                    let score = (
                        !ways.from(below),
                        !floor.contains(&below),
                        !(1..=6).any(|k| parts.contains(&step(c, [0, k, 0]))),
                        by_station.contains(&c),
                        !beside(c).iter().any(|s| floor.contains(s)),
                        dx.abs() + dz.abs(),
                        rank,
                        c,
                    );
                    if best.is_some_and(|(b, _)| b <= score)
                        || w.block(c) != BlockView::Air
                        || !claim.holds(c)
                        || self.restricted(c)
                    {
                        continue;
                    }
                    if !w
                        .block(below)
                        .id()
                        .is_some_and(|id| full_block(id) || id == CABLE_BLOCK)
                    {
                        continue;
                    }
                    if beside(c)
                        .iter()
                        .any(|&s| w.block(s).id().is_some_and(|id| id.ends_with("_door")))
                    {
                        continue;
                    }
                    best = Some((score, c));
                }
            }
        }
        best.map(|(_, c)| c)
    }

    /// The terminal's cell in a building not yet standing, read from the blueprint alone.
    fn planned_slot(&self, site: &Site, origin: Pos) -> Option<Pos> {
        let claim = Claim::of(self);
        let held = self.held_by_orders();
        let by_station = beside(site.station);
        // Last resort for a blueprint with little but its hut block: the cells beside the station.
        let bare = by_station.map(|s| step(s, [0, -1, 0]));
        let mut cells: Vec<_> = site
            .floor
            .iter()
            .chain(&site.ground)
            .chain(&site.parts)
            .chain(&bare)
            .map(|&under| step(under, [0, 1, 0]))
            .filter(|&c| {
                site.free(c)
                    && !site.ground.contains(&c)
                    && claim.holds(c)
                    && !self.restricted(c)
                    && !self.anothers(&held, origin, c)
                    && !beside(c).iter().any(|s| site.doors.contains(s))
            })
            .map(|c| {
                let [dx, dy, dz] = std::array::from_fn(|k| (c[k] - origin[k]).abs());
                let below = step(c, [0, -1, 0]);
                let support = if site.floor.contains(&below) {
                    0
                } else if site.ground.contains(&below) {
                    1
                } else if site.parts.contains(&below) {
                    2
                } else {
                    3
                };
                let score = (
                    support,
                    dx > REACH || dz > REACH || dy > 2,
                    !site.air.is_empty() && !site.air.contains(&c),
                    !(1..=6).any(|k| site.parts.contains(&step(c, [0, k, 0]))),
                    by_station.contains(&c),
                    !beside(c).iter().any(|s| site.floor.contains(s)),
                    dx + dz,
                    dy,
                );
                (score, c)
            })
            .collect();
        cells.sort_unstable();
        let mut ways = super::net_road::WaysOut::planned(
            &site.parts,
            &site.floor,
            &site.ground,
            &site.air,
            site.station[1] - 1,
        );
        cells
            .iter()
            .find(|(_, c)| ways.from(step(*c, [0, -1, 0])))
            .or_else(|| cells.first())
            .map(|&(_, c)| c)
    }
}

/// A hut that is owed a terminal beside its own blocks: every workplace but the hub.
pub(super) fn spoke(bp: &Blueprint) -> bool {
    bp.workplace().is_some() && bp.building_id().as_deref() != Some(HUB)
}

/// Whether a block order sets down a terminal.
fn orders_terminal(kind: &BlockOrderKind) -> bool {
    matches!(kind, BlockOrderKind::Place { item, .. } if item == TERMINAL_BLOCK)
}

/// `at` as a blueprint offset from `origin` under rotation `rot`.
fn offset(origin: Pos, rot: u8, at: Pos) -> Pos {
    let from = [at[0] - origin[0], at[1] - origin[1], at[2] - origin[2]];
    blueprint::rotate(from, 4 - rot % 4)
}

/// Parts the cable under a terminal must not replace.
const NOT_UNDER: [&str; 8] = [
    "chest", "barrel", "furnace", "smoker", "table", "door", "_bed", "ladder",
];

/// A blueprint's cells in the world.
struct Site {
    /// Every cell a part fills.
    parts: HashSet<Pos>,
    /// Cells that are neither a terminal's nor its cable's: graves, a mine's shaft, huts, fittings.
    reserved: HashSet<Pos>,
    floor: HashSet<Pos>,
    ground: HashSet<Pos>,
    air: HashSet<Pos>,
    doors: Vec<Pos>,
    station: Pos,
}

impl Site {
    fn of(bp: &Blueprint, origin: Pos, rot: u8) -> Site {
        let world = |at: Pos| step(origin, blueprint::rotate(at, rot));
        let mut parts = HashSet::new();
        let mut floor = HashSet::new();
        let mut doors = Vec::new();
        let mut reserved: HashSet<Pos> = super::mine_shaft::shaft_cells(bp, origin, rot)
            .into_iter()
            .chain(bp.graves.iter().map(|g| world(g.0)))
            .collect();
        for part in &bp.parts {
            let at = world(part.at);
            let mut cells = vec![at];
            let turn = part.facing.map(|f| (f + rot) % 4);
            // An unturned bed may lie any way, as the survey reads it.
            let turns = turn.map_or_else(|| vec![0, 1, 2, 3], |t| vec![t]);
            for t in turns {
                let halves = blueprint::companions(&part.block, at, Some(t));
                cells.extend(halves.into_iter().map(|half| half.0));
            }
            if super::site::is_protected(&part.block, false)
                || NOT_UNDER.iter().any(|n| part.block.contains(n))
            {
                reserved.extend(cells.iter().copied());
            }
            parts.extend(cells);
            if full_block(&part.block) {
                floor.insert(at);
            }
            if part.block.ends_with("_door") {
                doors.push(at);
            }
        }
        let volume = bp.volume.as_ref();
        Site {
            reserved,
            floor,
            ground: volume.map_or_else(HashSet::new, |v| v.ground().map(world).collect()),
            air: volume.map_or_else(HashSet::new, |v| v.air().map(world).collect()),
            doors,
            station: bp.station().map_or(origin, world),
            parts,
        }
    }

    fn free(&self, c: Pos) -> bool {
        let below = step(c, [0, -1, 0]);
        !self.parts.contains(&c) && !self.reserved.contains(&c) && !self.reserved.contains(&below)
    }
}
