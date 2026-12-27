//! REPAIR (`specs/REPAIR.md`), slice RP1: the record of the building blocks a colony lost.

use super::animals::big_beds;
use super::bed_place;
use super::camp::{BuildOrder, Camp};
use super::construction::{Class, Kind, classify};
use super::mobs::enderman::{TERRAIN, TERRAIN_KEY};
use super::rules::Rules;
use super::{BlockView, Pos, World, blueprint, corpses, filth, work_orders_ui};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// The town hall block (`engine::townhall::TOWN_HALL`).
pub const TOWN_HALL: &str = "foundry_settlements:town_hall";
/// Ticks an attached neighbour of a removed block is watched for popping off.
pub const WATCH_TICKS: u64 = 40;
pub const WATCH_CAP: usize = 256;
/// Ticks between the passes that clear ghosts whose block is back.
pub const FILLED_EVERY: u64 = 100;
/// Ticks between "is damaged" chat lines for the same building.
pub const CHAT_COOLDOWN: u64 = 600;

/// What took the block (for the window and chat).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    Fire,
    Explosion,
    Raider,
    Mob,
    Player,
    Other,
}

pub type Props = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostBlock {
    pub pos: Pos,
    pub block: String,
    /// The full state as it stood, world-oriented; write it only through [`restorable`].
    pub props: Props,
    /// What places it; `None`: shown, but colonists skip it.
    pub item: Option<String>,
    /// The building's origin.
    pub building: Pos,
    pub cause: Cause,
    pub at: u64,
    /// The block still stands, turned another way: no item is needed to put it right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turned: bool,
}

impl GhostBlock {
    /// Where the order repairing this cell stands: its building, or the cell itself for taken terrain.
    pub(crate) fn order_origin(&self) -> Pos {
        if self.building == TERRAIN_KEY { self.pos } else { self.building }
    }
}

/// A camp's ghosts, oldest first, one per cell.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct DamageBook {
    ghosts: Vec<GhostBlock>,
    /// The cap's drop was logged; cleared once the book has room.
    pub full_warned: bool,
    /// Buildings whose ghost order a player cancelled.
    pub paused: Vec<Pos>,
    #[serde(skip)]
    cells: HashSet<Pos>,
    /// Bumped by every change, so the hooks' snapshot knows when to rebuild.
    #[serde(skip)]
    revision: u64,
}

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Saved {
    ghosts: Vec<GhostBlock>,
    full_warned: bool,
    paused: Vec<Pos>,
}

impl From<Saved> for DamageBook {
    fn from(s: Saved) -> DamageBook {
        let cells = s.ghosts.iter().map(|g| g.pos).collect();
        DamageBook { ghosts: s.ghosts, full_warned: s.full_warned, paused: s.paused, cells, revision: 0 }
    }
}

impl DamageBook {
    pub fn is_empty(&self) -> bool {
        self.ghosts.is_empty() && !self.full_warned && self.paused.is_empty()
    }

    pub fn ghosts(&self) -> &[GhostBlock] {
        &self.ghosts
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn contains(&self, pos: Pos) -> bool {
        self.cells.contains(&pos)
    }

    pub fn get(&self, pos: Pos) -> Option<&GhostBlock> {
        self.ghosts.iter().find(|g| g.pos == pos)
    }

    fn push(&mut self, ghost: GhostBlock) {
        if self.cells.insert(ghost.pos) {
            self.ghosts.push(ghost);
            self.revision += 1;
        }
    }

    /// The turned block at `pos` is going too: its ghost now waits for any placement of it.
    fn lose(&mut self, pos: Pos) {
        if let Some(g) = self.ghosts.iter_mut().find(|g| g.pos == pos && g.turned) {
            g.turned = false;
            self.revision += 1;
        }
    }

    fn remove(&mut self, which: impl Fn(&GhostBlock) -> bool) -> Vec<GhostBlock> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ghosts).into_iter().partition(|g| which(g));
        self.ghosts = kept;
        self.revision += gone.len() as u64;
        for g in &gone {
            self.cells.remove(&g.pos);
        }
        let ghosts = &self.ghosts;
        self.paused.retain(|b| ghosts.iter().any(|g| g.building == *b));
        gone
    }

    /// Drops the oldest ghost, and its other half with it.
    fn drop_oldest(&mut self) -> Vec<GhostBlock> {
        let Some(first) = self.ghosts.first() else { return Vec::new() };
        let (pos, other) = (first.pos, self.other_half(first));
        self.remove(|g| g.pos == pos || Some(g.pos) == other)
    }

    fn other_half(&self, ghost: &GhostBlock) -> Option<Pos> {
        let other = partner(ghost.pos, &ghost.block, &ghost.props)?;
        self.get(other).filter(|g| g.block == ghost.block).map(|g| g.pos)
    }
}

