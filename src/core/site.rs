//! The building site: what an order digs out before its blocks go up, and what it never digs.

use super::blueprint;
use super::camp::{BuildOrder, Camp, ZoneKind, PLACE_WINDOW};
use super::construction::Kind;
use super::jobs::{Detail, Job, JobKey};
use super::{BlockView, Pos, Reason, ToolKind, World};
use crate::line;
use std::collections::{HashMap, HashSet};

/// Fill material placed into hollow solid-ground cells under a blueprint.
pub const FILL_BLOCK: &str = "minecraft:dirt";

/// What stands between an order and its blocks.
#[derive(Debug, Default)]
pub struct Survey {
    /// Blocks to dig out, top-down.
    pub dig: Vec<Pos>,
    /// Hollow solid-ground cells to fill, bottom-up.
    pub fill: Vec<Pos>,
    /// The first block in the way that is never dug, and its id.
    pub blocked: Option<(Pos, String)>,
    pub unloaded: bool,
}

/// Fluids and fire have no block to dig; filth is cleared by placing over it or by cleaners.
fn nothing_to_dig(id: &str) -> bool {
    matches!(id, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column" | "minecraft:fire" | "minecraft:soul_fire") || super::beauty::is_filth_block(id)
}

fn unbreakable(id: &str) -> bool {
    let id = super::short(id);
    matches!(id, "bedrock" | "barrier" | "end_portal" | "end_portal_frame" | "nether_portal" | "reinforced_deepslate" | "structure_block" | "jigsaw") || id.ends_with("command_block")
}

/// The tool a block needs to drop itself when dug.
pub fn dug_with(id: &str) -> Option<ToolKind> {
    let short = super::short(id);
    let rock = super::filth_sources::is_rock(id) || short.ends_with("terracotta") || matches!(short, "smooth_basalt" | "mossy_cobblestone" | "obsidian" | "magma_block");
    rock.then_some(ToolKind::Pickaxe)
}

pub fn is_protected(id: &str, is_container: bool) -> bool {
    id == super::damage::TOWN_HALL
        || id.starts_with("foundry_settlements:hut_")
        || id == super::corpses::NAMED_GRAVE
        || unbreakable(id)
        || is_container
}

fn protected(order: &BuildOrder, w: &dyn World, p: Pos, id: &str) -> bool {
    is_protected(id, w.container(p).is_some_and(|held| !order.clear || !held.is_empty()))
}

impl Camp {
    /// Reads the order's site: what to dig out, and the first protected block in the way.
    pub fn survey(&self, order: &BuildOrder, w: &dyn World) -> Survey {
        let mut out = Survey::default();
        if order.kind == Kind::Remove {
            return out;
        }
        let mut found: Vec<(Pos, String)> = Vec::new();
        let mut wanted: HashSet<Pos> = (0..order.blueprint.parts.len()).map(|i| order.part_pos(i)).collect();
        for (i, part) in order.blueprint.parts.iter().enumerate() {
            let at = order.part_pos(i);
            let turn = part.facing.map(|f| (f + order.rot) % 4);
            // Which way an unturned bed lies is the placer's: any side may be its head.
            let turns = if turn.is_some() { vec![turn] } else { (0..4).map(Some).collect() };
            let halves: Vec<Pos> = turns.into_iter().filter_map(|t| blueprint::second_half(&part.block, at, t)).map(|half| half.0).collect();
            let known = halves.first().copied().filter(|_| halves.len() == 1);
            wanted.extend(halves);
            for p in std::iter::once(at).chain(known) {
                match w.block(p) {
                    BlockView::Unloaded => out.unloaded = true,
                    BlockView::Block { id, .. } if !blueprint::same_block(&id, &part.block) && !nothing_to_dig(&id) => found.push((p, id)),
                    _ => {}
                }
            }
        }
        // A repair puts blocks back and clears nothing else.
        if order.kind != Kind::Repair && !order.ghosts {
            let neighbours: Vec<(Pos, Pos)> = self.orders.iter().filter(|o| !o.ghosts && o.origin != order.origin).map(BuildOrder::plot).collect();
            let theirs = |p: Pos| {
                wanted.contains(&p)
                    || neighbours.iter().any(|b| super::camp::overlaps(*b, (p, p)))
                    || self.zones.iter().any(|z| z.kind == ZoneKind::Restricted && z.contains(p))
            };
            let mut air = |p: Pos| {
                if theirs(p) {
                    return;
                }
                match w.block(p) {
                    BlockView::Unloaded => out.unloaded = true,
                    BlockView::Block { id, .. } if !nothing_to_dig(&id) && id != super::corpses::BLOCK => {
                        // A gravestone outlives its building's upgrade.
                        if !(order.clear && id == super::corpses::NAMED_GRAVE) {
                            found.push((p, id));
                        }
                    }
                    _ => {}
                }
            };
            match &order.blueprint.volume {
                Some(volume) => {
                    volume.air().for_each(|at| air(order.at(at)));
                    for at in volume.ground() {
                        let p = order.at(at);
                        if theirs(p) {
                            continue;
                        }
                        match w.block(p) {
                            BlockView::Unloaded => out.unloaded = true,
                            BlockView::Air => out.fill.push(p),
                            BlockView::Block { id, .. } if nothing_to_dig(&id) => out.fill.push(p),
                            BlockView::Block { .. } => {}
                        }
                    }
                }
                // An upgrade saved before blueprints had volumes clears its bounds above the floor.
                None if order.clear => {
                    let (min, max) = order.bounds();
                    for y in (min[1] + 1)..=max[1] {
                        for x in min[0]..=max[0] {
                            for z in min[2]..=max[2] {
                                air([x, y, z]);
                            }
                        }
                    }
                }
                None => {}
            }
            out.fill.sort_by_key(|p| (p[1], p[0], p[2]));
        }
        found.sort_by_key(|(p, _)| (std::cmp::Reverse(p[1]), p[0], p[2]));
        for (p, id) in found {
            // A door's upper half goes with its lower half.
            if id.ends_with("_door") && w.block([p[0], p[1] - 1, p[2]]).id() == Some(id.as_str()) {
                continue;
            }
            if protected(order, w, p, &id) {
                // A repair of ghosts leaves a chest or grave that took a block's place and does the rest.
                if !order.ghosts && out.blocked.is_none() {
                    out.blocked = Some((p, id));
                }
                continue;
            }
            out.dig.push(p);
        }
        out
    }

    /// Puts the next blocks to dig on the board. True while the order's own blocks have to wait.
    pub(super) fn plan_clearing(&self, order: &BuildOrder, survey: &Survey, w: &dyn World, board: &mut Vec<Job>) -> bool {
        let key = |p: Pos| JobKey::Clear { order: order.id, pos: p };
        // What just failed waits without holding a place in the window.
        let (late, ready): (Vec<Pos>, Vec<Pos>) = survey.dig.iter().copied().partition(|&p| self.rt.backoff.contains_key(&key(p)));
        for p in ready.into_iter().take(PLACE_WINDOW).chain(late.into_iter().take(PLACE_WINDOW)) {
            let tool = w.block(p).id().and_then(dug_with);
            board.push(Job { key: key(p), at: p, urgent: order.urgent, detail: Detail::Clear { tool } });
        }
        // What nobody can get at doesn't hold the rest up.
        survey.dig.iter().any(|&p| !matches!(self.blocked(&key(p)), Some(Reason::NoPath)))
    }

    /// Puts the next hollow ground cells to fill on the board. True while blueprint parts have to wait.
    pub(super) fn plan_fill(&self, order: &BuildOrder, survey: &Survey, board: &mut Vec<Job>) -> bool {
        let key = |p: Pos| JobKey::Fill { order: order.id, pos: p };
        let (late, ready): (Vec<Pos>, Vec<Pos>) = survey.fill.iter().copied().partition(|&p| self.rt.backoff.contains_key(&key(p)));
        for p in ready.into_iter().take(PLACE_WINDOW).chain(late.into_iter().take(PLACE_WINDOW)) {
            let k = key(p);
            let attempt = self.rt.attempts.get(&k).copied().unwrap_or(0);
            board.push(Job {
                key: k,
                at: p,
                urgent: order.urgent,
                detail: Detail::Place {
                    pos: p,
                    item: FILL_BLOCK.into(),
                    block: FILL_BLOCK.into(),
                    yaw: None,
                    stand: order.stand_at(p, attempt),
                    props: Vec::new(),
                },
            });
        }
        survey.fill.iter().any(|&p| !matches!(self.blocked(&key(p)), Some(Reason::NoPath)))
    }

    /// Done and total steps for an order, counting clearing and filling alongside blueprint parts.
    pub fn order_progress(&self, order: &BuildOrder, w: &dyn World) -> (u32, u32) {
        let survey = self.survey(order, w);
        let clear_total = order.clear_total.max(survey.dig.len() as u32);
        let clear_done = clear_total.saturating_sub(survey.dig.len() as u32);
        let fill_total = order.fill_total.max(survey.fill.len() as u32);
        let fill_done = fill_total.saturating_sub(survey.fill.len() as u32);
        let parts_total = order.blueprint.parts.len() as u32;
        let parts_done = (0..order.blueprint.parts.len()).filter(|&k| self.part_done(w, order, k)).count() as u32;
        (clear_done + fill_done + parts_done, clear_total + fill_total + parts_total)
    }

    /// A protected block is in the way: the order's work stops until it is gone, and the colony is told once.
    pub(super) fn pause_order(&mut self, o: usize, blocked: (Pos, String), before: &HashMap<u32, (Pos, String)>) {
        let id = self.orders[o].id;
        let (block, at) = (super::short(&blocked.1).to_owned(), super::work_orders_ui::at(blocked.0));
        for i in self.drop_order_work(id) {
            self.colonists[i].status = line!("job.foundry_settlements.order_paused", "Paused: %s at %s is in the way", block.clone(), at.clone());
        }
        self.orders[o].claimed_by = None;
        self.orders[o].claimed_hut = None;
        if before.get(&id) != Some(&blocked) {
            self.rt.notices.push(line!("message.foundry_settlements.order_paused", "Order #%s is paused: the %s at %s is in the way and is never dug.", id, block, at));
        }
        self.rt.paused.insert(id, blocked);
    }
}
