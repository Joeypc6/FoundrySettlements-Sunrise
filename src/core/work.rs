//! Profession planners: what lumberjacks, miners, smiths, guards, doctors, researchers, ranchers and
//! machine operators find to do, and the stages their jobs run as. (Builders, haulers, farmers and cooks
//! are planned in `camp.rs`.)

use super::body::{ADVANCED_MEDICINE, Body, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, Medicine};
use super::camp::{Camp, TaskKind, Zone, ZoneKind, block_of};
use super::craft_permission::{Answer, Station};
use super::recipes::jobs::StepKind;
use super::dig_time::break_rule;
use super::jobs::{Action, BlockOrder, BlockOrderKind, Detail, Job, JobKey, Stage, dig_ticks, dig_tool};
use super::permissions::Action as Perm;
use super::medical_policy::MedicinePolicy;
use super::mine_hazard::Hazard;
use super::{BlockView, Counts, FUELS, Face, Pos, Reason, Slot, ToolKind, Work, World, manhattan, short};

/// Why a marked mine's block is not dug: it would open a hazard there, or it is never dug.
pub(crate) enum Skip {
    Stop(Hazard, Pos),
    Leave,
}

/// Most open jobs of one kind per zone or station each planning pass (keeps the board small).
pub const PER_ZONE: usize = 8;
pub(crate) const MAX_FURNACE_RECIPE_INPUTS: usize = 64;
/// A pasture stops breeding a kind at this many animals.
pub const HERD_CAP: usize = 12;
/// Colonists below this share of their health need a doctor.
pub const INJURED: f32 = 0.7;
/// Patrol posts around the camp.
pub const POSTS: u8 = 4;

/// Medicines a doctor uses, and the health each restores.
/// Dedicated Foundry medicine items are listed first so stockpiles prefer them over vanilla fallbacks.
pub const MEDICINES: [(&str, f32); 7] = [
    (ADVANCED_MEDICINE, 12.0),
    (INDUSTRIAL_MEDICINE, 8.0),
    (HERBAL_MEDICINE, 4.0),
    ("minecraft:golden_apple", 10.0),
    ("minecraft:glistering_melon_slice", 6.0),
    ("minecraft:honey_bottle", 4.0),
    ("minecraft:glow_berries", 2.0),
];

/// What the doctor uses on a patient: the medicine grade and the stock item (None: bare hands or herbs
/// that cost nothing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub medicine: Medicine,
    pub item: Option<&'static str>,
}

/// Where a doctor stands to tend a patient who lies at `lies`: a free cell beside them (feet and head
/// clear, a floor under it, no hazard), the one nearest the doctor at `from`. A patient in a bed
/// occupies the bed's block, which nobody can walk to, so the patient's own cell is the last resort.
pub fn tending_spot(w: &dyn World, lies: Pos, from: Pos) -> Pos {
    let standable = |p: Pos| {
        w.block(p) == BlockView::Air
            && w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air
            && w.block([p[0], p[1] - 1, p[2]]).id().is_some_and(|id| !super::hazard(id))
    };
    let mut best: Option<(u32, Pos)> = None;
    for dx in -1i32..=1 {
        for dz in -1i32..=1 {
            let p = [lies[0] + dx, lies[1], lies[2] + dz];
            if (dx != 0 || dz != 0) && standable(p) {
                // Beside before diagonal, then the nearest to the doctor.
                let score = (dx.abs() + dz.abs()) as u32 * 1000 + manhattan(p, from).min(99);
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, p));
                }
            }
        }
    }
    best.map_or(lies, |(_, p)| p)
}

/// Where a worker stands at a block it works at (a bench): a free cell on one of its four sides (air,
/// a carpet or a torch at the feet, air at the head, a floor that does not hurt), on its level, else one
/// lower or higher; the one nearest `from`. `avoid` skips cells no way led to. `None`: no room.
pub fn bench_spot(w: &dyn World, bench: Pos, from: Pos, avoid: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    let standable = |p: Pos| super::work_spot::standable(w, p);
    [0, -1, 1].into_iter().find_map(|dy| {
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dz)| [bench[0] + dx, bench[1] + dy, bench[2] + dz])
            .filter(|&p| standable(p) && !avoid(p))
            .min_by_key(|&p| manhattan(p, from))
    })
}

/// Medicine policy "best that is not wasteful" (RC4), using [`MedicinePolicy::Smart`].
/// `None` when nothing needs tending.
pub fn choose_medicine(body: &Body, stock: &dyn Fn(&str) -> u32) -> Option<Pick> {
    choose_medicine_for(body, MedicinePolicy::Smart, stock)
}

/// Chooses the medicine for `body` under `policy` and `stock`.
/// * [`MedicinePolicy::NoCare`]: `None` (doctor skips the patient).
/// * [`MedicinePolicy::NoMedicine`]: bare hands (`Medicine::None`, no item fetched).
/// * [`MedicinePolicy::Herbal`] / [`MedicinePolicy::Medicine`] / [`MedicinePolicy::Advanced`]:
///   highest stocked tier at or below the cap, falling back down to bare hands.
/// * [`MedicinePolicy::Smart`]: severity-based escalation ladder (RC4).
pub fn choose_medicine_for(body: &Body, policy: MedicinePolicy, stock: &dyn Fn(&str) -> u32) -> Option<Pick> {
    if policy == MedicinePolicy::NoCare {
        return None;
    }
    let wounds = body.needing_tend();
    if wounds.is_empty() {
        return None;
    }
    if policy == MedicinePolicy::NoMedicine {
        return Some(Pick { medicine: Medicine::None, item: None });
    }
    let has = |grade: Medicine| MEDICINES.iter().map(|(m, _)| *m).find(|m| Medicine::of_item(m) == grade && stock(m) > 0);
    let ladder: &[Medicine] = match policy {
        MedicinePolicy::Herbal => &[Medicine::Herbal],
        MedicinePolicy::Medicine => &[Medicine::Medicine, Medicine::Herbal],
        MedicinePolicy::Advanced => &[Medicine::Advanced, Medicine::Medicine, Medicine::Herbal],
        MedicinePolicy::Smart => {
            if body.capacities().consciousness < 0.5 || body.blood < 0.4 || body.infection_load() >= super::infection::LIFE_THREATENING || body.disease.is_some_and(|d| d.severity >= super::disease_outbreak::GRAVE) {
                &[Medicine::Advanced, Medicine::Medicine, Medicine::Herbal]
            } else if body.disease.is_some() || wounds.iter().any(|w| w.bleeding > 0.0 || body.infection_due(w)) || wounds.iter().map(|w| w.hp).sum::<f32>() >= 5.0 {
                &[Medicine::Medicine, Medicine::Herbal]
            } else {
                &[Medicine::Herbal]
            }
        }
        MedicinePolicy::NoCare | MedicinePolicy::NoMedicine => &[],
    };
    for grade in ladder {
        if let Some(item) = has(*grade) {
            return Some(Pick { medicine: *grade, item: Some(item) });
        }
    }
    Some(Pick { medicine: Medicine::None, item: None })
}

/// Ore and raw metal a smith smelts.
pub fn is_ore(item: &str) -> bool {
    let p = short(item);
    (p.starts_with("raw_") && !p.ends_with("_block")) || p.ends_with("_ore")
}

fn cooking_kind(block: Option<&str>) -> Option<&'static str> {
    match block? {
        "minecraft:smoker" => Some("smoking"),
        "minecraft:blast_furnace" => Some("blasting"),
        super::power_machines::ELECTRIC_FURNACE | "minecraft:furnace" => Some("smelting"),
        _ => None,
    }
}

pub(crate) fn cooking_recipe_cached(
    w: &dyn World,
    block: Option<&str>,
    item: &str,
    cache: &mut std::collections::HashMap<(String, String), Option<super::Recipe>>,
) -> Option<super::Recipe> {
    let kind = cooking_kind(block)?;
    cache.entry((kind.to_owned(), item.to_owned())).or_insert_with(|| {
        let recipe = w.recipe(kind, &[item], 1)?;
        (recipe.inputs.iter().any(|(input, count)| input == item && *count > 0)
            && recipe.inputs.iter().all(|(input, _)| input == item))
            .then_some(recipe)
    }).clone()
}

/// Logs a lumberjack fells (not stripped ones, which are building stock).
pub fn is_log(block: &str) -> bool {
    let p = short(block);
    (p.ends_with("_log") || p.ends_with("_wood")) && !p.starts_with("stripped_")
}

/// The sapling a log's tree grows from.
pub fn sapling_for(log: &str) -> String {
    let (ns, p) = log.split_once(':').unwrap_or(("minecraft", log));
    let species = p.trim_end_matches("_log").trim_end_matches("_wood");
    match species {
        "mangrove" => format!("{ns}:mangrove_propagule"),
        _ => format!("{ns}:{species}_sapling"),
    }
}