/// The rules the camp reads, set by the adapter before each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `repair_ghosts` off: nothing new is recorded.
    pub off: bool,
    pub cap: usize,
    /// `repair_auto` and `repair_delay_seconds` (in ticks).
    pub auto: bool,
    pub delay: u64,
}

impl Settings {
    /// Whether a lost block can be written down at all.
    pub fn records(&self) -> bool {
        !self.off && self.cap > 0
    }

    pub fn of(rules: &Rules) -> Settings {
        Settings { off: !rules.repair_ghosts, cap: rules.repair_ghost_cap.max(0) as usize, auto: rules.repair_auto, delay: rules.repair_delay_seconds.max(0) as u64 * 20 }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&Rules::default())
    }
}

/// A footprint cell as it stood.
#[derive(Clone, Debug)]
pub struct Seen {
    pub pos: Pos,
    pub block: String,
    pub props: Props,
    /// The block stays and only turns.
    pub turned: bool,
}

#[derive(Clone, Debug)]
struct Watched {
    seen: Seen,
    building: Pos,
    cause: Cause,
    until: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DamageRt {
    pub settings: Settings,
    watch: Vec<Watched>,
    /// Ghosts the cap pushed out since the last report, by building.
    dropped: BTreeMap<Pos, usize>,
    pub(crate) last_filled: Option<u64>,
    pub(crate) last_repair: Option<u64>,
    /// A first Clear press on this building: the next one confirms.
    pub clear_armed: Option<(Pos, u64)>,
    // REPAIR-RP5: buildings damaged since the last tick, and when each last chatted.
    notify: Vec<Pos>,
    last_chat: BTreeMap<Pos, u64>,
}

impl DamageRt {
    pub fn watching(&self) -> usize {
        self.watch.len()
    }
}

/// The recorded properties a server write may set: orientation and shape, never contents or fuel.
pub fn restorable(props: &[(String, String)]) -> Props {
    const KEEP: [&str; 11] = ["facing", "axis", "half", "hinge", "shape", "rotation", "face", "attachment", "hanging", "open", "type"];
    props.iter().filter(|(k, v)| KEEP.contains(&k.as_str()) && !(k == "type" && v == "double")).cloned().collect()
}

/// Whether the same block now stands another way (REPAIR.md section 1): placement orientation only, never what use,
/// neighbours or time change (`open`, `powered`, `lit`, `waterlogged`, `shape`, a chest's `type`, growth, levels).
pub fn reoriented(block: &str, was: &[(String, String)], now: &[(String, String)]) -> bool {
    const ORIENTATION: [&str; 9] = ["facing", "axis", "half", "hinge", "rotation", "face", "attachment", "hanging", "type"];
    // Opening a fence gate from the other side turns it round, so only its axis counts.
    ORIENTATION.iter().any(|&key| {
        if key == "type" && !block.ends_with("_slab") {
            return false;
        }
        match (prop(was, key), prop(now, key)) {
            (Some(a), Some(b)) if key == "facing" && block.ends_with("_fence_gate") => ["north", "south"].contains(&a) != ["north", "south"].contains(&b),
            (Some(a), Some(b)) => a != b,
            _ => false,
        }
    })
}

pub(crate) fn prop<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Where the other half of a door or bed in this state is.
pub(crate) fn partner(pos: Pos, block: &str, props: &[(String, String)]) -> Option<Pos> {
    let [x, y, z] = pos;
    if block.ends_with("_door") {
        return match prop(props, "half")? {
            "lower" => Some([x, y + 1, z]),
            "upper" => Some([x, y - 1, z]),
            _ => None,
        };
    }
    if !super::blueprint::is_two_part_bed(block) {
        return None;
    }
    let (dx, dz) = match prop(props, "facing")? {
        "north" => (0, -1),
        "south" => (0, 1),
        "west" => (-1, 0),
        "east" => (1, 0),
        _ => return None,
    };
    let sign = match prop(props, "part")? {
        "foot" => 1,
        "head" => -1,
        _ => return None,
    };
    Some([x + sign * dx, y, z + sign * dz])
}

/// A big animal bed is one thing to repair: any of its cells stands for its origin.
fn whole(mut cell: Seen) -> Seen {
    let state = prop(&cell.props, "facing").zip(prop(&cell.props, "index")).and_then(|(front, index)| big_beds::state_of(&cell.block, front, index));
    let Some(origin) = state.and_then(|s| bed_place::origin(cell.pos, s.size, s.facing, s.index())) else { return cell };
    cell.pos = origin;
    if let Some(index) = cell.props.iter_mut().find(|(k, _)| k == "index") {
        index.1 = "0".to_owned();
    }
    cell
}

/// Whether losing this block leaves a ghost: not natural growth, weather, fire, fluid or Foundry's litter.
pub fn ghostable(block: &str, props: &[(String, String)]) -> bool {
    const NEVER: [&str; 47] = [
        "air", "cave_air", "void_air", "fire", "soul_fire", "water", "lava", "bubble_column", "snow", "ice", "frosted_ice",
        "wheat", "potatoes", "carrots", "beetroots", "melon_stem", "pumpkin_stem", "attached_melon_stem", "attached_pumpkin_stem",
        "nether_wart", "cocoa", "sweet_berry_bush", "torchflower_crop", "pitcher_crop", "mangrove_propagule",
        "short_grass", "tall_grass", "fern", "large_fern", "dead_bush", "dandelion", "poppy", "blue_orchid", "allium", "azure_bluet",
        "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "sunflower", "lilac", "rose_bush", "peony", "torchflower",
        "pitcher_plant", "moving_piston", "piston_head",
    ];
    if block == corpses::BLOCK || block == corpses::NAMED_GRAVE || filth::Kind::of_block(block).is_some() {
        return false;
    }
    let Some(id) = block.strip_prefix("minecraft:") else { return true };
    !(NEVER.contains(&id) || id.ends_with("_sapling") || id.ends_with("_tulip") || (id.ends_with("_leaves") && prop(props, "persistent") == Some("false")))
}

/// What places `block` where no blueprint part names it; `None` where no item can.
pub fn item_for(block: &str) -> Option<String> {
    let id = block.strip_prefix("minecraft:").unwrap_or(block);
    let item = match id {
        "redstone_wire" => "minecraft:redstone",
        "tripwire" => "minecraft:string",
        "farmland" | "dirt_path" | "grass_block" | "mycelium" | "podzol" => "minecraft:dirt",
        "crimson_nylium" | "warped_nylium" => "minecraft:netherrack",
        "piston_head" | "moving_piston" | "nether_portal" | "end_portal" | "end_gateway" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron"
        | "powder_snow" | "spawner" | "budding_amethyst" | "reinforced_deepslate" | "big_dripleaf_stem" | "cave_vines" | "cave_vines_plant"
        | "kelp_plant" | "twisting_vines_plant" | "weeping_vines_plant" => return None,
        _ if id.starts_with("potted_") || id.starts_with("infested_") || id.ends_with("candle_cake") => return None,
        _ => return Some(blueprint::floor_form(block)),
    };
    Some(item.to_owned())
}

/// Whether the cell lost its block (REPAIR.md section 1); pistons only move blocks (decision 8).
fn gone(w: &dyn World, pos: Pos) -> bool {
    match w.block(pos) {
        BlockView::Unloaded => false,
        BlockView::Air => true,
        BlockView::Block { id, .. } => matches!(id.as_str(), "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:lava") || filth::Kind::of_block(&id).is_some(),
    }
}

/// Whether `block` next to a removed one may fall off with it.
pub(crate) fn attached(block: &str, above: bool) -> bool {
    match classify(block) {
        Class::NonSolid | Class::Decor => true,
        Class::WeakSolid => above,
        Class::Solid => false,
    }
}

fn read(w: &dyn World, pos: Pos) -> Option<Seen> {
    let (block, props) = w.full_state(pos)?;
    ghostable(&block, &props).then_some(Seen { pos, block, props, turned: false })
}

/// The cells an order's blueprint fills, both halves of two-part blocks.
pub(crate) fn order_cells(o: &BuildOrder) -> impl Iterator<Item = Pos> + '_ {
    o.blueprint.parts.iter().enumerate().flat_map(move |(k, part)| {
        let at = o.part_pos(k);
        let others = blueprint::companions(&part.block, at, part.facing.map(|f| (f + o.rot) % 4));
        std::iter::once(at).chain(others.into_iter().map(|(other, ..)| other))
    })
}

