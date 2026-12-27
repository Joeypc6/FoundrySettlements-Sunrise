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

/// Fill used when dirt is short: dug stone comes back as this.
pub const FILL_STONE: &str = "minecraft:cobblestone";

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
    matches!(id, "minecraft:water" | "minecraft:lava" | "foundry_settlements:event_lava" | "minecraft:bubble_column" | "minecraft:fire" | "minecraft:soul_fire") || super::beauty::is_filth_block(id)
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

/// The item a dug block gives back to the site's stock.
pub fn dug_item(id: &str) -> String {
    let short = super::short(id);
    match short {
        "grass_block" | "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mycelium"
        | "dirt_path" | "farmland" => FILL_BLOCK.to_owned(),
        "stone" => "minecraft:cobblestone".to_owned(),
        _ => id.to_owned(),
    }
}

/// What clearing the dug blocks gives back, per item.
pub fn dig_returns(dug: &[String]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for id in dug {
        let item = dug_item(id);
        match out.iter_mut().find(|(k, _)| *k == item) {
            Some(slot) => slot.1 += 1,
            None => out.push((item, 1)),
        }
    }
    out
}

/// The needs less what the site gives back while clearing.
pub fn net_needs(needs: Vec<(String, u32)>, returns: &[(String, u32)]) -> Vec<(String, u32)> {
    needs
        .into_iter()
        .map(|(item, n)| {
            let back = returns.iter().find(|(k, _)| *k == item).map_or(0, |r| r.1);
            (item, n.saturating_sub(back))
        })
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// Whether an upgrade keeps its old building standing: nothing is dug yet and a material is neither there nor makeable.
pub fn keeps_standing(clear: bool, dig_started: bool, missing: &[(String, u32)]) -> bool {
    clear
        && !dig_started
        && missing
            .iter()
            .any(|(item, n)| *n > 0 && blueprint::made(item).is_none())
}

/// How many fill cells are dirt and how many cobblestone: cobblestone (the dug stone) covers what dirt cannot.
pub fn fill_split(cells: u32, dirt_have: u32, cobble_spare: u32) -> (u32, u32) {
    let stone = cobble_spare.min(cells.saturating_sub(dirt_have));
    (cells - stone, stone)
}

/// The fill item of the cell at `rank` in the bottom-up list of `len` cells: the top `stone` cells are cobblestone.
pub fn fill_item_at(rank: usize, len: usize, stone: u32) -> &'static str {
    if stone > 0 && rank + stone as usize >= len { FILL_STONE } else { FILL_BLOCK }
}

/// Whether a first load must reach the staging chest before this item's first block goes up.
pub fn first_load_wait(staging: bool, haulers: bool, started: bool, staged: u32, in_stock: bool, delivery_failing: bool) -> bool {
    staging && haulers && !started && staged == 0 && in_stock && !delivery_failing
}

