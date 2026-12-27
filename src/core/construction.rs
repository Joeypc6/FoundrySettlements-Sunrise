//! B3-construction: staged building (solid, then attached blocks, then decoration), build/upgrade/
//! repair/remove orders, order priority and the builder's claim.
//!
//! The stage of an order is not stored state the planner must keep in step: it is read from what is
//! still open (`current_stage`), so a block broken later pulls the order back to the right stage and
//! an old save without the field just works. `BuildOrder.stage` caches the last answer for screens.

use crate::line;
use super::blueprint::{self, Blueprint};
use super::camp::{BuildOrder, Camp, Workplace};
use super::jobs::{Detail, Job, JobKey};
use super::{BlockView, ColonistId, Counts, Line, Pos, Reason, Work, World};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// MineColonies' `BuildingProgressStage`, as far as Foundry's world has it: no fluid removal (CLEAR_WATER)
/// and no blueprint entities (SPAWN), so those two are skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Stage {
    /// Clearing and excavating the site before building.
    Clear,
    /// Filling solid ground under the building.
    Fill,
    /// Full solid blocks (weak ones, sand and gravel, last and bottom-up).
    #[default]
    Solid,
    /// Blocks that hang on others: doors, torches, ladders, signs, carpets, plants.
    NonSolid,
    /// Beds, banners, pots, paintings, containers.
    Decor,
    /// A remove order's stage: top-down.
    Remove,
}

impl Stage {
    pub fn key(self) -> &'static str {
        match self {
            Stage::Clear => "clear",
            Stage::Fill => "fill",
            Stage::Solid => "solid",
            Stage::NonSolid => "non_solid",
            Stage::Decor => "decor",
            Stage::Remove => "remove",
        }
    }

    pub fn title(self) -> Line {
        match self {
            Stage::Clear => line!("order.stage.clear", "Clearing"),
            Stage::Fill => line!("order.stage.fill", "Filling"),
            Stage::Solid => line!("order.stage.solid", "Solid"),
            Stage::NonSolid => line!("order.stage.non_solid", "Attached blocks"),
            Stage::Decor => line!("order.stage.decor", "Decoration"),
            Stage::Remove => line!("order.stage.remove", "Removing"),
        }
    }
}

/// MineColonies' `WorkOrderBuilding` types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Build,
    Upgrade,
    Repair,
    Remove,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Build => "build",
            Kind::Upgrade => "upgrade",
            Kind::Repair => "repair",
            Kind::Remove => "remove",
        }
    }

    pub fn title(self) -> Line {
        match self {
            Kind::Build => line!("order.kind.build", "Build"),
            Kind::Upgrade => line!("order.kind.upgrade", "Upgrade"),
            Kind::Repair => line!("order.kind.repair", "Repair"),
            Kind::Remove => line!("order.kind.remove", "Remove"),
        }
    }
}

/// What a block is to a builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Solid,
    WeakSolid,
    NonSolid,
    Decor,
}

impl Class {
    pub fn stage(self) -> Stage {
        match self {
            Class::Solid | Class::WeakSolid => Stage::Solid,
            Class::NonSolid => Stage::NonSolid,
            Class::Decor => Stage::Decor,
        }
    }
}

#[derive(Deserialize)]
struct Table {
    weak_solid: Vec<String>,
    non_solid: Vec<String>,
    decor: Vec<String>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../data/foundry_settlements/foundry_blueprints/build_stages.json")).expect("build_stages.json"))
}