impl Camp {
    /// The building whose blueprint (or town hall block) holds `pos`.
    pub fn footprint(&self, pos: Pos) -> Option<Pos> {
        self.standing_part(pos).or_else(|| (self.hall == Some(pos)).then_some(pos))
    }

    /// Call BEFORE removing a footprint block: records it (and a door's or bed's other half) and watches
    /// what hangs on it. False: not a footprint cell, or not recorded.
    pub fn damage(&mut self, w: &dyn World, at: Pos, cause: Cause) -> bool {
        if self.rt.damage.settings.off {
            return false;
        }
        let Some(building) = self.footprint(at) else { return false };
        let Some(seen) = read(w, at) else { return false };
        let mut cells = vec![whole(seen)];
        if let Some(other) = partner(at, &cells[0].block, &cells[0].props) {
            if self.footprint(other) == Some(building) {
                cells.extend(read(w, other).filter(|o| o.block == cells[0].block));
            }
        }
        let taken: Vec<Pos> = cells.iter().map(|c| c.pos).collect();
        if !self.record_damage(building, cells, cause, w.time()) {
            return false;
        }
        self.watch_attached(w, &taken, cause);
        true
    }

    /// Cells the hooks saw go from the building at `building`; a door's or bed's halves are recorded together.
    pub fn record_removed(&mut self, building: Pos, cells: Vec<Seen>, now: u64) -> bool {
        self.record_removed_with(building, cells, Cause::Other, now)
    }

