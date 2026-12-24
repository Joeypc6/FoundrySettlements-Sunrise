//! What a mine building (#687) and a quarry (#688) share: what a planned cell needs, what may be
//! dug, stops, the saved state, supplies and the hut chest that haulers empty.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::camp::{BuildOrder, Camp, Workplace};
use super::claims::Claim;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::mine_hazard::{self, Hazard};
use super::{BlockView, ColonistId, Counts, Face, Pos, Reason, ToolKind, World};

/// Supplies taken in one trip to the stock.
const BATCH: u32 = 8;

/// What a planned cell holds once it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Want {
    Open,
    Ladder,
    Support,
    Torch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Done,
    Dig,
    Place,
    Unloaded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Stop {
    Hazard(Hazard),
    /// Another building, a claim, or a block no one dug out of the ground.
    Built,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteState {
    pub workplace: u32,
    /// The level the player chose, from 1; 0 works them in order.
    pub chosen: u8,
    /// Ore taken, by block id.
    pub finds: BTreeMap<String, u32>,
    /// Ore beside the tunnels still to take.
    pub veins: Vec<Pos>,
    /// Ore cells dug outside the plan, so their air reads as the mine's own.
    pub dug: Vec<Pos>,
    /// Where each level stands stopped, as of the last time it was worked.
    pub stops: BTreeSet<(u8, Pos, Stop)>,
    /// Hazards already reported.
    pub told: BTreeSet<(Pos, Hazard)>,
    /// Slices dug per level, over all its tunnels.
    pub reached: Vec<u8>,
    /// Levels (bit `level - 1`) with nothing to do until `revisit`.
    pub resting: u8,
    pub revisit: u64,
}

impl SiteState {
    /// Records a stop, and says a new hazard once.
    pub(crate) fn stop(&mut self, camp: &mut Camp, level: u8, at: Pos, stop: Stop) {
        self.stops.insert((level, at, stop));
        if let Stop::Hazard(hazard) = stop {
            if self.told.insert((at, hazard)) {
                camp.rt.notices.push(mine_hazard::notice(hazard, at));
            }
        }
    }
}

pub(crate) fn site<'a>(camp: &'a Camp, workplace: u32) -> Option<&'a SiteState> {
    camp.mine_sites.iter().find(|s| s.workplace == workplace)
}

pub(crate) fn load(camp: &Camp, workplace: u32) -> SiteState {
    site(camp, workplace).cloned().unwrap_or(SiteState {
        workplace,
        ..Default::default()
    })
}

pub(crate) fn store(camp: &mut Camp, state: SiteState) {
    match camp
        .mine_sites
        .iter_mut()
        .find(|s| s.workplace == state.workplace)
    {
        Some(slot) => *slot = state,
        None => camp.mine_sites.push(state),
    }
}

pub fn fluid(w: &dyn World, p: Pos) -> bool {
    w.is_water(p) || w.block_id(p).as_deref() == Some("minecraft:lava")
}

pub fn fluid_hazard(w: &dyn World, p: Pos) -> Option<Hazard> {
    if w.is_water(p) {
        Some(Hazard::Water)
    } else {
        (w.block_id(p).as_deref() == Some("minecraft:lava")).then_some(Hazard::Lava)
    }
}

pub fn torch(id: &str) -> bool {
    id.ends_with("torch")
}

pub fn state(w: &dyn World, p: Pos, want: Want) -> State {
    let view = w.block(p);
    if view == BlockView::Unloaded {
        return State::Unloaded;
    }
    let open = view == BlockView::Air;
    let id = view.id().unwrap_or("");
    let done = match want {
        Want::Open => open || torch(id),
        Want::Ladder => id == "minecraft:ladder",
        Want::Support => id.ends_with("_planks"),
        Want::Torch => torch(id),
    };
    match (done, open, want) {
        (true, ..) => State::Done,
        (false, true, Want::Open) => State::Done,
        (false, true, _) => State::Place,
        (false, false, _) => State::Dig,
    }
}

/// Ground a miner may take: rock, soil and ore, not anything a player or a builder put down.
pub fn natural(w: &dyn World, id: &str) -> bool {
    const GROUND: [&str; 29] = [
        "stone",
        "granite",
        "diorite",
        "andesite",
        "tuff",
        "deepslate",
        "dirt",
        "coarse_dirt",
        "rooted_dirt",
        "grass_block",
        "podzol",
        "mycelium",
        "gravel",
        "sand",
        "red_sand",
        "sandstone",
        "red_sandstone",
        "calcite",
        "dripstone_block",
        "pointed_dripstone",
        "smooth_basalt",
        "basalt",
        "blackstone",
        "netherrack",
        "clay",
        "mud",
        "terracotta",
        "moss_block",
        "snow_block",
    ];
    id.strip_prefix("minecraft:")
        .is_some_and(|s| GROUND.contains(&s))
        || super::ores::is_ore_block(id)
        || super::work::is_ore(id)
        || [
            "minecraft:base_stone_overworld",
            "minecraft:dirt",
            "minecraft:sand",
        ]
        .iter()
        .any(|tag| w.block_tagged(id, tag))
}

/// Whether `p` is under or in another building, a keep-out zone or someone else's claim. `home` is
/// the origin of the digging building, whose own ground is its to dig.
pub(crate) fn barred(camp: &Camp, w: &dyn World, p: Pos, home: Pos) -> bool {
    let under = |o: &BuildOrder| {
        if o.origin == home || o.blueprint.parts.is_empty() {
            return false;
        }
        let (lo, hi) = o.plot();
        p[0] >= lo[0] && p[0] <= hi[0] && p[2] >= lo[2] && p[2] <= hi[2] && p[1] <= hi[1]
    };
    camp.restricted(p)
        || camp.orders.iter().any(under)
        || w.foreign_claim(p, Claim::of(camp).heart())
}