/// Hollow cells that carry a part above them; the rest of the hollow stays as it is.
pub fn carried_fill(fill: Vec<Pos>, parts: &[Pos]) -> Vec<Pos> {
    let mut top: HashMap<(i32, i32), i32> = HashMap::new();
    for p in parts {
        let slot = top.entry((p[0], p[2])).or_insert(p[1]);
        *slot = (*slot).max(p[1]);
    }
    fill.into_iter()
        .filter(|p| top.get(&(p[0], p[2])).is_some_and(|&y| y > p[1]))
        .collect()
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
            let halves: Vec<Pos> = turns.into_iter().flat_map(|t| blueprint::companions(&part.block, at, t)).map(|half| half.0).collect();
            wanted.extend(halves.iter().copied());
            // What must be dug is known for one second half, and for every cell of a turned big bed.
            let known = if halves.len() == 1 || (turn.is_some() && super::animals::big_beds::is_big(&part.block)) { halves.as_slice() } else { &[] };
            for p in std::iter::once(at).chain(known.iter().copied()) {
                match w.block(p) {
                    BlockView::Unloaded => out.unloaded = true,
                    BlockView::Block { id, .. } if !blueprint::stands(w, p, &id, &part.block) && !nothing_to_dig(&id) && !self.cable_here(p, &id) => found.push((p, id)),
                    _ => {}
                }
            }
        }
        // A repair puts blocks back and clears nothing else.
        if order.kind != Kind::Repair && !order.ghosts {
            let neighbours: Vec<(Pos, Pos)> = self.orders.iter().filter(|o| !o.ghosts && o.origin != order.origin).flat_map(BuildOrder::held).collect();
            let theirs = |p: Pos| {
                wanted.contains(&p)
                    || self.keeps_terminal(p)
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
            let parts: Vec<Pos> = (0..order.blueprint.parts.len())
                .map(|i| order.part_pos(i))
                .collect();
            out.fill = carried_fill(std::mem::take(&mut out.fill), &parts);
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
        // Blocks a builder holds in its queue stay listed and don't use up the window.
        let queued = self.queued_keys();
        let (held, ready): (Vec<Pos>, Vec<Pos>) = ready.into_iter().partition(|&p| queued.contains(&key(p)));
        for p in held.into_iter().chain(ready.into_iter().take(PLACE_WINDOW)).chain(late.into_iter().take(PLACE_WINDOW)) {
            let tool = w.block(p).id().and_then(dug_with);
            board.push(Job { key: key(p), at: p, urgent: order.urgent, detail: Detail::Clear { tool } });
        }
        // What nobody can get at doesn't hold the rest up.
        survey.dig.iter().any(|&p| !matches!(self.blocked(&key(p)), Some(Reason::NoPath)))
    }

    /// Puts the next hollow ground cells to fill on the board. True while blueprint parts have to wait.
    pub(super) fn plan_fill(&self, order: &BuildOrder, survey: &Survey, stone: u32, hold: &[String], board: &mut Vec<Job>) -> bool {
        let key = |p: Pos| JobKey::Fill { order: order.id, pos: p };
        let item_of = |p: Pos| fill_item_at(survey.fill.iter().position(|q| *q == p).unwrap_or(0), survey.fill.len(), stone);
        let queued = self.queued_keys();
        let (late, ready): (Vec<Pos>, Vec<Pos>) = survey.fill.iter().copied().partition(|&p| self.rt.backoff.contains_key(&key(p))
            || (self.rt.material_wait.contains_key(&order.id) && !queued.contains(&key(p)) && self.material_delayed(order.id, item_of(p))));
        let (held, ready): (Vec<Pos>, Vec<Pos>) = ready.into_iter().partition(|&p| queued.contains(&key(p)));
        for p in held.into_iter().chain(ready.into_iter().take(PLACE_WINDOW)).chain(late.into_iter().take(PLACE_WINDOW)) {
            let item = item_of(p);
            if hold.iter().any(|h| h == item) {
                continue;
            }
            let k = key(p);
            let attempt = self.rt.attempts.get(&k).copied().unwrap_or(0);
            board.push(Job {
                key: k,
                at: p,
                urgent: order.urgent,
                detail: Detail::Place {
                    pos: p,
                    item: item.into(),
                    block: item.into(),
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
        let (block, at) = (crate::core::Arg::item(&blocked.1), super::line::coords(blocked.0));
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

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn dug_dirt_and_stone_come_back_as_fill_and_cobble() {
        let dug: Vec<String> = [
            "minecraft:grass_block",
            "minecraft:dirt",
            "minecraft:stone",
            "minecraft:oak_log",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let back = dig_returns(&dug);
        assert_eq!(
            back,
            vec![
                ("minecraft:dirt".to_owned(), 2),
                ("minecraft:cobblestone".to_owned(), 1),
                ("minecraft:oak_log".to_owned(), 1)
            ]
        );
        let needs = vec![
            ("minecraft:dirt".to_owned(), 535),
            ("minecraft:oak_stairs".to_owned(), 4),
        ];
        assert_eq!(
            net_needs(needs, &back),
            vec![
                ("minecraft:dirt".to_owned(), 533),
                ("minecraft:oak_stairs".to_owned(), 4)
            ]
        );
        assert!(net_needs(vec![("minecraft:dirt".to_owned(), 2)], &back).is_empty());
    }

    #[test]
    fn an_upgrade_stays_standing_while_a_material_is_missing() {
        let missing = vec![("minecraft:dirt".to_owned(), 535)];
        assert!(keeps_standing(true, false, &missing));
        assert!(!keeps_standing(true, true, &missing));
        assert!(!keeps_standing(false, false, &missing));
        assert!(!keeps_standing(true, false, &[]));
    }

    #[test]
    fn hollow_ground_fills_only_under_parts() {
        let fill = vec![[0, 0, 0], [0, 1, 0], [5, 0, 5], [1, 2, 0]];
        let parts = vec![[0, 2, 0], [1, 2, 0]];
        assert_eq!(carried_fill(fill, &parts), vec![[0, 0, 0], [0, 1, 0]]);
    }

    #[test]
    fn dug_stone_covers_the_fill_dirt_cannot() {
        assert_eq!(fill_split(10, 10, 5), (10, 0));
        assert_eq!(fill_split(10, 4, 5), (5, 5));
        assert_eq!(fill_split(10, 4, 20), (4, 6));
        assert_eq!(fill_split(10, 0, 0), (10, 0));
    }

    #[test]
    fn the_top_cells_take_the_stone_and_stay_put_as_cells_fill() {
        let kinds: Vec<&str> = (0..5).map(|r| fill_item_at(r, 5, 2)).collect();
        assert_eq!(kinds, vec![FILL_BLOCK, FILL_BLOCK, FILL_BLOCK, FILL_STONE, FILL_STONE]);
        assert_eq!(fill_item_at(0, 4, 2), FILL_BLOCK, "after the lowest cell is filled the rest keep their item");
        assert_eq!(fill_item_at(2, 4, 2), FILL_STONE);
    }

    #[test]
    fn the_first_load_is_awaited_only_before_the_start() {
        assert!(first_load_wait(true, true, false, 0, true, false));
        assert!(!first_load_wait(false, true, false, 0, true, false), "no staging chest");
        assert!(!first_load_wait(true, false, false, 0, true, false), "no hauler");
        assert!(!first_load_wait(true, true, true, 0, true, false), "already started");
        assert!(!first_load_wait(true, true, false, 3, true, false), "already staged");
        assert!(!first_load_wait(true, true, false, 0, false, false), "nothing in stock to bring");
        assert!(!first_load_wait(true, true, false, 0, true, true), "the delivery keeps failing");
    }
}