    /// Like [`Self::record_removed`], attributing the damage to `cause`.
    pub fn record_removed_with(&mut self, building: Pos, mut cells: Vec<Seen>, cause: Cause, now: u64) -> bool {
        let mut recorded = false;
        while !cells.is_empty() {
            let first = whole(cells.remove(0));
            let other = partner(first.pos, &first.block, &first.props);
            let mut group = vec![first];
            if let Some(i) = cells.iter().position(|c| Some(c.pos) == other && c.block == group[0].block) {
                group.push(cells.remove(i));
            }
            recorded |= self.record_damage(building, group, cause, now);
        }
        recorded
    }

    /// Records cells that stood together (both halves of a door): all that are new, or none.
    fn record_damage(&mut self, building: Pos, mut cells: Vec<Seen>, cause: Cause, now: u64) -> bool {
        let Settings { off, cap, .. } = self.rt.damage.settings;
        // An open order redraws what is missing by itself; a ghost repair order only holds what was recorded.
        if off || self.orders.iter().any(|o| !o.done && !o.ghosts && o.origin == building) {
            return false;
        }
        cells.retain(|c| {
            let known = self.damage.contains(c.pos);
            if known && !c.turned {
                self.damage.lose(c.pos);
            }
            !known
        });
        if cells.is_empty() || cells.len() > cap {
            return false;
        }
        // Lowering the cap trims nothing: the book only stops growing.
        let excess = (self.damage.ghosts.len() + cells.len()).saturating_sub(cap).min(cells.len());
        let mut freed = 0;
        while freed < excess {
            let dropped = self.damage.drop_oldest();
            if dropped.is_empty() {
                break;
            }
            freed += dropped.len();
            for g in dropped {
                *self.rt.damage.dropped.entry(g.building).or_default() += 1;
            }
        }
        for cell in cells {
            let item = self.ghost_item(building, &cell);
            let Seen { pos, block, props, turned } = cell;
            self.damage.push(GhostBlock { pos, block, props, item, building, cause, at: now, turned });
        }
        self.damage.paused.retain(|b| *b != building);
        if !self.rt.damage.notify.contains(&building) {
            self.rt.damage.notify.push(building);
        }
        true
    }