/// Whether `pattern` (with `*` for any run of characters) matches `id`.
fn matches(pattern: &str, id: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = id.strip_prefix(first) else { return false };
    let tail: Vec<&str> = parts.collect();
    let Some((last, middle)) = tail.split_last() else { return rest.is_empty() };
    for m in middle {
        match rest.find(m) {
            Some(i) => rest = &rest[i + m.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The class of a block id (namespace ignored).
pub fn classify(block: &str) -> Class {
    let id = block.rsplit_once(':').map_or(block, |x| x.1);
    let t = table();
    let any = |list: &[String]| list.iter().any(|p| matches(p, id));
    if any(&t.decor) {
        Class::Decor
    } else if any(&t.non_solid) {
        Class::NonSolid
    } else if any(&t.weak_solid) {
        Class::WeakSolid
    } else {
        Class::Solid
    }
}

fn class_of(order: &BuildOrder, part: usize) -> Class {
    classify(&order.blueprint.parts[part].block)
}

/// The stage `order` is in: the earliest stage with an open part, or `None` when nothing is open.
/// `open` holds the indexes of the parts still to place. A remove order is always in `Remove`.
pub fn current_stage(order: &BuildOrder, open: &[usize]) -> Option<Stage> {
    if order.kind == Kind::Remove {
        return (!open.is_empty()).then_some(Stage::Remove);
    }
    open.iter().map(|&i| class_of(order, i).stage()).min()
}

/// The stage after the current one that has open parts (what deliveries stock next).
pub fn next_stage(order: &BuildOrder, open: &[usize]) -> Option<Stage> {
    let cur = current_stage(order, open)?;
    open.iter().map(|&i| class_of(order, i).stage()).filter(|s| *s > cur).min()
}

/// The open parts a builder may take now, in the order to take them: only the current stage's, and in
/// `Solid` the weak ones (sand, gravel) last and bottom-up. In manual builder mode every open part is
/// visible in the order the importer wrote them. A remove order shows its parts top-down.
pub fn visible_parts(order: &BuildOrder, open: &[usize], manual: bool) -> Vec<usize> {
    if manual {
        return open.to_vec();
    }
    let y = |i: usize| order.part_pos(i)[1];
    let Some(stage) = current_stage(order, open) else { return Vec::new() };
    let mut out: Vec<usize> = open.iter().copied().filter(|&i| order.kind == Kind::Remove || class_of(order, i).stage() == stage).collect();
    if stage == Stage::Remove {
        out.sort_by_key(|&i| std::cmp::Reverse(y(i)));
    } else if stage == Stage::Solid {
        // Stable: the importer's order inside a group; weak blocks after every other solid, low first.
        out.sort_by_key(|&i| (class_of(order, i) == Class::WeakSolid, if class_of(order, i) == Class::WeakSolid { y(i) } else { 0 }));
    }
    out
}

/// Solid parts to hold back while a material is short, so no wall is closed that cannot be finished:
/// the walking band of a door or gate that can't be made, and a wall layer with a part that can't.
pub fn wall_holds(order: &BuildOrder, open: &[usize], missing: &[(String, u32)], manual: bool) -> Vec<usize> {
    if manual || order.kind == Kind::Remove || order.ghosts || missing.is_empty() {
        return Vec::new();
    }
    let short = |i: usize| {
        let item = &order.blueprint.parts[i].item;
        missing.iter().any(|(m, n)| m == item && *n > 0) && blueprint::made(item).is_none()
    };
    let y = |i: usize| order.part_pos(i)[1];
    let solid = |i: usize| class_of(order, i).stage() == Stage::Solid;
    let floor = (0..order.blueprint.parts.len()).map(y).min().unwrap_or(0);
    let mut bands: Vec<i32> = Vec::new();
    for &i in open.iter().filter(|&&i| short(i)) {
        let part = &order.blueprint.parts[i];
        let door = part.block.ends_with("_door") || part.block.ends_with("_fence_gate");
        let upper = part.props.iter().any(|(k, v)| k == "half" && v == "upper");
        if door && !upper {
            bands.extend([y(i), y(i) + 1]);
        } else if solid(i) && y(i) > floor {
            bands.push(y(i));
        }
    }
    open.iter().copied().filter(|&i| solid(i) && !short(i) && bands.contains(&y(i))).collect()
}

/// The index of the order `builder` should work on: the highest priority one it may take (unclaimed
/// or its own), ties by creation order (lowest id). `urgent` counts as priority 100 and up.
pub fn pick_order(orders: &[BuildOrder], builder: ColonistId) -> Option<usize> {
    orders
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.done && o.claimed_by.is_none_or(|c| c == builder))
        .min_by_key(|(_, o)| (std::cmp::Reverse(o.rank()), o.id))
        .map(|(i, _)| i)
}

/// One block to put up: what the builder holds and what the blueprint says stands at `pos`.
pub struct Placing<'a> {
    pub pos: Pos,
    pub item: &'a str,
    pub block: &'a str,
    pub yaw: Option<f32>,
    pub props: &'a [(String, String)],
}

/// Whether removing the block `id` can leave rubble: not a plant or filth.
pub fn leaves_rubble(id: &str) -> bool {
    let s = super::short(id);
    let plant = ["_sapling", "_leaves", "_flower", "_crop", "_stem", "_mushroom", "vine", "_roots", "_bush"].iter().any(|e| s.ends_with(e))
        || matches!(s, "dandelion" | "poppy" | "cornflower" | "allium" | "azure_bluet" | "oxeye_daisy" | "lily_of_the_valley" | "wheat" | "carrots" | "potatoes" | "beetroots" | "sugar_cane" | "bamboo" | "cactus" | "pumpkin" | "melon" | "lily_pad" | "cobweb" | "snow");
    !plant && !super::beauty::is_filth_block(id)
}

/// Blocks a click would turn the wrong way or refuse (a stair's corner, a top slab, a trapdoor's
/// half, a wall torch): they are set in their exact state.
pub fn set_directly(p: &Placing) -> bool {
    const SHAPED: [&str; 8] = ["_stairs", "_slab", "_trapdoor", "_fence", "_fence_gate", "_wall", "_pane", "_bars"];
    p.block != p.item || !p.props.is_empty() || blueprint::two_part(p.block) || super::animals::big_beds::is_big(p.block) || SHAPED.iter().any(|s| p.block.ends_with(s))
}

/// Puts one block up as MineColonies' builders do. A building's cell is cleared first. A shaped block
/// is set in its exact state; a plain one is clicked in, and set in place when the click can't do it
/// (nothing to click, out of reach, the game passes). Protected land refuses either way.
pub fn put_block<W: World + ?Sized>(w: &mut W, c: ColonistId, building: bool, p: &Placing) -> Result<(), Reason> {
    match w.block(p.pos) {
        BlockView::Unloaded => return Err(Reason::Unloaded),
        BlockView::Air => {}
        BlockView::Block { id, .. } if blueprint::stands(w, p.pos, &id, p.block) => return Ok(()),
        // Filth gives way, as to a block a player puts there.
        BlockView::Block { id, .. } if !building && super::beauty::is_filth_block(&id) => {}
        BlockView::Block { id, .. } => {
            if !building || w.container(p.pos).is_some() || id == super::corpses::NAMED_GRAVE {
                return Err(Reason::Refused("something is in the way".into()));
            }
            w.break_with(c, p.pos, None)?;
        }
    }
    if !set_directly(p) {
        match w.place(c, p.pos, p.item, p.yaw, p.props) {
            Err(Reason::Refused(_) | Reason::NoPath) => {}
            done => return done,
        }
    }
    w.set_exact(c, p.pos, p.item, p.block, p.yaw, p.props)?;
    // A click plays its own sound; a block set directly is silent unless the builder plays it.
    w.place_sound(p.pos);
    Ok(())
}

/// How loud and high vanilla's `BlockItem.place` plays a block's place sound, from its sound type's
/// own volume and pitch. The volume also sets how far it carries (16 blocks, more only above 1.0).
pub fn place_sound_levels(volume: f32, pitch: f32) -> (f32, f32) {
    ((volume + 1.0) / 2.0, pitch * 0.8)
}

/// Ticks a level 1 builder hut with a level 1 builder takes to set one block: the one number to tune
/// how fast colonies build (breaking takes a quarter longer). See [`builder_ticks`].
pub const BUILDER_BASE_PLACE_TICKS: u32 = 50;

/// A block's work time for a builder: `base / (1 + 3 * (hut - 1) / 4 + (skill - 1) / 9)`, from `base` at hut
/// level 1 and skill 1 down to a fifth of it at hut level 5 and skill 10. MineColonies' delay is
/// `15 * 10 / (skill / 2 + 10)` ticks (its research then shortens it, as [`place_time`] does here); the
/// hut level's share is Foundry's own, as is the skill's weight on its 1-10 scale. A builder without a
/// builder hut counts as level 1.
pub fn builder_ticks(base: u32, hut: u8, skill: u32) -> u32 {
    let hut = hut.clamp(1, super::blueprint::MAX_TIER);
    let skill = skill.clamp(1, super::people::MAX_LEVEL);
    let faster = 1.0 + f32::from(hut - 1) * 0.75 + (skill - 1) as f32 / 9.0;
    ((base as f32 / faster).round() as u32).max(1)
}

/// A part's place time in ticks: `base` shortened by the `BLOCK_PLACE_SPEED` research level
/// (`base / (1 + level)`, so level 0.5 takes two thirds of the time). Never below 1.
pub fn place_time(base: u32, level: f32) -> u32 {
    ((base as f32 / (1.0 + level.max(0.0))).round() as u32).max(1)
}

/// Break time with the `BLOCK_BREAK_SPEED` level (the same rule).
pub fn break_time(base: u32, level: f32) -> u32 {
    place_time(base, level)
}

/// What a remove order gives back: half the blueprint's bill, rounded down (Foundry's choice;
/// MineColonies drops the blocks as items).
pub fn refund(order: &BuildOrder) -> Counts {
    order.blueprint.bill().into_iter().map(|(item, n)| (item, n / 2)).filter(|(_, n)| *n > 0).collect()
}

/// The sort key for placing open part `i` inside the visible set: weak solids last and bottom-up,
/// then parts with a neighbour (`held`) first. Manual mode keeps only the `held` rule.
pub fn order_key(order: &BuildOrder, i: usize, manual: bool, held: bool) -> (bool, i32, bool) {
    let weak = !manual && order.kind != Kind::Remove && class_of(order, i) == Class::WeakSolid;
    (weak, if weak { order.part_pos(i)[1] } else { 0 }, !held)
}

/// The open parts deliveries stock: the current stage's and the next stage's (manual: all).
pub fn stocking_parts(order: &BuildOrder, open: &[usize], manual: bool) -> Vec<usize> {
    if manual {
        return open.to_vec();
    }
    let Some(cur) = current_stage(order, open) else { return Vec::new() };
    let upto = next_stage(order, open).unwrap_or(cur);
    open.iter().copied().filter(|&i| order.kind == Kind::Remove || class_of(order, i).stage() <= upto).collect()
}

impl Camp {
    /// A research effect's level (`BLOCK_PLACE_SPEED`, `BLOCK_BREAK_SPEED`): the highest finished
    /// level's value (H2-research-tree), 0 before any.
    pub fn effect_level(&self, effect: &str) -> f32 {
        super::research_effects::level(self, effect).unwrap_or(0.0) as f32
    }

    /// How long colonist `i` takes to set a block (or, `breaking`, to clear one): [`builder_ticks`] for
    /// its builder hut and skill, then the research speed.
    pub fn build_dwell(&self, i: usize, breaking: bool) -> u32 {
        let c = &self.colonists[i];
        let hut = self.workplaces.iter().find(|p| c.workplace == Some(p.id) && p.work == super::Work::Build).map_or(1, |p| p.tier);
        let skill = c.skill(super::Work::Build);
        let base = BUILDER_BASE_PLACE_TICKS;
        if breaking {
            break_time(builder_ticks(base + base / 4, hut, skill), self.effect_level("BLOCK_BREAK_SPEED"))
        } else {
            place_time(builder_ticks(base, hut, skill), self.effect_level("BLOCK_PLACE_SPEED"))
        }
    }

    /// Whether the order's builder hut runs in manual builder mode (the hut setting `builder_mode`).
    pub fn builder_manual(&self, order: &BuildOrder) -> bool {
        super::research_effects::builder_mode(self) && order.claimed_hut.is_some_and(|h| super::modules::get(self, h, "builder_mode") == "manual")
    }

    /// Sets an order's priority, clamped to the list's -9..=99 (MineColonies' plus and minus).
    pub fn set_priority(&mut self, order: u32, priority: i32) -> Result<i32, Line> {
        let o = self.orders.iter_mut().find(|o| o.id == order && !o.done).ok_or_else(|| line!("message.foundry_settlements.no_order", "No order #%s.", order))?;
        o.priority = priority.clamp(-9, 99);
        Ok(o.priority)
    }

    /// Frees the claim of every order whose builder is gone, was fired from the claiming hut, or no
    /// longer takes building work.
    pub fn release_stale_claims(&mut self) {
        let keep: Vec<(u32, bool)> = self
            .orders
            .iter()
            .map(|o| {
                let ok = o.claimed_by.is_none_or(|b| {
                    self.index(b).is_some_and(|i| {
                        let c = &self.colonists[i];
                        if self.for_electricians(o) { self.is_electrician(c) } else { c.priorities.get(Work::Build).is_some() && c.workplace == o.claimed_hut }
                    })
                });
                (o.id, ok && !o.done)
            })
            .collect();
        for (o, (_, ok)) in self.orders.iter_mut().zip(keep) {
            if !ok {
                o.claimed_by = None;
                o.claimed_hut = None;
            }
        }
    }

    /// The order a building job belongs to.
    pub(crate) fn job_order(&self, key: &JobKey) -> Option<&BuildOrder> {
        match key {
            JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } => self.orders.iter().find(|o| o.id == *order),
            _ => None,
        }
    }

    /// The priority a job sorts by: that of the order it serves, else 0.
    pub fn job_rank(&self, job: &Job) -> i32 {
        match &job.key {
            JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } | JobKey::Deliver { order, .. } => self.orders.iter().find(|o| o.id == *order).map_or(0, BuildOrder::rank),
            // A pack load for an open order's staging chest ranks as that order's delivery.
            _ => match &job.detail {
                Detail::PackHaul { to, .. } => self.orders.iter().filter(|o| !o.done && o.staging == Some(*to)).map(BuildOrder::rank).max().unwrap_or(0),
                _ => 0,
            },
        }
    }

    /// Whether colonist `c` may take a building job claimed by a builder at the same hut.
    pub fn claim_allows(&self, c: &super::camp::Colonist, job: &Job) -> bool {
        self.job_order(&job.key).is_none_or(|o| {
            if self.for_electricians(o) {
                return self.is_electrician(c);
            }
            o.claimed_by.is_none_or(|b| {
                b == c.id || (c.priorities.get(Work::Build).is_some() && c.workplace == o.claimed_hut)
            })
        })
    }

    /// Colonist `i` starts a building job: it claims the order if nobody has.
    pub fn claim_order(&mut self, i: usize, key: &JobKey) {
        let (id, hut) = (self.colonists[i].id, self.colonists[i].workplace);
        let order = match key {
            JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } => *order,
            _ => return,
        };
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == order && o.claimed_by.is_none()) {
            o.claimed_by = Some(id);
            o.claimed_hut = hut;
        }
    }

    /// The blueprint a workplace stands as now (its accepted standing blueprint, else style or default hut).
    fn standing(&self, wp: &Workplace, styled: &impl Fn(&str, &str, u8) -> Option<Blueprint>) -> Blueprint {
        if let Some(o) = self.standing_orders().into_iter().find(|o| o.origin == wp.origin && o.blueprint.style == wp.style && o.blueprint.workplace().is_none_or(|(_, tier)| tier == wp.tier)) {
            return o.blueprint.clone();
        }
        wp.style.as_deref().and_then(|s| styled(s, wp.building_id(), wp.tier)).unwrap_or_else(|| blueprint::hut(wp.work, wp.tier))
    }

    /// Orders a repair of a workplace: blocks that differ from its blueprint are put back, nothing is cleared.
    pub fn repair(&mut self, workplace: u32, staging: Option<Pos>, styled: impl Fn(&str, &str, u8) -> Option<Blueprint>) -> Result<u32, Line> {
        let wp = self.busy_free(workplace)?;
        let bp = self.standing(&wp, &styled);
        let id = self.place_order(bp, wp.origin, wp.rot, staging, &[], Some(workplace))?;
        self.drop_ghost_order(wp.origin);
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == id) {
            o.kind = Kind::Repair;
        }
        Ok(id)
    }

    /// Orders a workplace taken down: its whole footprint is cleared top-down, half its bill comes back
    /// to the stockpile, and on the last block the workplace is deleted and its workers let go.
    pub fn remove_building(&mut self, workplace: u32, staging: Option<Pos>, styled: impl Fn(&str, &str, u8) -> Option<Blueprint>) -> Result<u32, Line> {
        let wp = self.busy_free(workplace)?;
        let bp = self.standing(&wp, &styled);
        let id = self.place_order_as_is(bp, wp.origin, wp.rot, staging, &[], Some(workplace))?;
        self.drop_ghost_order(wp.origin);
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == id) {
            o.kind = Kind::Remove;
            o.stage = Stage::Remove;
        }
        Ok(id)
    }

    /// The workplace, if nothing else is being built at it.
    fn busy_free(&self, workplace: u32) -> Result<Workplace, Line> {
        let wp = self.workplaces.iter().find(|p| p.id == workplace).cloned().ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
        if wp.upgrading.is_some() || self.orders.iter().any(|o| !o.done && !o.ghosts && o.origin == wp.origin) {
            return Err(line!("error.foundry_settlements.already_ordered", "it already has an open order"));
        }
        Ok(wp)
    }

    /// The jobs of a remove order: the building's own blocks still standing, top-down. The ground it laid
    /// under its floor stays (taking it would leave a pit), and so does anything else on the plot. Blocks
    /// nobody can get at don't hold the others up.
    pub(super) fn plan_remove(&mut self, o: usize, w: &dyn World, board: &mut Vec<Job>, now: u64) {
        let order = &self.orders[o];
        let mut blocks = Vec::new();
        let mut unloaded = false;
        for (i, part) in order.blueprint.parts.iter().enumerate() {
            if part.at[1] < 0 && matches!(part.block.as_str(), "minecraft:dirt" | "minecraft:coarse_dirt" | "minecraft:grass_block") {
                continue;
            }
            let p = order.part_pos(i);
            match w.block(p) {
                BlockView::Unloaded => unloaded = true,
                BlockView::Block { id, .. } if super::blueprint::same_block(&id, &part.block) => blocks.push(p),
                _ => {}
            }
        }
        // The colony's own cable under the building comes up with it, back into stock.
        let (min, max) = order.plot();
        let terminal = order.terminal_cell();
        for &p in &self.road_cable.cells {
            let under = (min[0]..=max[0]).contains(&p[0]) && (min[2]..=max[2]).contains(&p[2]) && (min[1] - 1..=max[1]).contains(&p[1])
                || terminal == Some([p[0], p[1] + 1, p[2]]);
            if under && !blocks.contains(&p) && w.block(p).id() == Some(super::net_cable::CABLE_BLOCK) {
                blocks.push(p);
            }
        }
        if blocks.is_empty() && !unloaded {
            self.complete(o, now);
            return;
        }
        blocks.sort_by_key(|p| std::cmp::Reverse(p[1]));
        let order = &self.orders[o];
        let mut open = 0;
        for p in blocks {
            let key = JobKey::Clear { order: order.id, pos: p };
            open += usize::from(!self.rt.backoff.contains_key(&key));
            let tool = w.block(p).id().and_then(super::site::dug_with);
            board.push(Job { key, at: p, urgent: order.urgent, detail: super::jobs::Detail::Clear { tool } });
            if open == super::camp::PLACE_WINDOW {
                break;
            }
        }
    }

    /// Where colonist `i` stands to break `target`: a free cell at its own level (never up on the roof or
    /// inside the ground), nearest the block; a block too high for that is worked from the ground below, as
    /// MineColonies' builders reach their whole building. Else any free cell within reach. On top of the
    /// block itself only when there is nowhere else: breaking the floor under its own feet drops the
    /// builder into the hole, and through a thin floor into whatever is below. Each failed try takes the
    /// next one.
    pub(super) fn break_spot(&self, w: &dyn World, target: Pos, i: usize, attempt: u32) -> Pos {
        let here = w.colonist_pos(self.colonists[i].id).map(super::camp::block_of).unwrap_or(self.center);
        let taken: Vec<Pos> = self.colonists.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, c)| c.task.as_ref().and_then(|t| t.stages.back().map(|s| s.at))).collect();
        let mut levels: std::collections::BTreeSet<i32> = (target[1] - 4..=target[1] + 3).collect();
        levels.extend(here[1] - 1..=here[1] + 1);
        let mut spots = Vec::new();
        for &y in &levels {
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    let p = [target[0] + dx, y, target[2] + dz];
                    let free = super::camp::standable(w, p) && !taken.contains(&p);
                    if !free {
                        continue;
                    }
                    // From the eyes (1.62 up) to the block's middle, within a player's reach.
                    let flat = (dx * dx + dz * dz) as f32;
                    let up = (target[1] - y) as f32 - 1.12;
                    let reach = flat + up * up <= 4.5 * 4.5;
                    let level = (y - here[1]).abs() <= 1;
                    if reach || level {
                        let underfoot = dx == 0 && dz == 0 && y == target[1] + 1;
                        // The queued worker's 0.8-block support box reaches a neighbour's edge: prefer cells two or more away.
                        let edge_risk = self.rt.rules.task_queue && y == target[1] + 1 && dx.abs() <= 1 && dz.abs() <= 1;
                        spots.push(((underfoot, !level, !reach, edge_risk, (y - here[1]).abs(), dx * dx + dz * dz, super::manhattan(here, p)), p));
                    }
                }
            }
        }
        spots.sort();
        if spots.is_empty() { target } else { spots[attempt as usize % spots.len()].1 }
    }

    /// A remove order is done: the workplace goes, its workers are let go, half its bill is refunded.
    pub(super) fn finish_remove(&mut self, order: &BuildOrder) {
        if let Some(work) = order.blueprint.workplace().map(|w| w.0) {
            let Some(wp) = self.workplaces.iter().find(|p| p.origin == order.origin && p.work == work).map(|p| p.id) else { return };
            let staff: Vec<ColonistId> = self.colonists.iter().filter(|c| c.workplace == Some(wp)).map(|c| c.id).collect();
            for id in staff {
                self.fire(id);
            }
            self.workplaces.retain(|p| p.id != wp);
            self.modules.settings.remove(&wp);
            for (item, n) in refund(order) {
                *self.rt.refunds.entry(item).or_default() += n;
            }
            return;
        }
        for (item, n) in order.blueprint.bill() {
            *self.rt.refunds.entry(item).or_default() += n;
        }
    }

    /// Pays what remove orders gave back into the stockpile (the overflow spills beside it).
    pub(super) fn pay_refunds(&mut self, w: &mut dyn World) {
        if self.rt.refunds.is_empty() {
            return;
        }
        let stockpiles = self.rt.stockpiles.clone();
        for (item, n) in std::mem::take(&mut self.rt.refunds) {
            let mut left = n;
            for &p in &stockpiles {
                if left == 0 {
                    break;
                }
                left -= w.stock_give(p, &item, left).min(left);
            }
            if let (true, Some(&p)) = (left > 0, stockpiles.first()) {
                left = left.saturating_sub(w.stock_spill(p, &item, left));
            }
            // Refunded again at the next pass: no stockpile, or the drop was refused.
            if left > 0 {
                *self.rt.refunds.entry(item).or_default() += left;
            }
        }
    }
}