fn soil(id: Option<&str>) -> bool {
    matches!(id, Some("minecraft:dirt" | "minecraft:grass_block" | "minecraft:podzol" | "minecraft:coarse_dirt" | "minecraft:rooted_dirt" | "minecraft:mud"))
}

pub fn is_fertiliser(item: &str) -> bool {
    super::mobs::guano::is_fertiliser(item)
}

/// What an animal eats to breed.
pub fn breed_food(kind: &str) -> Option<&'static str> {
    Some(match short(kind) {
        "cow" | "sheep" | "mooshroom" | "goat" => "minecraft:wheat",
        "pig" | "rabbit" => "minecraft:carrot",
        "chicken" => "minecraft:wheat_seeds",
        _ => return None,
    })
}

/// A tool's crafting grid (3 wide): `M` material, `S` stick.
fn pattern(kind: ToolKind) -> (&'static str, u32) {
    match kind {
        ToolKind::Pickaxe => ("MMM.S..S.", 3),
        ToolKind::Axe => ("MM.MS..S.", 3),
        ToolKind::Shovel => (".M..S..S.", 3),
        ToolKind::Hoe => ("MM..S..S.", 3),
        ToolKind::Sword => (".M..M..S.", 3),
        ToolKind::Shears => (".MM.", 2),
        // A rod needs string: nobody crafts it (huts ask for it, F57).
        ToolKind::Rod => (".........", 3),
    }
}

/// Materials a smith makes tools from, best first.
const TOOL_MATERIALS: [&str; 3] = ["minecraft:iron_ingot", "minecraft:cobblestone", "minecraft:oak_planks"];

/// Most targeted block orders a colony holds at once.
pub const MAX_BLOCK_ORDERS: usize = 64;

/// The cells of the box spanned by corners `a` and `b`, or its block count when over the order limit.
pub fn order_area(a: Pos, b: Pos) -> Result<Vec<Pos>, i64> {
    let lo: Pos = std::array::from_fn(|i| a[i].min(b[i]));
    let hi: Pos = std::array::from_fn(|i| a[i].max(b[i]));
    let volume = (0..3).try_fold(1i64, |v, i| v.checked_mul(i64::from(hi[i]) - i64::from(lo[i]) + 1)).unwrap_or(i64::MAX);
    if volume > MAX_BLOCK_ORDERS as i64 {
        return Err(volume);
    }
    let mut cells = Vec::with_capacity(volume as usize);
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                cells.push([x, y, z]);
            }
        }
    }
    Ok(cells)
}

/// The properties that say which block was placed; neighbours, time and use change the rest.
const IDENTITY_PROPS: [&str; 8] = ["axis", "facing", "half", "type", "face", "hinge", "part", "rotation"];

/// A state string's block id and identity properties (a chest's single/left/right `type` follows its neighbour).
fn identity_state(state: &str) -> (&str, Vec<&str>) {
    let (id, props) = state.split_once('[').unwrap_or((state, ""));
    let identity = props
        .trim_end_matches(']')
        .split(',')
        .filter(|p| p.split_once('=').is_some_and(|(k, v)| IDENTITY_PROPS.contains(&k) && !(k == "type" && matches!(v, "single" | "left" | "right"))))
        .collect();
    (id, identity)
}

/// How a block order stands against the live block at its position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderState {
    /// The world matches what the order expects: it can be worked.
    Open,
    /// The order's result is already there.
    Done,
    /// Something else stands there now: the order no longer fits.
    Stale,
    /// The chunk is not loaded: nothing is decided yet.
    Waiting,
}

/// Compares the live block with what `kind` expects (exact ids, not families).
pub fn block_order_state(kind: &BlockOrderKind, live: BlockView) -> OrderState {
    match (kind, live) {
        (_, BlockView::Unloaded) => OrderState::Waiting,
        (BlockOrderKind::Break { expect, .. }, BlockView::Block { id, .. }) => if id == *expect { OrderState::Open } else { OrderState::Stale },
        (BlockOrderKind::Break { .. }, BlockView::Air) => OrderState::Done,
        (BlockOrderKind::Place { .. }, BlockView::Air) => OrderState::Open,
        (BlockOrderKind::Place { item, block, .. }, BlockView::Block { id, .. }) => {
            let want = if block.is_empty() { item } else { block };
            if super::blueprint::same_block(&id, want) { OrderState::Done } else { OrderState::Stale }
        }
    }
}

fn live_order_state(order: &BlockOrder, w: &dyn World) -> OrderState {
    if matches!(order.kind, BlockOrderKind::Break { .. }) && order.expected_state.is_none() {
        return OrderState::Stale;
    }
    let state = block_order_state(&order.kind, w.block(order.pos));
    if state != OrderState::Open || !matches!(order.kind, BlockOrderKind::Break { .. }) {
        return state;
    }
    match (order.expected_state.as_ref(), w.block_state(order.pos)) {
        (Some(expected), Some(actual)) if identity_state(expected) == identity_state(&actual) => OrderState::Open,
        (Some(_), Some(_)) => OrderState::Stale,
        _ => OrderState::Waiting,
    }
}

impl Camp {
    /// Takes a targeted break/place order from `issuer`: their rank must allow the work, the cell must
    /// lie in this colony's claim, and the order is worked by the crew like any other job.
    pub fn add_block_order(&mut self, w: &dyn World, issuer: u128, pos: Pos, kind: BlockOrderKind) -> Result<u32, Reason> {
        self.block_order_allowed(w, issuer, pos, &kind)?;
        if let BlockOrderKind::Break { expect, .. } = &kind {
            if expect.is_empty() || matches!(short(expect), "bedrock" | "barrier") {
                return Err(Reason::Refused("cannot be broken".into()));
            }
            let rule = break_rule(w, expect);
            if rule.tool.is_none() && rule.drop_tier.is_some() {
                return Err(Reason::Refused("no known tool".into()));
            }
        }
        if self.restricted(pos) {
            return Err(Reason::Refused("restricted".into()));
        }
        if self.block_orders.iter().any(|o| o.pos == pos) {
            return Err(Reason::Refused("already ordered".into()));
        }
        if self.block_orders.len() >= MAX_BLOCK_ORDERS {
            return Err(Reason::Refused("too many orders".into()));
        }
        let expected_state = if matches!(kind, BlockOrderKind::Break { .. }) {
            Some(w.block_state(pos).ok_or_else(|| Reason::Refused("block state unavailable".into()))?)
        } else { None };
        let next = self.next_block_order_id.max(self.block_orders.iter().map(|o| u64::from(o.id) + 1).max().unwrap_or(1));
        let id = u32::try_from(next).map_err(|_| Reason::Refused("block order IDs exhausted".into()))?;
        self.next_block_order_id = next + 1;
        self.block_orders.push(BlockOrder { id, issuer, pos, kind, expected_state });
        Ok(id)
    }

    /// Whether `issuer` may order `kind` at `pos` now: rank, claim, and no colony structure in the way
    /// (huts, the hall, storage, staged buildings and cells awaiting repair have their own paths).
    fn block_order_allowed(&self, w: &dyn World, issuer: u128, pos: Pos, kind: &BlockOrderKind) -> Result<(), Reason> {
        let perm = if matches!(kind, BlockOrderKind::Break { .. }) { Perm::BreakBlocks } else { Perm::PlaceBlocks };
        if !self.can(issuer, perm) || !super::claims::Claim::of(self).holds(pos) {
            return Err(Reason::Protected);
        }
        if matches!(kind, BlockOrderKind::Place { item, .. } if item == super::rf_converter::RF_CONVERTER_BLOCK) && super::research_effects::converter_gate(self).is_err() {
            return Err(Reason::Refused("research needed".into()));
        }
        let live = w.block(pos);
        let own_block = |id: &str| id.starts_with("foundry_settlements:");
        let ours = live.id().is_some_and(own_block) || matches!(kind, BlockOrderKind::Break { expect, .. } if own_block(expect));
        if ours
            || self.hall == Some(pos)
            || self.workplaces.iter().any(|wp| wp.origin == pos || wp.station == pos)
            || self.rt.stockpiles.contains(&pos)
            || self.orders.iter().any(|o| !o.done && super::build_orders::order_covers(o, pos))
            // A lost block waits for its repair, which would undo a block put there; one nothing can rebuild does not.
            || self.damage.contains(pos) && self.damage.get(pos).is_some_and(|g| g.turned || g.item.is_some())
        {
            return Err(Reason::Refused("part of the colony".into()));
        }
        if matches!(kind, BlockOrderKind::Break { .. }) && w.container(pos).is_some_and(|c| c.values().any(|n| *n > 0)) && !self.can(issuer, Perm::OpenContainer) {
            return Err(Reason::Protected);
        }
        Ok(())
    }

