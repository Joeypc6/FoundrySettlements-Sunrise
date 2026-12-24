//! NET7/NET10 (#485, #488): the Network Hub hut and the building terminals of a networked colony.

use super::blueprint;
use super::camp::Camp;
use super::claims::{self, Claim};
use super::jobs::BlockOrderKind;
use super::net_cable::CABLE_BLOCK;
use super::permissions::Action;
use super::research_tree::{self, NETWORKED_COLONY};
use super::{BlockView, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The hub's building id.
pub const HUB: &str = "networkhub";
pub const HUB_BLOCK: &str = "foundry_settlements:hut_networkhub";
pub const TERMINAL_BLOCK: &str = "foundry_settlements:building_terminal";
/// Terminals players set down themselves, per colony.
pub const MAX_LOOSE: usize = 64;
/// How far from its hut block a terminal may stand.
pub const REACH: i32 = 5;
/// Ticks before a hut with no free floor cell is looked at again.
const RETRY: u64 = 1200;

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
    const FULL: [&str; 20] = [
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

    /// Notes which terminals stand, and in a networked colony with a hub has a builder give every hut one.
    pub(super) fn plan_net(&mut self, w: &dyn World) {
        self.sync_terminals(w);
        if !research_tree::networked_unlocked(self) {
            let huts = &self.net.huts;
            self.block_orders
                .retain(|o| !huts.iter().any(|t| t.at == o.pos));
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
        for (origin, station) in huts {
            if self.orders.iter().any(|o| !o.done && o.origin == origin) {
                continue;
            }
            let kept = self
                .net
                .huts
                .iter()
                .find(|t| t.hut == origin)
                .map(|t| t.at)
                .filter(|&at| {
                    matches!(w.block(at), BlockView::Air | BlockView::Unloaded)
                        || stands(w, at) == Some(true)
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
                    let Some(at) = self.terminal_slot(w, origin, station) else {
                        self.rt.net_retry.insert(origin, now + RETRY);
                        continue;
                    };
                    at
                }
            };
            self.set_terminal(w, origin, at);
            if w.block(at) == BlockView::Air && !self.block_orders.iter().any(|o| o.pos == at) {
                let place = BlockOrderKind::Place {
                    item: TERMINAL_BLOCK.into(),
                    block: TERMINAL_BLOCK.into(),
                };
                // Refused (restricted zone, too many orders): asked again at the next pass.
                let _ = self.add_block_order(w, self.owner, at, place);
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
        self.block_orders.retain(|o| !gone.contains(&o.pos));
        self.net.huts.retain(|t| origins.contains(&t.hut));
        for t in &mut self.net.huts {
            if let Some(standing) = stands(w, t.at) {
                t.standing = standing;
            }
        }
        self.net.loose.retain(|&p| stands(w, p) != Some(false));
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
    fn terminal_slot(&self, w: &dyn World, origin: Pos, station: Pos) -> Option<Pos> {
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
        // Whether a cable can go from under the cell straight down to natural ground.
        let way_out = |below: Pos| {
            let cell = |k: i32| step(below, [0, -k, 0]);
            let buried = |p: Pos| {
                w.block(p).id().is_some_and(full_block)
                    && beside(p).iter().all(|&s| w.block(s).id().is_some())
            };
            (1..=super::net_road::MAX_DROP)
                .take_while(|&k| buried(cell(k)))
                .any(|k| !parts.contains(&cell(k)))
        };
        let mut best: Option<((bool, bool, bool, bool, bool, i32, usize, Pos), Pos)> = None;
        for (rank, dy) in [0, -1, 1, -2, 2].into_iter().enumerate() {
            for dx in -REACH..=REACH {
                for dz in -REACH..=REACH {
                    let c = step(origin, [dx, dy, dz]);
                    let below = step(c, [0, -1, 0]);
                    if parts.contains(&c)
                        || self.net.huts.iter().any(|t| t.hut != origin && t.at == c)
                    {
                        continue;
                    }
                    let score = (
                        !way_out(below),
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
}