    /// The standing blueprint part's item when the block matches it, else the block's own.
    fn ghost_item(&self, building: Pos, cell: &Seen) -> Option<String> {
        let standing = self.orders.iter().rev().find(|o| o.done && o.origin == building);
        let part = standing.and_then(|o| {
            o.blueprint.parts.iter().enumerate().find(|(k, part)| {
                let at = o.part_pos(*k);
                at == cell.pos || blueprint::companions(&part.block, at, part.facing.map(|f| (f + o.rot) % 4)).iter().any(|(other, ..)| *other == cell.pos)
            })
        });
        match part {
            Some((_, part)) if blueprint::same_block(&cell.block, &part.block) => Some(part.item.clone()),
            _ => item_for(&cell.block),
        }
    }

    fn watch_attached(&mut self, w: &dyn World, from: &[Pos], cause: Cause) {
        let until = w.time() + WATCH_TICKS;
        let mut queue: VecDeque<Pos> = from.iter().copied().collect();
        let mut visited: HashSet<Pos> = from.iter().copied().collect();
        while let Some([x, y, z]) = queue.pop_front() {
            for n in [[x, y + 1, z], [x, y - 1, z], [x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]] {
                if self.rt.damage.watch.len() >= WATCH_CAP {
                    return;
                }
                if visited.contains(&n) || self.damage.contains(n) {
                    continue;
                }
                let Some(building) = self.footprint(n) else { continue };
                let Some(seen) = read(w, n).filter(|s| attached(&s.block, n[1] > y)) else { continue };
                visited.insert(n);
                queue.push_back(n);
                match self.rt.damage.watch.iter_mut().find(|e| e.seen.pos == n) {
                    Some(entry) => entry.until = until,
                    None => self.rt.damage.watch.push(Watched { seen, building, cause, until }),
                }
            }
        }
    }

    /// Removes the ghosts of one building, or all of them; how many went.
    pub fn clear_damage(&mut self, building: Option<Pos>) -> usize {
        let wanted = |b: Pos| building.is_none_or(|only| only == b);
        self.rt.damage.watch.retain(|e| !wanted(e.building));
        self.damage.remove(|g| wanted(g.building)).len()
    }

    /// Clears the ghost at `pos` (and its other half) when its block is there again; what was cleared. A turned
    /// block must stand as recorded, unless it was just `placed` anew.
    pub fn fill_ghost(&mut self, w: &dyn World, pos: Pos, placed: bool) -> Vec<GhostBlock> {
        let Some(ghost) = self.damage.get(pos) else { return Vec::new() };
        let Some((block, props)) = w.full_state(pos) else { return Vec::new() };
        let double = prop(&ghost.props, "type") == Some("double");
        if !blueprint::stands(w, pos, &block, &ghost.block) || (double && prop(&props, "type") != Some("double")) {
            return Vec::new();
        }
        let other = self.damage.other_half(ghost);
        if !placed {
            if let Some(other_pos) = other {
                if !w.full_state(other_pos).is_some_and(|(b, _)| blueprint::stands(w, other_pos, &b, &ghost.block)) {
                    return Vec::new();
                }
            }
            if std::iter::once(pos).chain(other).any(|p| self.still_turned(w, p)) {
                return Vec::new();
            }
        }
        let cleared = self.damage.remove(|g| g.pos == pos || Some(g.pos) == other);
        self.hall_back(&cleared);
        cleared
    }