    /// Whether a Break order waits for the block at `pos`.
    pub fn break_ordered(&self, pos: Pos) -> bool {
        self.block_orders.iter().any(|o| o.pos == pos && matches!(o.kind, BlockOrderKind::Break { .. }))
    }

    /// Withdraws order `id`; whether it existed.
    pub fn cancel_block_order(&mut self, id: u32) -> bool {
        let before = self.block_orders.len();
        self.block_orders.retain(|o| o.id != id);
        self.block_orders.len() != before
    }

    /// Whether order `id` may still be worked: it exists, its issuer still has the right, and the live
    /// block at its position is the one it expects.
    pub(crate) fn block_order_open(&self, id: u32, w: &dyn World) -> Result<&BlockOrder, Reason> {
        let o = self.block_orders.iter().find(|o| o.id == id).ok_or_else(|| Reason::Refused("order withdrawn".into()))?;
        self.block_order_allowed(w, o.issuer, o.pos, &o.kind)?;
        if self.restricted(o.pos) {
            return Err(Reason::Refused("restricted".into()));
        }
        match live_order_state(o, w) {
            OrderState::Open => Ok(o),
            OrderState::Waiting => Err(Reason::Unloaded),
            OrderState::Done | OrderState::Stale => Err(Reason::Refused("target changed".into())),
        }
    }

    /// Runs just before a break or place action: a colonist working a block order acts only on the exact
    /// block the order expects. Other jobs pass untouched.
    pub(crate) fn block_order_guard(&self, i: usize, w: &dyn World, pos: Pos) -> Result<(), Reason> {
        let Some(TaskKind::Job(JobKey::BlockOrder { order })) = self.colonists[i].task.as_ref().map(|t| &t.kind) else { return Ok(()) };
        let o = self.block_order_open(*order, w)?;
        if o.pos == pos { Ok(()) } else { Err(Reason::Refused("target changed".into())) }
    }

    /// Puts open block orders on the board, and forgets the ones done or no longer matching the world.
    fn plan_block_orders(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let allowed: Vec<bool> = self.block_orders.iter().map(|o| self.block_order_allowed(w, o.issuer, o.pos, &o.kind).is_ok()).collect();
        let mut keep = allowed.iter();
        self.block_orders.retain(|o| keep.next().copied().unwrap_or(false) && !matches!(live_order_state(o, w), OrderState::Done | OrderState::Stale));
        for o in &self.block_orders {
            if self.block_order_open(o.id, w).is_err() {
                continue;
            }
            let tool = match &o.kind {
                BlockOrderKind::Break { expect } => break_rule(w, expect).tool,
                BlockOrderKind::Place { .. } => None,
            };
            board.push(Job { key: JobKey::BlockOrder { order: o.id }, at: o.pos, urgent: false, detail: Detail::BlockOrder { kind: o.kind.clone(), tool } });
        }
    }

    /// Whether colonist `i` holds or carries a tool of `kind`, or stock has one.
    fn has_tool(&self, i: usize, w: &dyn World, kind: ToolKind, cargo: &Counts) -> bool {
        let id = self.colonists[i].id;
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        w.equipment(id).get(&Slot::MainHand).is_some_and(|h| kind.matches(h))
            || cargo.keys().any(|k| kind.matches(k))
            || self.source_where(w, here, |k| kind.matches(k)).is_some()
    }

    /// Lumber, mining, smithing, guarding, doctoring, research, ranching and machine jobs.
    pub(crate) fn plan_professions(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.plan_colonist_trade(w, board);
        self.plan_village_trade(w, board);
        self.plan_forests(w, board);
        self.plan_wild_trees(w, board);
        self.plan_mines(w, board);
        super::mine_shaft::plan(self, w, board);
        super::quarry::plan(self, w, board);
        self.plan_block_orders(w, board);
        self.plan_smithing(w, board);
        self.plan_fletching(w);
        self.plan_permitted_crafts(w);
        self.plan_craft_jobs(w, board);
        self.plan_loom_orders(w, board);
        self.request_brew_supplies(w);
        self.plan_arcana_orders(w, board);
        self.plan_smith_orders(w, board);
        self.plan_armour_orders(w, board);
        self.plan_guarding(board);
        self.plan_doctoring(w, board);
        self.plan_operations(w, board);
        self.plan_corpse_operations(board);
        self.plan_rescue(w, board);
        self.plan_feeding(w, board);
        self.plan_stripping(board);
        self.plan_burials(w, board);
        self.plan_research(w, board);
        self.plan_ranching(w, board);
        super::animals::plan(self, w, board);
        self.rt.laid_items = super::animals::gather::laid_items(self, w);
        super::infest::plan(self, w, board);
        super::mobs::plan(self, w, board);
        self.plan_machines(w, board);
        self.plan_machine_runs(w, board);
        self.plan_couriers(w, board);
        self.plan_materials(w);
        self.plan_collecting(w, board);
        self.plan_chores(w, board);
        self.plan_bills(w, board);
        self.plan_heating(w, board);
        self.plan_freezer(w, board);
        // Last, so steps the chores have just started are on this board.
        self.plan_direct_crafts(w, board);
    }

    /// Things lying about the camp (a fallen colonist's gear, drops) go to the stockpile.
    pub(crate) fn plan_collecting(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.rt.stockpiles.is_empty() {
            return;
        }
        let mut loose = self.collectable(w);
        // Nearest the centre first, so a pile of litter at the edge doesn't hide a dropped tool.
        loose.sort_by_key(|l| manhattan(block_of(l.pos), self.center));
        // TS4: a body part never goes to a stockpile (it is carried to a freezer or fitted).
        loose.retain(|l| !super::part_spoil::is_loose_part(&l.item));
        for loose in loose.into_iter().take(PER_ZONE) {
            let at = block_of(loose.pos);
            if self.restricted(at) {
                continue;
            }
            board.push(Job { key: JobKey::Collect { handle: loose.handle }, at, urgent: false, detail: Detail::Collect { item: loose.item } });
        }
    }

    /// Timber frame and shingles the orders need beyond what's made: builders craft them from stock
    /// (2x2 grids, no table), by the game's own recipe.
    fn plan_materials(&mut self, w: &dyn World) {
        if self.rt.stockpiles.is_empty() {
            return;
        }
        let needed: Vec<(String, u32)> = self.rt.made_need.iter().map(|(item, n)| (item.clone(), *n)).collect();
        for (item, need) in needed {
            let Some(grid) = super::blueprint::made(&item) else { continue };
            if self.craft_jobs.iter().any(|j| j.item == item) {
                continue;
            }
            let carried: u32 = self.colonists.iter().map(|c| w.cargo(c.id).get(&item).copied().unwrap_or(0)).sum();
            let staged: u32 = self.orders.iter().filter(|o| !o.done).filter_map(|o| o.staging).map(|s| w.container(s).unwrap_or_default().get(&item).copied().unwrap_or(0)).sum();
            let short = need.saturating_sub(self.stock(w, &item) + carried + staged);
            if short == 0 {
                continue;
            }
            let Some(recipe) = w.recipe("crafting", grid, 2).filter(|r| r.output == item && r.count > 0) else { continue };
            // Up to eight crafts a trip, as many as the stock allows.
            let wanted = short.div_ceil(recipe.count).min(8);
            let times = recipe.inputs.iter().map(|(i, n)| self.stock(w, i) / (*n).max(1)).min().unwrap_or(0).min(wanted);
            if times == 0 {
                continue;
            }
            let key = JobKey::Prepare { item };
            self.start_direct_craft(w, vec![StepKind::Direct { key, station: Station::Hand, spot: None, recipe, times, tool: false }]);
        }
    }

    /// Surplus a sister site is short of: carried there for real.
    fn plan_couriers(&self, w: &dyn World, board: &mut Vec<Job>) {
        // Many sites ask for the same things: the stores are counted once per item.
        let mut surpluses = std::collections::HashMap::<&str, u32>::new();
        for sister in &self.rt.sisters {
            for (item, need) in &sister.needs {
                let surplus = *surpluses.entry(item).or_insert_with(|| self.stock(w, item).saturating_sub(self.wants.get(item).copied().unwrap_or(0)));
                if surplus == 0 {
                    continue;
                }
                // Loads on the road (still to put down there) and loads put down since the sister
                // last planned count toward the need.
                let on_way: u32 = self
                    .colonists
                    .iter()
                    .filter_map(|c| c.task.as_ref())
                    .flat_map(|t| t.stages.iter())
                    .filter_map(|st| match &st.action {
                        super::jobs::Action::Put { to, item: i, count, .. } if *to == sister.stockpile && i == item => Some(*count),
                        _ => None,
                    })
                    .sum::<u32>()
                    + self.rt.sent.iter().filter(|s| s.0 == sister.name && s.1 == *item && s.3 >= sister.planned).map(|s| s.2).sum::<u32>();
                let count = surplus.min(need.saturating_sub(on_way)).min(64);
                if count == 0 {
                    continue;
                }
                board.push(Job {
                    key: JobKey::Courier { site: sister.name.clone(), item: item.clone() },
                    at: sister.stockpile,
                    urgent: false,
                    detail: Detail::Deliver { item: item.clone(), count, to: sister.stockpile },
                });
            }
        }
    }