/// Why the loaded cell `p` may not be dug, and where. `ours` tells the plan's own air from a cave;
/// nothing at or above `ceiling` counts as one.
pub(crate) fn blocked(
    camp: &Camp,
    w: &dyn World,
    p: Pos,
    home: Pos,
    ceiling: i32,
    ours: &dyn Fn(Pos) -> bool,
) -> Option<(Pos, Stop)> {
    if barred(camp, w, p, home) {
        return Some((p, Stop::Built));
    }
    if let Some(id) = w.block(p).id() {
        if fluid_hazard(w, p).is_none()
            && (!natural(w, id) || super::infest::miner_skip_nest(camp, p, id))
        {
            return Some((p, Stop::Built));
        }
    }
    mine_hazard::opened(p, w, ceiling, ours).map(|(hazard, at)| (at, Stop::Hazard(hazard)))
}

/// What a miner takes from the stock to build the mine; it is never carried back out as a find.
pub(crate) fn is_supply(item: &str) -> bool {
    item == "minecraft:ladder"
        || item == "minecraft:torch"
        || item.ends_with("_planks")
        || ToolKind::Pickaxe.matches(item)
        || ToolKind::Shovel.matches(item)
        || super::perish::is_food(item)
}

fn wanted(want: Want, item: &str) -> bool {
    match want {
        Want::Ladder => item == "minecraft:ladder",
        Want::Torch => item == "minecraft:torch",
        Want::Support => item.ends_with("_planks"),
        Want::Open => false,
    }
}

/// The item to set `want` with: one carried, else a batch to take from the stock first.
pub(crate) fn supply(
    camp: &Camp,
    w: &dyn World,
    want: Want,
    near: Pos,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<String, Reason> {
    if let Some((item, _)) = cargo.iter().find(|(k, n)| **n > 0 && wanted(want, k)) {
        return Ok(item.clone());
    }
    let missing = Reason::WaitingFor(match want {
        Want::Ladder => "minecraft:ladder".to_owned(),
        Want::Torch => "minecraft:torch".to_owned(),
        _ => "minecraft:oak_planks".to_owned(),
    });
    let Some((src, item)) = camp.source_where(w, near, |k| wanted(want, k)) else {
        return Err(missing);
    };
    let held: u32 = reserved
        .iter()
        .filter(|r| r.0 == src && r.1 == item)
        .map(|r| r.2)
        .sum();
    let n = camp
        .available(w, src, &item)
        .saturating_sub(held)
        .min(BATCH);
    if n == 0 {
        return Err(missing);
    }
    stages.push(camp.supply_take_stage(w, src, item.clone(), n));
    reserved.push((src, item.clone(), n));
    Ok(item)
}

/// The chests and racks of the workplace's finished building.
pub(crate) fn chests(camp: &Camp, w: &dyn World, wp: &Workplace) -> Vec<Pos> {
    let mut found = Vec::new();
    let Some(order) = camp
        .orders
        .iter()
        .rev()
        .find(|o| o.done && o.origin == wp.origin)
    else {
        return found;
    };
    for (i, part) in order.blueprint.parts.iter().enumerate() {
        if ["chest", "barrel", "rack"]
            .iter()
            .any(|e| part.block.ends_with(e))
        {
            let p = order.part_pos(i);
            if w.container(p).is_some() && !found.contains(&p) {
                found.push(p);
            }
        }
    }
    found
}

/// Where a miner hired at a mine building puts what it dug: its hut's chest, while that takes it.
pub(crate) fn unload_into(camp: &Camp, w: &dyn World, id: ColonistId, item: &str) -> Option<Pos> {
    if is_supply(item) {
        return None;
    }
    let job = camp.colonists.iter().find(|c| c.id == id)?.workplace?;
    let wp = camp
        .workplaces
        .iter()
        .find(|p| p.id == job && p.building_id() == "mine")?;
    chests(camp, w, wp).into_iter().find(|&p| {
        camp.accepts(p, item)
            && camp.reachable(p)
            && !camp.rt.no_room.contains_key(&(p, item.to_owned()))
            && (!w.is_colony_storage(p) || camp.may_use_colony_chest(w, p))
    })
}

/// A haul for each thing in the hut's chests that a stockpile takes.
pub(crate) fn plan_hauls(camp: &Camp, w: &dyn World, wp: &Workplace, board: &mut Vec<Job>) {
    for chest in chests(camp, w, wp) {
        if camp.rt.stockpiles.contains(&chest) {
            continue;
        }
        for (item, _) in w.container(chest).unwrap_or_default() {
            let count = camp.available(w, chest, &item);
            if count == 0 || is_supply(&item) {
                continue;
            }
            let Some(to) = camp.deposit_dest(&item, chest, &[]) else {
                continue;
            };
            board.push(Job {
                key: JobKey::MineHaul {
                    chest,
                    item: item.clone(),
                },
                at: chest,
                urgent: false,
                detail: Detail::MineHaul { item, to, count },
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_haul(
    camp: &Camp,
    w: &dyn World,
    chest: Pos,
    item: &str,
    count: u32,
    to: Pos,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let n = camp
        .available(w, chest, item)
        .min(count)
        .min(w.max_stack(item));
    if n == 0 {
        return Err(Reason::WaitingFor(item.to_owned()));
    }
    stages.push(camp.supply_take_stage(w, chest, item.to_owned(), n));
    reserved.push((chest, item.to_owned(), n));
    stages.push(Stage::new(
        to,
        Action::Put {
            to,
            face: Face::Up,
            item: item.to_owned(),
            count: n,
        },
    ));
    Ok(())
}