    /// Whether the turned ghost at `pos` has its block there, still the wrong way.
    pub(crate) fn still_turned(&self, w: &dyn World, pos: Pos) -> bool {
        let Some(g) = self.damage.get(pos).filter(|g| g.turned) else { return false };
        w.full_state(pos).is_some_and(|(block, props)| block == g.block && reoriented(&block, &g.props, &props))
    }

    fn hall_back(&mut self, cleared: &[GhostBlock]) {
        if let Some(hall) = cleared.iter().find(|g| g.block == TOWN_HALL) {
            self.hall = Some(hall.pos);
        }
    }

    /// Drops the ghost at `pos` (and its other half) whatever stands there: its repair order is done with it.
    pub(crate) fn settle_ghost(&mut self, pos: Pos) {
        let Some(ghost) = self.damage.get(pos) else { return };
        let other = self.damage.other_half(ghost);
        let cleared = self.damage.remove(|g| g.pos == pos || Some(g.pos) == other);
        self.hall_back(&cleared);
    }

    /// Fills the ghost at `pos` and puts the recorded orientation back; whether one was filled.
    pub fn refill(&mut self, w: &mut dyn World, pos: Pos, placed_anew: bool) -> bool {
        let Some((placed, props)) = w.full_state(pos) else { return false };
        let kept: Vec<Pos> = self.damage.ghosts.iter().filter(|g| g.turned && !placed_anew).map(|g| g.pos).collect();
        // A bed laid another way leaves its head where the recorded one is not.
        let stray = partner(pos, &placed, &props);
        let cleared = self.fill_ghost(w, pos, placed_anew);
        // A turned block that came back by itself stands right already.
        for g in cleared.iter().filter(|g| !kept.contains(&g.pos)) {
            let Some((held, _)) = w.full_state(g.pos) else { continue };
            // Grass grown on a dirt ghost matches it but stays grass.
            if blueprint::floor_form(&held) == blueprint::floor_form(&g.block) || w.block(g.pos) == BlockView::Air {
                w.restore_block(g.pos, &g.block, &restorable(&g.props));
            }
        }
        if let Some(stray) = stray.filter(|s| cleared.len() > 1 && !cleared.iter().any(|g| g.pos == *s)) {
            if w.full_state(stray).is_some_and(|(b, _)| b == placed) {
                w.restore_block(stray, "minecraft:air", &[]);
            }
        }
        !cleared.is_empty()
    }

    /// A member built something else on the ghost at `pos`: the ghost (and its other half) goes and the blueprint updates.
    pub fn redesign(&mut self, w: &dyn World, pos: Pos) -> bool {
        let Some(ghost) = self.damage.get(pos) else { return false };
        let (id, props) = match w.full_state(pos) {
            Some(state) => state,
            None => match w.block(pos) {
                BlockView::Block { id, .. } => (id, Vec::new()),
                _ => return false,
            },
        };
        if !ghostable(&id, &props) || blueprint::same_block(&id, &ghost.block) {
            return false;
        }
        let (other, building, origin) = (self.damage.other_half(ghost), ghost.building, ghost.order_origin());
        let cleared = !self.damage.remove(|g| g.pos == pos || Some(g.pos) == other).is_empty();
        if cleared {
            self.replace_blueprint_cell(building, pos, &id, &props);
        }
        // No builder may tear the new block out.
        self.drop_order_at(building, origin);
        cleared
    }

    /// The building `at` belongs to: its ghost's, its footprint's, else the one whose plot holds it.
    pub fn building_at(&self, at: Pos) -> Option<Pos> {
        let in_plot = || {
            self.standing_orders().into_iter().find(|o| {
                let (min, max) = o.plot();
                (0..3).all(|k| min[k] <= at[k] && at[k] <= max[k])
            })
        };
        self.damage.get(at).map(|g| g.building).or_else(|| self.footprint(at)).or_else(|| in_plot().map(|o| o.origin))
    }