    fn plan_forests(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Forest) {
            let mut n = 0;
            for p in z.cells() {
                if n >= PER_ZONE {
                    break;
                }
                let Some(id) = w.block(p).id().map(str::to_owned) else { continue };
                // The trunk's lowest log; the rest of the column falls with it.
                if !is_log(&id) || w.block([p[0], p[1] - 1, p[2]]).id().is_some_and(is_log) {
                    continue;
                }
                board.push(Job { key: JobKey::Chop { pos: p }, at: p, urgent: false, detail: Detail::Chop { sapling: Some(sapling_for(&id)) } });
                n += 1;
            }
        }
        // Replant where trees stood (forget stumps something else now occupies).
        self.stumps.retain(|(p, _)| matches!(w.block(*p), BlockView::Air | BlockView::Unloaded));
        for (p, sapling) in &self.stumps {
            let below = [p[0], p[1] - 1, p[2]];
            if w.block(*p) == BlockView::Air && soil(w.block(below).id()) {
                board.push(Job { key: JobKey::Replant { pos: below }, at: below, urgent: false, detail: Detail::Replant { sapling: sapling.clone() } });
            }
        }
    }

    /// #333: wild trees are cut only where the player allowed it; otherwise the colony asks first.
    fn plan_wild_trees(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        use super::wood_permission::{is_wild_tree, Decision, Scope};
        const R: i32 = 48;
        let c = self.center;
        let claim = super::claims::Claim::of(self);
        for _ in 0..2 {
            self.rt.wood_row = (self.rt.wood_row + 1) % (2 * R + 1);
            let z = c[2] - R + self.rt.wood_row;
            let mut logs = w.find_blocks([c[0] - R, c[1] - 6, z], [c[0] + R, c[1] + 24, z], &is_log);
            logs.sort_by_key(|p| (p[0], p[1]));
            for p in logs {
                if !w.block([p[0], p[1] - 1, z]).id().is_some_and(is_log) && !self.rt.wood_found.contains(&p) && self.rt.wood_found.len() < 48 && is_wild_tree(w, p) {
                    self.rt.wood_found.push(p);
                }
            }
        }
        self.rt.wood_found.retain(|p| w.block(*p).id().is_some_and(is_log));
        let now = w.time();
        let ordered = self.order_wants(is_log);
        let needed = ordered || self.rt.build_supply.missing_wood();
        // An order that waits for logs has already claimed what is stored.
        let stock: u32 = if ordered { 0 } else { ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry"].iter().map(|t| self.stock(w, &format!("minecraft:{t}_log"))).sum() };
        let mut found = self.rt.wood_found.clone();
        found.sort_by_key(|p| (p[0] - c[0]).abs() + (p[2] - c[2]).abs());
        for scope in [Scope::Inside, Scope::Outside] {
            let mine: Vec<Pos> = found.iter().copied().filter(|p| claim.holds(*p) == (scope == Scope::Inside)).collect();
            if mine.is_empty() {
                continue;
            }
            match self.wood.decide(scope, needed, stock, now) {
                Decision::Cut => {
                    for p in mine.into_iter().take(4) {
                        let Some(id) = w.block(p).id().map(str::to_owned) else { continue };
                        board.push(Job { key: JobKey::Chop { pos: p }, at: p, urgent: false, detail: Detail::Chop { sapling: Some(sapling_for(&id)) } });
                    }
                }
                Decision::Ask => {
                    let name = format!("wood_{}", scope.key());
                    super::colonist_requests::run::raise_signal(self, &name, None, "", now);
                }
                Decision::Wait => {}
            }
        }
    }

    /// A felled trunk: the logs above come down with it, and the spot is remembered for a sapling.
    pub(crate) fn felled(&mut self, id: super::ColonistId, p: Pos, log: &str, w: &mut dyn World, tool: Option<&str>) {
        for dy in 1..=24 {
            let q = [p[0], p[1] + dy, p[2]];
            if w.block(q).id() != Some(log) {
                break;
            }
            // A worn-out axe is replaced by the next one the colonist carries.
            let held = match tool.map(|_| self.ready_tool(id, w, ToolKind::Axe)).transpose() {
                Ok(held) => held,
                Err(_) => break,
            };
            if w.break_with(id, q, held.as_deref()).is_err() {
                break;
            }
        }
        if soil(w.block([p[0], p[1] - 1, p[2]]).id()) && self.stumps.len() < super::camp::MAX_STUMPS && !self.stumps.iter().any(|s| s.0 == p) {
            self.stumps.push((p, sapling_for(log)));
        }
    }

    fn plan_mines(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let zones = &self.zones;
        self.mine_stops.retain(|k| zones.iter().any(|z| z.kind == ZoneKind::Mine && (z.min, z.max) == (k.0, k.1)));
        if self.stone_target_met(w) {
            return;
        }
        let mut stops = Vec::new();
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Mine) {
            // The highest layer with anything left, so miners never dig themselves into pits.
            for y in (z.min[1]..=z.max[1]).rev() {
                let mut layer = Vec::new();
                for x in z.min[0]..=z.max[0] {
                    for zz in z.min[2]..=z.max[2] {
                        let p = [x, y, zz];
                        if let BlockView::Block { id, .. } = w.block(p) {
                            match self.mine_skips(w, z, p) {
                                Some(Skip::Stop(hazard, at)) => stops.push(((z.min, z.max, hazard), at)),
                                Some(Skip::Leave) => {}
                                None => layer.push((p, id)),
                            }
                        }
                    }
                }
                if layer.is_empty() {
                    continue;
                }
                for (p, id) in layer.into_iter().take(PER_ZONE) {
                    board.push(Job {
                        key: JobKey::Dig { pos: p },
                        at: p,
                        urgent: false,
                        detail: Detail::Dig { tool: dig_tool(&id), ticks: dig_ticks(&id) },
                    });
                }
                break;
            }
        }
        for (key, at) in stops {
            if self.mine_stops.insert(key) {
                self.rt.notices.push(super::mine_hazard::notice(key.2, at));
            }
        }
    }

    /// Why the miners of zone `z` leave the block at `p` standing, if they do.
    pub(crate) fn mine_skips(&self, w: &dyn World, z: &Zone, p: Pos) -> Option<Skip> {
        let BlockView::Block { id, .. } = w.block(p) else { return Some(Skip::Leave) };
        if let Some((hazard, at)) = super::mine_hazard::opened_by(&self.zones, z, p, w) {
            return Some(Skip::Stop(hazard, at));
        }
        // Never open a block onto lava or fire: the digger would stand in it.
        let opens_hazard = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]]
            .iter()
            .any(|d| w.block([p[0] + d[0], p[1] + d[1], p[2] + d[2]]).id().is_some_and(super::hazard));
        let skip = matches!(short(&id), "bedrock" | "water" | "lava" | "barrier")
            || super::hazard(&id)
            || opens_hazard
            || w.container(p).is_some()
            || super::infest::miner_skip_nest(self, p, &id)
            || (self.mining.skip_ores && is_ore(&id));
        skip.then_some(Skip::Leave)
    }

    fn plan_smithing(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let stock_items = self.stock_places().flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys())
            .filter(|item| is_ore(item)).take(MAX_FURNACE_RECIPE_INPUTS).collect::<Vec<_>>();
        let mut recipe_cache = std::collections::HashMap::new();
        for &station in &self.rt.smelters {
            let Some(inside) = w.container(station) else { continue };
            let block_view = w.block(station);
            let block_id = block_view.id();
            let electric = block_id == Some(super::power_machines::ELECTRIC_FURNACE);
            let blast = block_id == Some("minecraft:blast_furnace");
            let is_food = |item: &str| super::nutrition(item).is_some() || super::perish::is_food(item);
            let slots = w.furnace_slots(station);
            let finished = match &slots {
                Some(s) => s.output.as_ref().filter(|(i, _)| !is_food(i)).map(|(i, n)| (i, n)),
                None => inside.iter().find(|(i, _)| !is_ore(i) && !super::furnace_orders::accepts(w, block_id, i, &mut recipe_cache) && !FUELS.contains(&i.as_str()) && !is_food(i)).map(|(i, n)| (i, n)),
            };
            // A running machine batch is collected once, unless its output has no room left.
            let running = electric && inside.keys().any(|i| super::power_machines::smelt_recipe(i).is_some_and(|o| w.has_room(station, o)));
            if let Some((out, &n)) = finished.filter(|_| !running) {
                board.push(Job {
                    key: JobKey::SmeltUnload { station },
                    at: station,
                    urgent: false,
                    detail: Detail::SmeltUnload { output: out.clone(), count: n },
                });
            }
            let loaded = match &slots {
                Some(s) => s.input.is_some() || s.output.is_some(),
                None => inside.keys().any(|i| is_ore(i) || is_food(i) || super::furnace_orders::accepts(w, block_id, i, &mut recipe_cache)),
            };
            if loaded || board.iter().any(|j| matches!(j.key, JobKey::CookLoad { station: s } | JobKey::SmeltLoad { station: s } if s == station)) {
                continue;
            }
            if electric && !self.rt.powered_furnaces.contains(&station) {
                continue;
            }
            let ore = stock_items.iter().find(|item| {
                self.stock(w, item) > 0 && cooking_recipe_cached(w, block_id, item, &mut recipe_cache).is_some_and(|r| self.bill_standing(&r.output).is_none())
            }).cloned();
            if electric {
                if let Some(ore) = ore {
                    board.push(Job {
                        key: JobKey::SmeltLoad { station },
                        at: station,
                        urgent: false,
                        detail: Detail::SmeltLoad { ore, fuel: String::new(), blast: false },
                    });
                }
            } else {
                let fuel = FUELS.iter().find(|f| self.stock(w, f) > 0 || inside.contains_key(**f));
                if let (Some(ore), Some(fuel)) = (ore, fuel) {
                    board.push(Job {
                        key: JobKey::SmeltLoad { station },
                        at: station,
                        urgent: false,
                        detail: Detail::SmeltLoad { ore, fuel: (*fuel).to_owned(), blast },
                    });
                }
            }
        }
        self.plan_table_crafts(w);
    }

    /// One craft job for a tool or weapon made at the table and kept by its maker.
    fn start_table_craft(&mut self, w: &dyn World, recipe: super::Recipe) {
        if recipe.count == 0 || self.crafting.answer(&recipe.output) == Some(Answer::Refused) || self.craft_jobs.iter().any(|j| j.item == recipe.output) {
            return;
        }
        let key = JobKey::Craft { item: recipe.output.clone() };
        self.start_direct_craft(w, vec![StepKind::Direct { key, station: Station::Table, spot: None, recipe, times: 1, tool: true }]);
    }

    /// Tools the camp asked for and doesn't have, and weapons for unarmed guards.
    fn plan_table_crafts(&mut self, w: &dyn World) {
        if self.rt.tables.is_empty() {
            return;
        }
        let wanted: Vec<ToolKind> = self.rt.tool_demand.iter().filter(|(_, n)| **n > 0).map(|(k, _)| *k).collect();
        for kind in wanted {
            let in_stock = self.stock_places().any(|p| self.contents(w, p).unwrap_or_default().keys().any(|k| kind.matches(k)));
            if in_stock {
                self.rt.tool_demand.remove(&kind);
                self.drop_idle_direct(|j| kind.matches(&j.item));
                continue;
            }
            // An order for this kind of tool comes first.
            if self.craft_jobs.iter().any(|j| !j.direct() && kind.matches(&j.item)) {
                self.drop_idle_direct(|j| kind.matches(&j.item));
                continue;
            }
            if self.craft_jobs.iter().any(|j| kind.matches(&j.item)) {
                continue;
            }
            if let Some(recipe) = self.tool_recipe(w, kind) {
                self.start_table_craft(w, recipe);
            }
        }
        let unarmed = self.colonists.iter().filter(|c| {
            c.guards() && c.prisoner.is_none()
                && super::hand_use::check_equip(&c.body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_ok()
                && !w.equipment(c.id).get(&Slot::MainHand).is_some_and(|item| super::camp::melee_rank(w, item).is_some())
                && !w.cargo(c.id).keys().any(|item| super::camp::melee_rank(w, item).is_some())
        }).count() as u32;
        if unarmed == 0 {
            self.drop_idle_direct(|j| w.registered_melee_rank(&j.item).is_some());
            return;
        }
        let stored: u32 = self.rt.stockpiles.iter().copied()
            .filter(|p| self.reachable(*p) && (!w.is_colony_storage(*p) || self.may_use_colony_chest(w, *p)))
            .chain(self.net_access())
            .flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys().map(move |item| (p, item)))
            .filter(|(_, item)| super::camp::melee_rank(w, item).is_some())
            .map(|(p, item)| self.available(w, p, &item)).sum();
        let carried: u32 = self.colonists.iter().filter(|c| !c.guards()).flat_map(|c| w.cargo(c.id))
            .filter(|(item, _)| super::camp::melee_rank(w, item).is_some()).map(|(_, n)| n).sum();
        let making = self.rt.claims.keys().filter(|key| matches!(key, JobKey::Craft { item } if w.registered_melee_rank(item).is_some())).count() as u32;
        if unarmed <= stored.saturating_add(carried).saturating_add(making) {
            self.drop_idle_direct(|j| w.registered_melee_rank(&j.item).is_some());
            return;
        }
        // In a fight a weapon comes before materials set aside for work nobody is doing.
        if !self.rt.threats.is_empty() && self.drop_unworked_direct() {
            self.hold_craft_stock(w);
        }
        let recipe = w.melee_recipes().into_iter().filter(|recipe| recipe.count > 0 && !recipe.inputs.is_empty())
            .filter(|recipe| recipe.inputs.iter().all(|(item, n)| {
                self.rt.stockpiles.iter().copied().filter(|p| self.reachable(*p) && (!w.is_colony_storage(*p) || self.may_use_colony_chest(w, *p)))
                    .chain(self.net_access())
                    .map(|p| self.available(w, p, item)).sum::<u32>() >= *n
            }))
            .filter(|recipe| w.registered_melee_rank(&recipe.output).is_some())
            .filter_map(|recipe| super::camp::melee_rank(w, &recipe.output).map(|rank| (rank, recipe)))
            .max_by_key(|(rank, _)| *rank).map(|(_, recipe)| recipe);
        if let Some(recipe) = recipe {
            self.start_table_craft(w, recipe);
        }
    }

    /// The best tool of `kind` the camp's stock can make, confirmed by the game's own recipes.
    pub(crate) fn tool_recipe(&self, w: &dyn World, kind: ToolKind) -> Option<super::Recipe> {
        let (grid, width) = pattern(kind);
        let by_stock = super::modules::recipe_by_stock(self);
        let mut best: Option<(u32, super::Recipe)> = None;
        for material in TOOL_MATERIALS {
            if kind == ToolKind::Shears && material != "minecraft:iron_ingot" {
                continue;
            }
            let cells: Vec<&str> = grid
                .chars()
                .map(|ch| match ch {
                    'M' => material,
                    'S' => "minecraft:stick",
                    _ => "",
                })
                .collect();
            let Some(recipe) = w.recipe("crafting", &cells, width) else { continue };
            if recipe.inputs.iter().all(|(item, n)| self.stock(w, item) >= *n) {
                if !by_stock {
                    return Some(recipe);
                }
                // RECIPE_MODE max stock: the recipe whose biggest ingredient (by amount) has the most stock.
                let most = recipe.inputs.iter().max_by_key(|(_, n)| *n).map_or(0, |(item, _)| self.stock(w, item));
                if best.as_ref().is_none_or(|(b, _)| most > *b) {
                    best = Some((most, recipe));
                }
            }
        }
        best.map(|(_, r)| r)
    }

    fn plan_guarding(&self, board: &mut Vec<Job>) {
        for t in &self.rt.threats {
            let pos = block_of(t.pos);
            if manhattan(pos, self.center) > self.radius as u32 * 2 || self.rt.reach.blocked.contains(&t.handle) {
                continue;
            }
            board.push(Job { key: JobKey::Defend { target: t.handle }, at: pos, urgent: true, detail: Detail::Defend { kind: t.kind.clone(), pos } });
        }
        if self.rt.threats.is_empty() {
            for post in 0..POSTS {
                let at = self.post(post);
                board.push(Job { key: JobKey::Patrol { post }, at, urgent: false, detail: Detail::Patrol });
            }
        }
    }

    /// Patrol post `n`: the four compass points halfway to the camp's edge.
    pub fn post(&self, n: u8) -> Pos {
        let r = (self.radius / 2).max(4);
        let c = self.center;
        match n % 4 {
            0 => [c[0], c[1], c[2] - r],
            1 => [c[0] + r, c[1], c[2]],
            2 => [c[0], c[1], c[2] + r],
            _ => [c[0] - r, c[1], c[2]],
        }
    }

    fn plan_doctoring(&self, w: &dyn World, board: &mut Vec<Job>) {
        // With a hospital, patients are treated lying in bed there (as in MineColonies and the colony sim). A
        // downed patient is carried to a bed first, and tended on the ground only when none can be
        // reached.
        let hospital = !self.hospital_beds().is_empty();
        for c in &self.colonists {
            let on_ground = self.rt.downed.contains(&c.id) && !c.asleep;
            if self.on_pvp_party(c.id) {
                continue;
            }
            if hospital && !(c.sick && c.asleep) && !on_ground && !c.body.only_condition_care() {
                continue;
            }
            let Some(pick) = choose_medicine_for(&c.body, self.medicine_policy_of(c), &|m| self.stock(w, m)) else { continue };
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            if self.under_attack() && !super::defence::in_shelter(self, c, block_of(pos)) {
                continue;
            }
            if on_ground && self.rescue_possible(c, block_of(pos)) {
                continue;
            }
            board.push(Job {
                key: JobKey::Treat { patient: c.id.0 },
                at: block_of(pos),
                urgent: c.body.health_fraction() < 0.35 || c.body.bleed_rate() > 0.0 || c.body.infection_load() >= super::infection::LIFE_THREATENING || c.body.disease.is_some_and(|d| d.is_urgent()),
                detail: Detail::Treat { medicine: pick.item.unwrap_or_default().to_owned() },
            });
        }
    }

    /// C-downed-colonists: a downed colonist is carried to a bed, and tended there (`send_rescuers`
    /// picks who carries).
    fn plan_rescue(&self, w: &dyn World, board: &mut Vec<Job>) {
        if !self.rt.rules.rescue_downed {
            return;
        }
        for c in &self.colonists {
            let in_bed = c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep));
            if !self.rt.downed.contains(&c.id) || c.prisoner.is_some() || in_bed || self.on_pvp_party(c.id) {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            let patient = c.id.0;
            let Some(to) = self.rescue_dest(c, block_of(pos)) else { continue };
            board.push(Job { key: JobKey::Rescue { patient }, at: block_of(pos), urgent: true, detail: Detail::Rescue { to } });
        }
    }

    /// Whether a downed colonist lying at `from` can be got to a bed: there is a bed, someone to carry,
    /// and the last try did not fail (no way there).
    pub(crate) fn rescue_possible(&self, patient: &super::camp::Colonist, from: Pos) -> bool {
        self.rt.rules.rescue_downed
            && patient.prisoner.is_none()
            && !self.rt.backoff.contains_key(&JobKey::Rescue { patient: patient.id.0 })
            && self.rescue_dest(patient, from).is_some()
            && (0..self.colonists.len()).any(|r| self.can_rescue(r, patient.id))
    }

    /// Where a downed colonist is carried: a free hospital bed, else their own bed, else the nearest
    /// free bed.
    pub(crate) fn rescue_dest(&self, patient: &super::camp::Colonist, from: Pos) -> Option<Pos> {
        let mut held: Vec<Pos> = self.colonists.iter().filter(|o| o.id != patient.id).filter_map(|o| o.sickbed).collect();
        // A bed someone is in, going to, or being carried to.
        held.extend(self.colonists.iter().filter(|o| o.id != patient.id).filter_map(|o| o.task.as_ref()).flat_map(|t| &t.stages).filter_map(|st| match st.action {
            Action::Sleep { bed } => Some(bed),
            Action::Carry { patient: p, to } if p != patient.id.0 => Some(to),
            _ => None,
        }));
        let owned: Vec<Pos> = self.colonists.iter().filter(|o| o.id != patient.id).filter_map(|o| o.bed).collect();
        let pick = |by_hive: bool| {
            // FIRE-F4: never into a burning room.
            let open = |b: Pos| !self.burning_near(b) && (by_hive || !super::infest::near_hive(self, b));
            self.hospital_beds().into_iter().find(|&b| !held.contains(&b) && open(b))
                .or_else(|| patient.bed.filter(|&b| open(b)))
                .or_else(|| self.rt.beds.iter().copied().filter(|&b| !held.contains(&b) && !owned.contains(&b) && open(b)).min_by_key(|b| manhattan(*b, from)))
        };
        // A bed by a hive is the last resort: only a guard may carry there.
        pick(false).or_else(|| pick(true))
    }

    fn plan_research(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.research.active.is_empty() || self.stock(w, "minecraft:paper") == 0 {
            return;
        }
        for &desk in &self.rt.desks {
            board.push(Job { key: JobKey::Study { desk }, at: desk, urgent: false, detail: Detail::Study });
        }
    }

    fn plan_ranching(&self, w: &dyn World, board: &mut Vec<Job>) {
        super::animals::ranch::plan(self, w, board);
    }

    fn plan_machines(&self, w: &dyn World, board: &mut Vec<Job>) {
        for m in self.machines.iter().filter(|m| m.authorized) {
            let Some(inside) = w.container(m.at) else { continue };
            let out = inside.get(&m.output).copied().unwrap_or(0);
            if out > 0 && m.output != m.input {
                board.push(Job {
                    key: JobKey::MachineUnload { machine: m.id },
                    at: m.at,
                    urgent: false,
                    detail: Detail::MachineUnload { item: m.output.clone(), face: m.output_face, count: out },
                });
            }
            let have = inside.get(&m.input).copied().unwrap_or(0);
            let stock = self.stock(w, &m.input);
            if have < 16 && stock > 0 {
                board.push(Job {
                    key: JobKey::MachineLoad { machine: m.id },
                    at: m.at,
                    urgent: false,
                    detail: Detail::MachineLoad { item: m.input.clone(), face: m.input_face, count: stock.min(16 - have) },
                });
            }
        }
    }

    /// Fetches the inputs and crafts once at `at`; the product stays with the worker.
    pub(crate) fn stage_table_craft(&self, w: &dyn World, recipe: &super::Recipe, at: Pos, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        if self.work_spot_blocked(w, at) {
            return Err(Reason::WorkSpotBlocked);
        }
        for (item, n) in &recipe.inputs {
            self.fetch(w, item, *n, at, cargo, stages, reserved)?;
        }
        stages.push(Stage::timed(at, Action::Craft { recipe: recipe.clone() }, w.material_data().work_ticks(&recipe.inputs, 40)));
        Ok(())
    }

    /// Fetches, crafts `times` and stores the output, or hands the input to a machine; returns where it ends.
    pub(crate) fn stage_prepare(&self, w: &dyn World, i: usize, key: &JobKey, at: Pos, (recipe, times): (&super::Recipe, u32), cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<Pos, Reason> {
        if self.work_spot_blocked(w, at) {
            return Err(Reason::WorkSpotBlocked);
        }
        // Sewing is done beside the station, not in it; no room: nothing is fetched.
        let spot = if matches!(key, JobKey::Sew { .. } | JobKey::SewOrder { .. }) { self.stand_at_bench(w, i, at)? } else { at };
        let unchanged = matches!(recipe.execution, Some(super::RecipeExecution::Looming(_) | super::RecipeExecution::Enchanting(_))).then_some(&recipe.output);
        let worn = matches!(recipe.execution, Some(super::RecipeExecution::Smithing(super::SmithRecipe { upgrade: false, .. }))).then_some(&recipe.output);
        for (item, n) in &recipe.inputs {
            if worn == Some(item) {
                self.fetch_worn(w, self.colonists[i].id, item, at, stages, reserved)?;
            } else if unchanged == Some(item) {
                self.fetch_plain(w, self.colonists[i].id, item, n * times, at, stages, reserved)?;
            } else {
                self.fetch(w, item, n * times, at, cargo, stages, reserved)?;
            }
        }
        if self.takes_handoff(w, at, recipe) {
            let (input, _) = &recipe.inputs[0];
            // Face::Side: a craft handoff must not count down the player's furnace order.
            stages.push(Stage::timed(at, Action::Put { to: at, face: Face::Side, item: input.clone(), count: times }, 10));
            return Ok(at);
        }
        let ticks = match recipe.execution {
            Some(super::RecipeExecution::Smithing(_)) => 10,
            _ => w.material_data().work_ticks(&recipe.inputs, 10),
        };
        for _ in 0..times {
            stages.push(Stage::timed(spot, Action::Craft { recipe: recipe.clone() }, ticks));
        }
        let dest = self.product_store(w, self.colonists[i].id, &recipe.output, at).ok_or(Reason::NoStorageSpace)?;
        stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: recipe.output.clone(), count: recipe.count * times }));
        if let Some(super::RecipeExecution::Looming(step)) = &recipe.execution {
            for kept in step.kept_items() {
                stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: kept.to_owned(), count: times }));
            }
        }
        Ok(dest)
    }

    /// Adds stages that take `n` of `item` from stock unless the colonist carries enough.
    pub(crate) fn fetch(&self, w: &dyn World, item: &str, n: u32, near: Pos, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        let have = cargo.get(item).copied().unwrap_or(0);
        if have >= n {
            return Ok(());
        }
        let need = n - have;
        let (src, avail) = self.source(w, item, near, &[]).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let already: u32 = reserved.iter().filter(|r| r.0 == src && r.1 == item).map(|r| r.2).sum();
        if avail.saturating_sub(already) < need {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        stages.push(self.supply_take_stage(w, src, item.to_owned(), need));
        reserved.push((src, item.to_owned(), need));
        Ok(())
    }

    /// Stages for the professions planned here.
    pub(crate) fn stage_profession(
        &mut self,
        i: usize,
        job: &Job,
        w: &dyn World,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        if self.stage_chore(i, job, w, cargo, stages, reserved)? {
            return Ok(());
        }
        let at = job.at;
        match &job.detail {
            Detail::Trade { trader, item, count, buy } => {
                stages.push(Stage::timed(at, Action::Trade { trader: *trader, item: item.clone(), count: *count, buy: *buy }, 20));
            }
            Detail::Chop { .. } => {
                self.fetch_tool(i, w, ToolKind::Axe, cargo, stages, reserved)?;
                let stand = self.stand_spot(w, at, [at[0] + 2, at[1], at[2]], i);
                stages.push(Stage::timed(stand, Action::Break { pos: at, tool: Some(ToolKind::Axe) }, 30));
            }
            Detail::Replant { sapling } => {
                self.fetch(w, sapling, 1, at, cargo, stages, reserved)?;
                stages.push(Stage::timed(at, Action::UseOn { pos: at, item: sapling.clone() }, 4));
            }
            Detail::Dig { tool, ticks } => {
                let mine = super::mine_shaft::dig_stand(self, w, at).or_else(|| super::quarry::dig_stand(self, w, at));
                let block = w.block(at).id().unwrap_or("").to_owned();
                // A mine building's cells are taken with the tier the game's tags ask, not only the ore rows'.
                let tier = if mine.is_some() { break_rule(w, &block).drop_tier } else { super::ores::min_tool_tier(&block) };
                if let Some(tier) = tier {
                    self.fetch_tool_tier(i, w, *tool, tier, &block, cargo, stages, reserved)?;
                } else {
                    self.fetch_tool(i, w, *tool, cargo, stages, reserved)?;
                }
                let stand = mine.unwrap_or_else(|| self.stand_spot(w, at, [at[0] + 2, at[1] + 1, at[2]], i));
                let ladder = match super::mine_shaft::ladder_for(self, w, at, cargo, stages, reserved)? {
                    Some(stage) => Some(stage),
                    None => super::quarry::ladder_for(self, w, at, cargo, stages, reserved)?,
                };
                stages.push(Stage::timed(stand, Action::Break { pos: at, tool: Some(*tool) }, *ticks));
                stages.extend(ladder);
            }
            Detail::MineSet { want } if super::quarry::sets(self, at) => super::quarry::stage_set(self, w, at, *want, cargo, stages, reserved)?,
            Detail::MineSet { want } => super::mine_shaft::stage_set(self, w, at, *want, cargo, stages, reserved)?,
            Detail::MineHaul { item, to, count } => {
                super::mine_site::stage_haul(self, w, at, item, *count, *to, stages, reserved)?;
            }
            Detail::BlockOrder { kind, .. } => {
                let JobKey::BlockOrder { order } = job.key else { return Err(Reason::Refused("not a block order".into())) };
                self.block_order_open(order, w)?;
                match kind {
                    BlockOrderKind::Break { expect } => {
                        let rule = break_rule(w, expect);
                        // A tool the drops need is waited for; a faster one is taken only if the colony has it.
                        let tool = rule.tool.filter(|k| rule.drop_tier.is_some() || (w.hardness(at) != Some(0.0) && self.has_tool(i, w, *k, cargo)));
                        if let Some(tool) = tool {
                            match rule.drop_tier {
                                Some(tier) => self.fetch_tool_tier(i, w, tool, tier, expect, cargo, stages, reserved)?,
                                None => self.fetch_tool(i, w, tool, cargo, stages, reserved)?,
                            }
                        }
                        let stand = self.stand_spot(w, at, [at[0] + 2, at[1] + 1, at[2]], i);
                        stages.push(Stage::timed(stand, Action::Break { pos: at, tool }, self.build_dwell(i, true)));
                    }
                    BlockOrderKind::Place { item, block } => {
                        self.fetch(w, item, 1, at, cargo, stages, reserved)?;
                        let stand = self.stand_spot(w, at, [at[0] + 2, at[1], at[2]], i);
                        stages.push(Stage::timed(stand, Action::Place { pos: at, item: item.clone(), block: block.clone(), yaw: None, props: Vec::new() }, self.build_dwell(i, false)));
                    }
                }
            }
            Detail::SmeltLoad { ore, fuel, .. } => {
                let (src, n) = self.source(w, ore, at, &[]).ok_or_else(|| Reason::WaitingFor(ore.clone()))?;
                let n = n.min(16).min(self.ordered_left(ore).unwrap_or(u32::MAX));
                if n == 0 {
                    return Err(Reason::Refused("order covered".into()));
                }
                stages.push(self.supply_take_stage(w, src, ore.clone(), n));
                reserved.push((src, ore.clone(), n));
                if !fuel.is_empty() && !w.container(at).is_some_and(|c| c.contains_key(fuel)) {
                    self.fetch(w, fuel, 2, at, cargo, stages, reserved)?;
                    stages.push(Stage::new(at, Action::Put { to: at, face: Face::Side, item: fuel.clone(), count: 2 }));
                }
                stages.push(Stage::timed(at, Action::Put { to: at, face: Face::Up, item: ore.clone(), count: n }, 10));
            }
            Detail::Prepare { recipe, times } => {
                self.stage_prepare(w, i, &job.key, at, (recipe, *times), cargo, stages, reserved)?;
            }
            Detail::Defend { .. } => {
                let JobKey::Defend { target } = job.key else { return Err(Reason::Refused("not a fight".into())) };
                stages.push(Stage::new(at, Action::Attack { target }));
            }
            Detail::Patrol => {
                stages.push(Stage::timed(at, Action::Watch, 100));
            }
            Detail::Treat { .. } => {
                let JobKey::Treat { patient } = job.key else { return Err(Reason::Refused("no patient".into())) };
                let medicine = self.tending_medicine(i, patient, w, cargo);
                if let Some(item) = medicine {
                    self.fetch(w, item, 1, at, cargo, stages, reserved)?;
                }
                let lies = w.colonist_pos(super::ColonistId(patient)).map(block_of).ok_or(Reason::Unloaded)?;
                // The doctor stands beside the patient: a bed (or a wall) takes the patient's own cell.
                let from = w.colonist_pos(self.colonists[i].id).map_or(lies, block_of);
                let at = tending_spot(w, lies, from);
                // One timed stage per untended wound (worst bleeder first); one medicine for the visit.
                let wounds = self.index(super::ColonistId(patient)).map_or(1, |p| self.colonists[p].body.needing_tend().len().clamp(1, 255)) as u8;
                for step in 0..wounds {
                    stages.push(Stage::timed(at, Action::Treat { patient, item: medicine.unwrap_or_default().to_owned(), step, of: wounds }, 30));
                }
            }
            Detail::Revive => {
                let JobKey::Revive { corpse } = job.key else { return Err(Reason::Refused("no corpse".into())) };
                if self.revival_job(corpse, self.revival_marks.contains(&corpse), 1, w).is_none()
                    || !self.corpses.iter().any(|c| c.id == corpse && c.pos == at)
                    || self.colonists[i].priorities.get(Work::Doctor).is_none() {
                    return Err(Reason::Refused("revival unavailable".into()));
                }
                self.fetch(w, super::revival::SERUM_ITEM, 1, at, cargo, stages, reserved)?;
                let from = w.colonist_pos(self.colonists[i].id).map_or(at, block_of);
                stages.push(Stage::timed(tending_spot(w, at, from), Action::Revive { corpse, pos: at }, 100));
            }
            Detail::Operate { bill, item, medicine } => {
                let JobKey::Operate { patient, .. } = job.key else { return Err(Reason::Refused("no patient".into())) };
                self.stage_operation(w, patient, *bill, item.as_deref(), medicine, at, cargo, stages, reserved)?;
            }
            Detail::OperateCorpse { bill } => {
                let JobKey::OperateCorpse { corpse, .. } = job.key else { return Err(Reason::Refused("no corpse".into())) };
                self.stage_corpse_operation(w, corpse, *bill, stages)?;
            }
            Detail::Rescue { to } => {
                let JobKey::Rescue { patient } = job.key else { return Err(Reason::Refused("no patient".into())) };
                let from = w.colonist_pos(super::ColonistId(patient)).map(block_of).ok_or(Reason::Unloaded)?;
                stages.push(Stage::timed(from, Action::Carry { patient, to: *to }, 20));
                stages.push(Stage::new(*to, Action::Carry { patient, to: *to }));
            }
            Detail::FeedPatient { .. } => {
                let JobKey::FeedPatient { patient } = job.key else { return Err(Reason::Refused("no patient".into())) };
                self.stage_feeding(w, i, patient, stages, reserved)?;
            }
            Detail::Strip => {
                let JobKey::Strip { corpse } = job.key else { return Err(Reason::Refused("no corpse".into())) };
                let from = self.corpses.iter().find(|c| c.id == corpse).map(|c| c.pos).ok_or(Reason::Refused("no corpse".into()))?;
                stages.push(Stage::timed(from, Action::Strip { corpse }, super::corpses::STRIP_TICKS));
            }
            Detail::Bury { to, grave } => {
                let (JobKey::Bury { corpse, .. } | JobKey::Undertake { corpse, .. }) = job.key else { return Err(Reason::Refused("no corpse".into())) };
                let from = self.corpses.iter().find(|c| c.id == corpse).map(|c| c.pos).ok_or(Reason::Refused("no corpse".into()))?;
                stages.push(Stage::timed(from, Action::Haul { corpse, to: *to, grave: *grave }, 20));
                let dig = if matches!(job.key, JobKey::Undertake { .. }) { super::corpses::BURY_TICKS } else { 0 };
                let lay = Action::Haul { corpse, to: *to, grave: *grave };
                stages.push(if dig > 0 { Stage::timed(*to, lay, dig) } else { Stage::new(*to, lay) });
            }
            Detail::Study => {
                self.fetch(w, "minecraft:paper", 1, at, cargo, stages, reserved)?;
                stages.push(Stage::timed(at, Action::Study { desk: at }, 200));
            }
            Detail::Breed { food, pair } => {
                self.fetch(w, food, 2, at, cargo, stages, reserved)?;
                let bees = matches!(&job.key, JobKey::Breed { kind, .. } if kind == "minecraft:bee");
                if bees {
                    stages.push(super::mobs::apiary::feed_stage(at, food, *pair));
                }
                for target in pair.iter().filter(|_| !bees) {
                    let p = self.rt.animals.iter().find(|(_, a)| a.handle == *target).map_or(at, |(_, a)| block_of(a.pos));
                    stages.push(Stage::timed(p, Action::Interact { target: *target, item: food.clone() }, 10));
                }
            }
            Detail::Shear => {
                let JobKey::Shear { target } = job.key else { return Err(Reason::Refused("no sheep".into())) };
                self.fetch_tool(i, w, ToolKind::Shears, cargo, stages, reserved)?;
                stages.push(Stage::timed(at, Action::Interact { target, item: "minecraft:shears".into() }, 20));
            }
            Detail::Collect { .. } => {
                let JobKey::Collect { handle } = job.key else { return Err(Reason::Refused("nothing there".into())) };
                stages.push(Stage::new(at, Action::PickUp { handle }));
            }
            Detail::MachineRun { run } => {
                self.rt.craft_acting = self.craft_job_of_run(*run);
                let staged = self.stage_machine_run(w, (i, *run), at, cargo, stages, reserved);
                self.rt.craft_acting = None;
                staged?;
            }
            Detail::CraftStep { job, step, .. } => self.stage_craft_step(i, w, (*job, *step), at, cargo, stages, reserved)?,
            Detail::MachineLoad { item, face, count } | Detail::MachineUnload { item, face, count } => {
                let (JobKey::MachineLoad { machine } | JobKey::MachineUnload { machine }) = job.key else {
                    return Err(Reason::Refused("no machine".into()));
                };
                let m = self.machines.iter().find(|m| m.id == machine).cloned().ok_or(Reason::NoStation)?;
                if !m.authorized {
                    return Err(Reason::Refused("not authorized".into()));
                }
                if let Some(tool) = &m.tool {
                    if !cargo.contains_key(tool) && w.equipment(self.colonists[i].id).get(&Slot::MainHand) != Some(tool) {
                        let (src, _) = self.source(w, tool, at, &[]).ok_or_else(|| Reason::NoTool(tool.clone()))?;
                        stages.push(self.supply_take_stage(w, src, tool.clone(), 1));
                        reserved.push((src, tool.clone(), 1));
                    }
                    stages.push(Stage::new(at, Action::Equip { slot: Slot::MainHand, item: tool.clone() }));
                }
                if matches!(job.detail, Detail::MachineLoad { .. }) {
                    let (src, n) = self.source(w, item, at, &[]).ok_or_else(|| Reason::WaitingFor(item.clone()))?;
                    let n = n.min(*count);
                    stages.insert(0, self.supply_take_stage(w, src, item.clone(), n));
                    reserved.push((src, item.clone(), n));
                    stages.push(Stage::timed(at, Action::Put { to: at, face: *face, item: item.clone(), count: n }, 10));
                } else {
                    let dest = self.product_store(w, self.colonists[i].id, item, at).ok_or(Reason::NoStorageSpace)?;
                    stages.push(Stage::timed(at, Action::Take { from: at, face: *face, item: item.clone(), count: *count, plain: false }, 10));
                    stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: item.clone(), count: *count }));
                }
            }
            Detail::Tame { .. }
            | Detail::Train { .. }
            | Detail::FeedAnimal { .. }
            | Detail::FillTrough { .. }
            | Detail::DropFeed { .. }
            | Detail::Gather { .. }
            | Detail::Rope { .. }
            | Detail::Slaughter { .. }
            | Detail::RescueAnimal { .. }
            | Detail::Butcher { .. } => super::animals::stage(self, i, job, w, cargo, stages, reserved)?,
            Detail::ClearSite { .. } => super::infest::stage(self, i, job, w, cargo, stages, reserved)?,
            Detail::PackHaul { .. }
            | Detail::HiveHarvest { .. }
            | Detail::Cure { .. }
            | Detail::RepairGolem { .. }
            | Detail::BuildGolem { .. } => super::mobs::stage(self, i, job, w, cargo, stages, reserved)?,
            Detail::PackCaravan { .. } => super::caravan::stage(self, i, job, w, cargo, stages, reserved)?,
            Detail::RepairPower { block, props, clear_burnt } => {
                if !cargo.contains_key(block) {
                    self.fetch(w, block, 1, job.at, cargo, stages, reserved)?;
                }
                let stand = self.stand_spot(w, job.at, job.at, i);
                if *clear_burnt {
                    stages.push(Stage::timed(stand, Action::Break { pos: job.at, tool: None }, 15));
                }
                stages.push(Stage::timed(stand, Action::Place { pos: job.at, item: block.clone(), block: block.clone(), yaw: None, props: props.clone() }, 15));
            }
            Detail::RearmDefence { .. } | Detail::FireMortar { .. } => super::defences::stage(self, i, job, w, cargo, stages, reserved)?,
            Detail::ServiceConverter => {
                let stand = self.stand_spot(w, job.at, job.at, i);
                stages.push(Stage::timed(stand, Action::ServiceConverter { pos: job.at }, 60));
            }
            Detail::BatterySwap { swap } => {
                let source = self.stand_spot(w, swap.source, swap.source, i);
                let target = self.stand_spot(w, swap.target, swap.target, i);
                stages.push(Stage::timed(source, Action::BatterySwapPickup { swap: *swap }, 20));
                stages.push(Stage::timed(target, Action::BatterySwap { swap: *swap }, 20));
                stages.push(Stage::timed(source, Action::BatterySwapReturn { swap: *swap }, 20));
            }
            _ => return Err(Reason::Refused("unknown job".into())),
        }
        Ok(())
    }
}

#[cfg(test)]
mod block_order_tests {
    use super::*;

    fn stone() -> BlockView {
        BlockView::Block { id: "minecraft:stone".into(), mature: false }
    }

    fn brk() -> BlockOrderKind {
        BlockOrderKind::Break { expect: "minecraft:stone".into() }
    }

    fn put() -> BlockOrderKind {
        BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }
    }

    #[test]
    fn break_order_expects_the_exact_block() {
        assert_eq!(block_order_state(&brk(), stone()), OrderState::Open);
        assert_eq!(block_order_state(&brk(), BlockView::Block { id: "minecraft:granite".into(), mature: false }), OrderState::Stale);
        assert_eq!(block_order_state(&brk(), BlockView::Air), OrderState::Done);
        assert_eq!(block_order_state(&brk(), BlockView::Unloaded), OrderState::Waiting);
    }

    #[test]
    fn place_order_needs_an_empty_cell() {
        assert_eq!(block_order_state(&put(), BlockView::Air), OrderState::Open);
        assert_eq!(block_order_state(&put(), BlockView::Block { id: "minecraft:cobblestone".into(), mature: false }), OrderState::Done);
        assert_eq!(block_order_state(&put(), stone()), OrderState::Stale);
    }
}