    /// Every footprint cell with its building's origin.
    pub fn footprint_cells(&self) -> Vec<(Pos, Pos)> {
        let mut cells: Vec<(Pos, Pos)> = self.standing_orders().into_iter().flat_map(|o| order_cells(o).map(|c| (c, o.origin))).collect();
        cells.extend(self.hall.map(|h| (h, h)));
        cells
    }

    /// The newest finished order at each origin, unless that one removed the building.
    pub(crate) fn standing_orders(&self) -> Vec<&BuildOrder> {
        let mut seen = HashSet::new();
        self.orders.iter().rev().filter(|o| o.done && o.blueprint.name != TERRAIN && seen.insert(o.origin) && o.kind != Kind::Remove).collect()
    }

    pub(crate) fn standing_order_mut(&mut self, building: Pos) -> Option<&mut BuildOrder> {
        let idx = self.orders.iter().rposition(|o| o.done && o.origin == building)?;
        (self.orders[idx].kind != Kind::Remove).then(|| &mut self.orders[idx])
    }

    /// Removes accepted-broken cells from the standing building's blueprint.
    pub(crate) fn remove_blueprint_cells(&mut self, building: Pos, cells: &[Pos]) {
        if cells.is_empty() {
            return;
        }
        let Some(order) = self.standing_order_mut(building) else { return };
        let rot = order.rot;
        let kept: Vec<_> = order
            .blueprint
            .parts
            .iter()
            .enumerate()
            .filter(|(k, part)| {
                let at = order.part_pos(*k);
                let others = blueprint::companions(&part.block, at, part.facing.map(|f| (f + rot) % 4));
                !cells.contains(&at) && !others.iter().any(|(s, ..)| cells.contains(s))
            })
            .map(|(_, part)| part.clone())
            .collect();
        order.blueprint.parts = kept;
    }

    /// Updates a standing building's blueprint part at `pos` after a member replaces it.
    pub(crate) fn replace_blueprint_cell(&mut self, building: Pos, pos: Pos, block: &str, props: &[(String, String)]) {
        let Some(order) = self.standing_order_mut(building) else { return };
        let rot = order.rot;
        let inv_rot = (4 - (rot % 4)) % 4;
        let idx = order.blueprint.parts.iter().enumerate().find_map(|(k, part)| {
            let at = order.part_pos(k);
            let others = blueprint::companions(&part.block, at, part.facing.map(|f| (f + rot) % 4));
            (at == pos || others.iter().any(|(other, ..)| *other == pos)).then_some(k)
        });
        let Some(k) = idx else { return };
        let local_props = blueprint::rotate_props(&restorable(props), inv_rot);
        let facing = prop(&local_props, "facing").and_then(|f| ["south", "west", "north", "east"].iter().position(|s| *s == f)).map(|i| i as u8);
        let part = &mut order.blueprint.parts[k];
        part.block = block.to_owned();
        part.item = item_for(block).unwrap_or_else(|| block.to_owned());
        part.facing = facing;
        part.props = local_props;
    }

    /// Drops ghosts at `cells` (and their watch entries); returns how many went.
    pub(crate) fn accept_ghosts(&mut self, building: Pos, cells: &[Pos]) -> usize {
        if cells.is_empty() {
            return 0;
        }
        self.rt.damage.watch.retain(|e| !(e.building == building && cells.contains(&e.seen.pos)));
        self.damage.remove(|g| g.building == building && cells.contains(&g.pos)).len()
    }

    /// Whether a first Clear press on `building` still waits for its second.
    pub fn clear_armed(&self, building: Pos) -> bool {
        let now = self.rt.last_tick.unwrap_or(0);
        matches!(self.rt.damage.clear_armed, Some((b, t)) if b == building && now <= t + work_orders_ui::CONFIRM_TICKS)
    }

    /// The Clear button: the first press arms, a second within the confirm time clears.
    pub fn click_clear(&mut self, building: Pos) {
        if self.clear_armed(building) {
            self.rt.damage.clear_armed = None;
            self.forget_damage(Some(building));
        } else if self.damage.ghosts.iter().any(|g| g.building == building) {
            self.rt.damage.clear_armed = Some((building, self.rt.last_tick.unwrap_or(0)));
        }
    }

    /// Ghosts the cap dropped, by building: reported once until the book has room again.
    pub(crate) fn take_drop_report(&mut self) -> Option<Vec<(Pos, usize)>> {
        let dropped = std::mem::take(&mut self.rt.damage.dropped);
        if dropped.is_empty() {
            if self.damage.ghosts.len() < self.rt.damage.settings.cap {
                self.damage.full_warned = false;
            }
            return None;
        }
        if std::mem::replace(&mut self.damage.full_warned, true) {
            return None;
        }
        Some(dropped.into_iter().collect())
    }

    /// The building's display name for chat and UI (REPAIR-RP5).
    pub(crate) fn damaged_building_name(&self, building: Pos) -> super::Arg {
        match self.standing_orders().into_iter().find(|o| o.origin == building) {
            Some(o) => o.blueprint.name.replace('_', " ").into(),
            None if building == TERRAIN_KEY => crate::line!("message.foundry_settlements.damage_land", "Colony land").into(),
            None => crate::line!("block.foundry_settlements.town_hall", "Town Hall").into(),
        }
    }

    /// The watch, the cap's report, and the ghosts that are filled or whose building is coming down.
    pub(crate) fn damage_tick(&mut self, w: &dyn World, now: u64) {
        if !self.rt.damage.watch.is_empty() {
            self.watch_pass(w, now);
        }
        // REPAIR-RP5: notify members at most once per incident (600 ticks) per building.
        for building in std::mem::take(&mut self.rt.damage.notify) {
            let n = self.damage.ghosts.iter().filter(|g| g.building == building).count();
            if n == 0 || self.rt.damage.last_chat.get(&building).is_some_and(|&t| now >= t && now < t + CHAT_COOLDOWN) {
                continue;
            }
            self.rt.damage.last_chat.insert(building, now);
            let name = self.damaged_building_name(building);
            self.rt.jail.notes.push(crate::line!("message.foundry_settlements.building_damaged", "%s is damaged: %s blocks.", name, n));
        }
        self.repair_tick(now);
        // One-block terrain orders are no building: finished ones are not kept.
        self.orders.retain(|o| !(o.done && o.blueprint.name == TERRAIN));
        if let Some(report) = self.take_drop_report() {
            for (building, n) in report {
                log::warn!("foundry: {}: repair book full, dropped {n} of the oldest ghosts of the building at {building:?}", self.name);
            }
        }
        if self.damage.ghosts.is_empty() {
            return;
        }
        let removing: Vec<Pos> = self.orders.iter().filter(|o| !o.done && o.kind == Kind::Remove).map(|o| o.origin).collect();
        for origin in removing {
            self.clear_damage(Some(origin));
        }
        if self.rt.damage.last_filled.is_none_or(|t| now >= t + FILLED_EVERY || now < t) {
            self.rt.damage.last_filled = Some(now);
            for pos in self.damage.ghosts.iter().map(|g| g.pos).collect::<Vec<_>>() {
                self.fill_ghost(w, pos, false);
            }
        }
    }

    fn watch_pass(&mut self, w: &dyn World, now: u64) {
        let (mut popped, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.rt.damage.watch).into_iter().partition(|e| gone(w, e.seen.pos));
        self.rt.damage.watch = kept.into_iter().filter(|e| now < e.until).collect();
        popped.retain(|e| now <= e.until);
        while !popped.is_empty() {
            let first = popped.remove(0);
            let (building, cause) = (first.building, first.cause);
            let other = partner(first.seen.pos, &first.seen.block, &first.seen.props);
            let mut cells = vec![first.seen];
            if let Some(i) = popped.iter().position(|e| Some(e.seen.pos) == other && e.seen.block == cells[0].block) {
                cells.push(popped.remove(i).seen);
            }
            let taken: Vec<Pos> = cells.iter().map(|c| c.pos).collect();
            if self.record_damage(building, cells, cause, now) {
                self.watch_attached(w, &taken, cause);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/damage_tests.rs"]
mod tests;
