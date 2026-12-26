//! RM1: rooms. Enclosed spaces (walls + doors + roof) found by a bounded flood fill inside the camp's
//! buildings, their role from what stands in them, and the colony sim's room stats (wealth, beauty, space,
//! cleanliness, impressiveness). Pure logic over the [`Space`] block query, so the unit tests use a
//! mock world; nothing here is saved (rooms are recomputed after a load).
//!
//! How a scan works: the building's footprint box (plus one block around it, one above and below) is
//! the only place a fill may go. Air and furnishings are open, doors and everything else are the
//! boundary. A fill that leaves the box (no roof or an open wall), outgrows [`MAX_FLOOR`] floor cells
//! or [`MAX_VOLUME`] cells is "outdoors" and makes no room. Cells already seen are never visited
//! twice, so a scan costs at most the box volume in block queries (each block asked once).
//!
//! Rescans are lazy: [`RoomBook::touch`] marks the buildings around a changed block, a new or changed
//! building is marked by [`RoomBook::sync`], and [`RoomBook::update`] rescans a few marked buildings
//! per call after a quiet [`DEBOUNCE`]; every [`RESCAN_ALL`] ticks everything is marked once as a
//! safety net for changes no hook saw. Mood is not touched here (RM2). Beauty comes from `beauty.rs`,
//! wealth from `wealth.rs` (RM3-wiring), cleanliness from both.

use super::beauty::{self, Quality};
use super::materials::MaterialData;
use super::recreation::{CHAIR, Venue};
use super::{BlockView, Pos, World, manhattan};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Most floor cells a room may have; a bigger enclosure counts as outdoors.
pub const MAX_FLOOR: usize = 400;
/// Fewest floor cells a room has: a one-tile niche (a chimney, a closet) is no room.
pub const MIN_FLOOR: usize = 2;
/// Most cells (floor to ceiling) one fill may visit.
pub const MAX_VOLUME: usize = 1600;
/// Ticks a marked building waits after its last mark before it is rescanned.
pub const DEBOUNCE: u64 = 60;
/// Ticks between the safety rescans of every building.
pub const RESCAN_ALL: u64 = 12_000;
/// Block changes kept for settlements that have not read them yet (the oldest go first; [`RESCAN_ALL`]
/// covers what is lost).
pub const MAX_CHANGES: usize = 4096;

/// The blocks that changed lately, for any number of readers: each settlement keeps its own place in the
/// log, so one that reads first takes nothing from the others.
#[derive(Debug, Default)]
pub struct ChangeLog {
    /// How many changes went into the log before `kept`.
    gone: u64,
    kept: std::collections::VecDeque<Pos>,
}

impl ChangeLog {
    pub const fn new() -> Self {
        Self { gone: 0, kept: std::collections::VecDeque::new() }
    }

    pub fn push(&mut self, p: Pos) {
        if self.kept.len() == MAX_CHANGES {
            self.kept.pop_front();
            self.gone += 1;
        }
        self.kept.push_back(p);
    }

    /// What came in since `read`, and moves `read` to the end.
    pub fn since(&self, read: &mut u64) -> Vec<Pos> {
        let end = self.gone + self.kept.len() as u64;
        // A place past the end is from another run of the game.
        let from = if *read > end { 0 } else { read.saturating_sub(self.gone) as usize };
        *read = end;
        self.kept.iter().skip(from).copied().collect()
    }
}

/// Most pasted buildings remembered (oldest dropped).
pub const MAX_EXTRA: usize = 64;
/// Buildings rescanned per [`RoomBook::update`].
pub const PER_UPDATE: usize = 2;

/// The block query a scan needs.
pub trait Space {
    fn block(&self, p: Pos) -> BlockView;
    /// Craft quality of the work (a sculpture) standing at `p`, when the camp knows it.
    fn quality_at(&self, _p: Pos) -> Option<Quality> {
        None
    }
    /// The beauty of block `id` at `p`, with what it is made of.
    fn beauty_at(&self, p: Pos, id: &str) -> f32 {
        beauty::beauty_of(id, self.quality_at(p))
    }
}

/// A [`World`] as a [`Space`].
pub struct Of<'a>(pub &'a dyn World);

impl Space for Of<'_> {
    fn block(&self, p: Pos) -> BlockView {
        self.0.block(p)
    }

    fn beauty_at(&self, _p: Pos, id: &str) -> f32 {
        beauty::beauty_with(id, None, &self.0.material_data())
    }
}

/// A [`World`] plus the camp's sculptures, so a scan sees their craft quality.
pub struct WithArt<'a> {
    w: &'a dyn World,
    art: &'a super::sculpture::Studio,
    materials: Arc<MaterialData>,
}

impl<'a> WithArt<'a> {
    pub fn new(w: &'a dyn World, art: &'a super::sculpture::Studio) -> Self {
        Self { w, art, materials: w.material_data() }
    }
}

impl Space for WithArt<'_> {
    fn block(&self, p: Pos) -> BlockView {
        self.w.block(p)
    }

    fn quality_at(&self, p: Pos) -> Option<Quality> {
        use super::sculpture::Quality as Q;
        Some(match self.art.at(p)?.quality {
            Q::Awful => Quality::Awful,
            Q::Poor => Quality::Poor,
            Q::Normal => Quality::Normal,
            Q::Good => Quality::Good,
            Q::Excellent => Quality::Excellent,
            Q::Masterwork => Quality::Masterwork,
            Q::Legendary => Quality::Legendary,
        })
    }

    /// A recorded sculpture keeps the beauty it was carved with (size, material and quality).
    fn beauty_at(&self, p: Pos, id: &str) -> f32 {
        match self.art.at(p).filter(|s| super::sculpture::Size::of_block(id) == Some(s.size)) {
            Some(s) => s.beauty as f32,
            None => beauty::beauty_with(id, self.quality_at(p), &self.materials),
        }
    }
}

/// A chunk was not loaded: nothing may be decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unloaded;

/// What stands in a room, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Bed,
    Cot,
    Table,
    Chair,
    Rec,
    Cooking,
    Work,
    Shelf,
    /// Carpets, flowers, lanterns...: no collision, counted for beauty and wealth only.
    Decor,
    /// A sculpture: takes its tile, counted for beauty and wealth (with its quality).
    Art,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cls {
    Open,
    Furn(Item),
    Door,
    Wall,
}

fn short_id(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

/// What a block is to a scan.
pub(super) fn classify(id: &str) -> Cls {
    let id = super::blueprint::acts_as(id);
    if super::wealth::SCULPTURES.iter().any(|(k, _)| *k == id) {
        return Cls::Furn(Item::Art);
    }
    // Blood, vomit and dirt are decals: no collision, they don't wall a room. A corpse lies as low and is as
    // little a wall (B-corpses: ugly and dirty for the room, -50 and -3).
    if beauty::is_filth_block(id) || id == super::corpses::BLOCK {
        return Cls::Furn(Item::Decor);
    }
    // TS4: a placed body part is a thing on the floor, not a wall (a rotten one reads as the pseudo id).
    if super::part_spoil::is_part_block(id) {
        return Cls::Furn(Item::Decor);
    }
    let s = short_id(id);
    if id == super::prison::PRISONER_COT {
        return Cls::Furn(Item::Cot);
    }
    if Venue::of_block(id).is_some() {
        return Cls::Furn(Item::Rec);
    }
    if s.ends_with("_door") || s.ends_with("_fence_gate") {
        return Cls::Door;
    }
    if s.ends_with("_bed") || super::beds::definition(id).is_some() {
        return Cls::Furn(Item::Bed);
    }
    if id == super::furniture::DINING_TABLE {
        return Cls::Furn(Item::Table);
    }
    if id == CHAIR || s.ends_with("_stool") || s.ends_with("_chair") {
        return Cls::Furn(Item::Chair);
    }
    if matches!(s, "crafting_table" | "smithing_table" | "fletching_table" | "cartography_table" | "loom" | "anvil" | "chipped_anvil" | "damaged_anvil" | "grindstone" | "stonecutter" | "blast_furnace" | "furnace" | "brewing_stand" | "enchanting_table" | "lectern" | "sculptors_table" | "fabrication_bench") {
        return Cls::Furn(Item::Work);
    }
    if matches!(s, "smoker" | "campfire" | "soul_campfire") {
        return Cls::Furn(Item::Cooking);
    }
    if matches!(s, "chest" | "trapped_chest" | "barrel" | "bookshelf" | "chiseled_bookshelf" | "ender_chest") || s.ends_with("_shelf") {
        return Cls::Furn(Item::Shelf);
    }
    if matches!(s, "jukebox" | "note_block") {
        return Cls::Furn(Item::Rec);
    }
    if s.ends_with("_table") || s == "table" {
        return Cls::Furn(Item::Table);
    }
    const SOFT: [&str; 26] = [
        "carpet", "torch", "tulip", "orchid", "allium", "bluet", "dandelion", "poppy", "cornflower", "lily", "rose_bush", "peony", "lilac", "sunflower", "grass", "fern", "sapling", "vine", "ladder", "cobweb", "_sign", "banner", "button", "pressure_plate", "lantern", "candle",
    ];
    if SOFT.iter().any(|k| s.contains(k)) || s == "flower_pot" || s.starts_with("potted_") || s == "snow" || s == "lever" || s.ends_with("_head") || s.ends_with("_skull") || s == "redstone_wire" || s.ends_with("rail") {
        return Cls::Furn(Item::Decor);
    }
    Cls::Wall
}

/// Whether a furnishing takes up its tile (the colony sim: -0.9 space; chairs, stools and soft decor don't).
fn blocks_space(i: Item) -> bool {
    !matches!(i, Item::Chair | Item::Decor)
}

/// What a room is, by the colony sim's role scores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Bedroom,
    PrisonCell,
    Dining,
    Rec,
    Hospital,
    Barracks,
    PrisonBarracks,
    Workshop,
    Kitchen,
    Storeroom,
    Room,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Bedroom => "bedroom",
            Role::PrisonCell => "prison cell",
            Role::Dining => "dining room",
            Role::Rec => "rec room",
            Role::Hospital => "hospital",
            Role::Barracks => "barracks",
            Role::PrisonBarracks => "prison barracks",
            Role::Workshop => "workshop",
            Role::Kitchen => "kitchen",
            Role::Storeroom => "storeroom",
            Role::Room => "room",
        }
    }
}

/// What the building a scan runs in is (its beds are medical or prisoners' there).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub hospital: bool,
    pub prison: bool,
}

/// The five stats of a room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub wealth: f32,
    pub beauty: f32,
    pub space: f32,
    pub cleanliness: f32,
    pub impressiveness: f32,
}

/// The colony sim's impressiveness from the four stats (wiki "Rooms").
pub fn impressiveness(wealth: f32, beauty: f32, space: f32, cleanliness: f32) -> f32 {
    fn curve(b: f32) -> f32 {
        if b >= 1.0 {
            1.0 + b.ln()
        } else if b <= -1.0 {
            -(1.0 + (-b).ln())
        } else {
            b
        }
    }
    let (w, b, s, c) = (curve(wealth / 1500.0), curve(beauty / 3.0), curve(space / 125.0), curve(1.0 + cleanliness / 2.5));
    let i = 65.0 * (w + b + s + c) / 4.0 + 35.0 * w.min(b).min(s).min(c);
    let cap = 500.0 * s;
    if i > cap { 0.25 * i + 0.75 * cap } else { i }
}

/// The colony sim's name for an impressiveness (floored to a whole number first).
pub fn impressiveness_name(i: f32) -> &'static str {
    match i.floor() as i32 {
        i32::MIN..=19 => "awful",
        20..=29 => "dull",
        30..=39 => "mediocre",
        40..=49 => "decent",
        50..=64 => "slightly impressive",
        65..=84 => "somewhat impressive",
        85..=119 => "very impressive",
        120..=169 => "extremely impressive",
        170..=239 => "unbelievably impressive",
        _ => "wondrously impressive",
    }
}

/// One enclosed room.
#[derive(Clone, Debug)]
pub struct Room {
    /// The camp building (build order id) it lies in.
    pub building: u32,
    pub role: Role,
    /// Every open cell: floor to ceiling.
    pub cells: std::sync::Arc<HashSet<Pos>>,
    /// Floor cells: its area.
    pub floor: u32,
    /// Door blocks on its boundary.
    pub doors: Vec<Pos>,
    pub beds: Vec<Pos>,
    pub cots: Vec<Pos>,
    pub tables: Vec<Pos>,
    pub chairs: Vec<Pos>,
    pub rec: Vec<Pos>,
    pub cooking: Vec<Pos>,
    pub work: Vec<Pos>,
    pub shelves: Vec<Pos>,
    /// Filth on its floor (blood, vomit, dirt, cobwebs): what the cleaners still have to clear.
    pub filth: u32,
    pub stats: Stats,
    /// Whether its beds are a hospital's / a prison's.
    pub hint: Hint,
    /// Lowest corner of its cells.
    pub min: Pos,
    pub max: Pos,
    /// TS1: the room's temperature (None until its first thermal pass) and how it exchanges heat.
    pub t_c: Option<f32>,
    pub thermal: super::temperature::Thermal,
}

impl Room {
    pub fn contains(&self, p: Pos) -> bool {
        self.cells.contains(&p)
    }

    /// Number of beds (a bed is two blocks; cots may be 1x2 pairs or legacy 1x1 blocks).
    pub fn bed_count(&self) -> usize {
        self.beds.len().div_ceil(2) + count_cots(&self.cots)
    }

    /// Whether `bed` (either half) is one of its beds.
    pub fn has_bed(&self, bed: Pos) -> bool {
        self.beds.iter().chain(&self.cots).any(|b| manhattan(*b, bed) <= 1)
    }

    pub fn centre(&self) -> Pos {
        [(self.min[0] + self.max[0]) / 2, (self.min[1] + self.max[1]) / 2, (self.min[2] + self.max[2]) / 2]
    }
}

fn count_cots(cots: &[Pos]) -> usize {
    let mut used = vec![false; cots.len()];
    let mut n = 0;
    for i in 0..cots.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        if let Some(j) = (i + 1..cots.len()).find(|&j| !used[j] && manhattan(cots[i], cots[j]) == 1) {
            used[j] = true;
        }
        n += 1;
    }
    n
}

fn role_of(r: &Room) -> Role {
    let beds = r.beds.len().div_ceil(2);
    let cots = count_cots(&r.cots);
    let h = r.hint;
    // (role, score) in the wiki table's order: the earlier role wins a tie.
    let mut scores: Vec<(Role, f64)> = Vec::new();
    scores.push((Role::Bedroom, if beds == 1 && cots == 0 && !h.hospital && !h.prison { 100_000.0 } else { 0.0 }));
    let prisoner_beds = cots + if h.prison { beds } else { 0 };
    scores.push((Role::PrisonCell, if prisoner_beds == 1 && (beds == 0 || h.prison) { 170_000.0 } else { 0.0 }));
    // A table with no chair within 2 cells is worth half (the colony sim: tables need chairs).
    let dining: f64 = r.tables.iter().map(|t| if r.chairs.iter().any(|c| manhattan(*c, *t) <= 2) { 12.0 } else { 6.0 }).sum();
    scores.push((Role::Dining, dining));
    scores.push((Role::Rec, 7.0 * r.rec.len() as f64));
    scores.push((Role::Hospital, if h.hospital && beds >= 1 && cots == 0 { 100_000.0 } else { 0.0 }));
    scores.push((Role::Barracks, if !h.prison && !h.hospital && cots == 0 && beds >= 2 { 100_100.0 * beds as f64 } else { 0.0 }));
    scores.push((Role::PrisonBarracks, if prisoner_beds >= 2 { 100_100.0 * prisoner_beds as f64 } else { 0.0 }));
    scores.push((Role::Workshop, 27.0 * r.work.len() as f64));
    scores.push((Role::Kitchen, 28.0 * r.cooking.len() as f64));
    scores.push((Role::Storeroom, r.shelves.len() as f64));
    scores.push((Role::Room, 0.99));
    let mut best = scores[0];
    for s in &scores[1..] {
        if s.1 > best.1 {
            best = *s;
        }
    }
    best.0
}

/// What a scan cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Distinct blocks asked of the world.
    pub queries: u32,
    /// Open cells visited by fills.
    pub cells: u32,
}

/// A scan's result.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub rooms: Vec<Room>,
    pub cost: Cost,
}

struct Cache<'a> {
    sp: &'a dyn Space,
    seen: HashMap<Pos, (Cls, Option<String>)>,
    queries: u32,
}

impl Cache<'_> {
    /// What was already asked about `p`, without a new query.
    fn peek(&self, p: Pos) -> Option<(Cls, Option<&str>)> {
        self.seen.get(&p).map(|(c, id)| (*c, id.as_deref()))
    }

    fn get(&mut self, p: Pos) -> Result<(Cls, Option<&str>), Unloaded> {
        if !self.seen.contains_key(&p) {
            self.queries += 1;
            let entry = match self.sp.block(p) {
                BlockView::Unloaded => return Err(Unloaded),
                BlockView::Air => (Cls::Open, None),
                BlockView::Block { id, .. } => (classify(&id), Some(id)),
            };
            self.seen.insert(p, entry);
        }
        let (c, id) = &self.seen[&p];
        Ok((*c, id.as_deref()))
    }
}

/// Finds the rooms inside `bounds` (a building's footprint corners).
pub fn scan(sp: &dyn Space, bounds: (Pos, Pos), hint: Hint, building: u32) -> Result<Scan, Unloaded> {
    let (lo, hi) = bounds;
    let box_lo = [lo[0] - 1, lo[1] - 1, lo[2] - 1];
    let box_hi = [hi[0] + 1, hi[1] + 1, hi[2] + 1];
    let inside = |p: Pos| (0..3).all(|k| box_lo[k] <= p[k] && p[k] <= box_hi[k]);
    let mut cache = Cache { sp, seen: HashMap::new(), queries: 0 };
    let mut done: HashSet<Pos> = HashSet::new();
    let mut rooms = Vec::new();
    let mut visited = 0u32;
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let seed = [x, y, z];
                if done.contains(&seed) {
                    continue;
                }
                let (c, _) = cache.get(seed)?;
                if !matches!(c, Cls::Open | Cls::Furn(_)) {
                    continue;
                }
                // A seed stands on something solid (walls and furniture-free air above a floor).
                if cache.get([x, y - 1, z])?.0 != Cls::Wall {
                    continue;
                }
                let mut cells: HashSet<Pos> = HashSet::new();
                let mut stack = vec![seed];
                cells.insert(seed);
                let mut leak = false;
                let mut doors: BTreeSet<Pos> = BTreeSet::new();
                let mut boundary: BTreeSet<Pos> = BTreeSet::new();
                let mut floor = 0usize;
                while let Some(p) = stack.pop() {
                    if cache.get([p[0], p[1] - 1, p[2]])?.0 == Cls::Wall {
                        floor += 1;
                    }
                    if floor > MAX_FLOOR || cells.len() > MAX_VOLUME {
                        leak = true;
                        break;
                    }
                    for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                        let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                        if cells.contains(&q) {
                            continue;
                        }
                        if !inside(q) {
                            leak = true;
                            continue;
                        }
                        match cache.get(q)?.0 {
                            Cls::Open | Cls::Furn(_) => {
                                cells.insert(q);
                                stack.push(q);
                            }
                            Cls::Door => {
                                doors.insert(q);
                            }
                            Cls::Wall => {
                                boundary.insert(q);
                            }
                        }
                    }
                }
                visited += cells.len() as u32;
                done.extend(cells.iter().copied());
                if leak || floor < MIN_FLOOR {
                    continue;
                }
                rooms.push(build(&mut cache, cells, doors, boundary, floor as u32, hint, building)?);
            }
        }
    }
    Ok(Scan { rooms, cost: Cost { queries: cache.queries, cells: visited } })
}

fn build(cache: &mut Cache<'_>, cells: HashSet<Pos>, doors: BTreeSet<Pos>, boundary: BTreeSet<Pos>, floor: u32, hint: Hint, building: u32) -> Result<Room, Unloaded> {
    let mut sorted: Vec<Pos> = cells.iter().copied().collect();
    sorted.sort_unstable();
    let mut room = Room {
        building,
        role: Role::Room,
        cells: Default::default(),
        floor,
        doors: doors.into_iter().collect(),
        beds: vec![],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Stats::default(),
        hint,
        min: sorted[0],
        max: sorted[0],
        t_c: None,
        thermal: Default::default(),
    };
    let (mut wealth, mut beauty_sum, mut clean_sum, mut blocked) = (0.0f32, 0.0f32, 0.0f32, 0u32);
    let (mut hospital_bed_cells, mut other_bed_cells) = (0u32, 0u32);
    let sp = cache.sp;
    for &p in &sorted {
        for k in 0..3 {
            room.min[k] = room.min[k].min(p[k]);
            room.max[k] = room.max[k].max(p[k]);
        }
        let (cls, id) = cache.get(p)?;
        let id = id.map(str::to_owned);
        if let (Cls::Furn(item), Some(id)) = (cls, id.as_deref()) {
            // Everything in a cell adds up (the colony sim); a sculpture carries its craft quality.
            let q = sp.quality_at(p);
            wealth += super::wealth::value(id, q);
            beauty_sum += sp.beauty_at(p, id);
            clean_sum += beauty::cleanliness_of(id);
            // The cleaners' count: a corpse is not scrubbed away (the haulers carry it out).
            if beauty::is_filth(id) && id != super::corpses::BLOCK {
                room.filth += 1;
            }
            if item == Item::Bed {
                *if id == super::beds::HOSPITAL_BED { &mut hospital_bed_cells } else { &mut other_bed_cells } += 1;
            }
            let list = match item {
                Item::Bed => Some(&mut room.beds),
                Item::Cot => Some(&mut room.cots),
                Item::Table => Some(&mut room.tables),
                Item::Chair => Some(&mut room.chairs),
                Item::Rec => Some(&mut room.rec),
                Item::Cooking => Some(&mut room.cooking),
                Item::Work => Some(&mut room.work),
                Item::Shelf => Some(&mut room.shelves),
                Item::Decor | Item::Art => None,
            };
            if let Some(l) = list {
                l.push(p);
            }
            if blocks_space(item) {
                blocked += 1;
            }
        }
        let below = [p[0], p[1] - 1, p[2]];
        let (bc, bid) = cache.get(below)?;
        if bc == Cls::Wall {
            if let Some(b) = bid {
                wealth += super::wealth::value(b, None);
                beauty_sum += sp.beauty_at(below, b);
                clean_sum += beauty::floor_cleanliness(b);
            }
        }
    }
    // A floor block is already counted under its cell above: not again as a wall.
    let floors: HashSet<Pos> = cells.iter().map(|p| [p[0], p[1] - 1, p[2]]).collect();
    for &b in boundary.iter().filter(|b| !floors.contains(*b)) {
        if let (_, Some(id)) = cache.get(b)? {
            wealth += super::wealth::value(id, sp.quality_at(b));
            beauty_sum += sp.beauty_at(b, id);
        }
    }
    // Doors count to wealth and beauty too.
    for &d in &room.doors {
        if let (_, Some(id)) = cache.get(d)? {
            wealth += super::wealth::value(id, None);
        }
    }
    // RM1-dining: stairs beside a table are chairs (no new cells, no space cost, no new queries).
    let mut stairs: Vec<Pos> = Vec::new();
    for &b in &boundary {
        let Some((_, Some(id))) = cache.peek(b) else { continue };
        if !super::furniture::is_stairs(id) {
            continue;
        }
        let touches = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| cells.contains(&[b[0] + d[0], b[1], b[2] + d[1]]));
        let free_above = matches!(cache.peek([b[0], b[1] + 1, b[2]]), Some((Cls::Open | Cls::Furn(Item::Decor), _)));
        if touches && free_above {
            stairs.push(b);
        }
    }
    if !stairs.is_empty() {
        let mut tables = room.tables.clone();
        tables.extend(room.rec.iter().copied().filter(|r| matches!(cache.peek(*r), Some((_, Some(id))) if short_id(id).ends_with("_table"))));
        super::furniture::seats_for(&tables, &stairs, &mut room.chairs);
    }
    let size = floor as f32;
    let weighted = beauty_weight(floor);
    let space = (1.4 * size - 0.9 * blocked as f32).max(0.0);
    let cleanliness = clean_sum / size.max(1.0);
    let beauty_room = beauty_sum / weighted;
    room.stats = Stats { wealth, beauty: beauty_room, space, cleanliness, impressiveness: impressiveness(wealth, beauty_room, space, cleanliness) };
    room.thermal = super::temperature::collect(&cells, &room.doors, &mut |p| cache.get(p).map(|(c, id)| super::temperature::Probe { solid: c == Cls::Wall, id: id.map(str::to_owned) }).map_err(|_| ())).map_err(|_| Unloaded)?;
    room.cells = cells.into();
    room.hint.hospital |= hospital_bed_cells > 0 && other_bed_cells == 0 && !room.hint.prison;
    room.role = role_of(&room);
    Ok(room)
}

/// The cells a room's beauty is averaged over (a small room counts as bigger).
fn beauty_weight(floor: u32) -> f32 {
    let size = floor as f32;
    if size > 40.0 { size } else { 20.0 + size / 2.0 }
}

/// The box a pasted blueprint (parts at `offsets`, turned `rot` quarters) fills.
pub fn pasted_bounds(offsets: &[Pos], origin: Pos, rot: u8) -> (Pos, Pos) {
    let mut lo = origin;
    let mut hi = origin;
    for &o in offsets {
        let r = super::blueprint::rotate(o, rot);
        for k in 0..3 {
            lo[k] = lo[k].min(origin[k] + r[k]);
            hi[k] = hi[k].max(origin[k] + r[k]);
        }
    }
    (lo, hi)
}

/// A camp building a scan covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Building {
    pub id: u32,
    pub bounds: (Pos, Pos),
    pub hint: Hint,
}

/// Every room of a camp, kept up to date lazily.
#[derive(Clone, Debug, Default)]
pub struct RoomBook {
    pub rooms: Vec<Room>,
    known: BTreeMap<u32, Building>,
    /// Marked buildings and the tick of their last mark.
    pending: BTreeMap<u32, u64>,
    pub costs: BTreeMap<u32, Cost>,
    last_all: Option<u64>,
    /// Buildings the camp has no order for (a `foundry debug paste`): scanned like the camp's own.
    pub extra: Vec<Building>,
    /// The screen a room's Back button returns to (set when a room is opened from another screen).
    pub back: Option<super::screens::Screen>,
    /// Scans run so far (tests and `/foundry rooms`).
    pub scans: u32,
}

impl RoomBook {
    /// Learns the camp's buildings: a new or changed one is marked, a gone one drops its rooms.
    pub fn sync(&mut self, buildings: &[Building], now: u64) {
        let ids: BTreeSet<u32> = buildings.iter().map(|b| b.id).collect();
        self.known.retain(|id, _| ids.contains(id));
        self.pending.retain(|id, _| ids.contains(id));
        self.costs.retain(|id, _| ids.contains(id));
        self.rooms.retain(|r| ids.contains(&r.building));
        for b in buildings {
            if self.known.get(&b.id) != Some(b) {
                self.known.insert(b.id, *b);
                self.pending.entry(b.id).or_insert(now.saturating_sub(DEBOUNCE));
            }
        }
        if self.last_all.is_none_or(|t| now >= t + RESCAN_ALL || now < t) {
            if self.last_all.is_some() {
                for id in self.known.keys() {
                    self.pending.entry(*id).or_insert(now.saturating_sub(DEBOUNCE));
                }
            }
            self.last_all = Some(now);
        }
    }

    /// A block changed at `p`: the buildings whose footprint (plus one block) holds it are marked.
    pub fn touch(&mut self, p: Pos, now: u64) {
        for (id, b) in &self.known {
            let (lo, hi) = b.bounds;
            if (0..3).all(|k| lo[k] - 1 <= p[k] && p[k] <= hi[k] + 1) {
                self.pending.insert(*id, now);
            }
        }
    }

    /// Marks every building for a rescan now.
    pub fn mark_all(&mut self, now: u64) {
        for id in self.known.keys() {
            self.pending.insert(*id, now.saturating_sub(DEBOUNCE));
        }
    }

    /// Scanned at least once with nothing waiting.
    pub fn settled(&self) -> bool {
        self.last_all.is_some() && self.pending.is_empty()
    }

    /// Buildings waiting for a rescan.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Rescans up to `budget` marked buildings that have been quiet for [`DEBOUNCE`] ticks. A building
    /// with an unloaded chunk keeps its old rooms and is tried again later.
    pub fn update(&mut self, sp: &dyn Space, now: u64, budget: usize) -> usize {
        let due: Vec<u32> = self.pending.iter().filter(|(_, t)| now >= **t + DEBOUNCE || now < **t).map(|(id, _)| *id).take(budget).collect();
        let mut n = 0;
        for id in due {
            let Some(b) = self.known.get(&id).copied() else {
                self.pending.remove(&id);
                continue;
            };
            match scan(sp, b.bounds, b.hint, id) {
                Ok(mut s) => {
                    // TS1: a rescanned room keeps its temperature.
                    for nr in &mut s.rooms {
                        if let Some(old) = self.rooms.iter().find(|o| o.building == id && o.t_c.is_some() && nr.cells.iter().any(|c| o.cells.contains(c))) {
                            nr.t_c = old.t_c;
                            nr.thermal.last = old.thermal.last;
                        }
                    }
                    self.rooms.retain(|r| r.building != id);
                    self.rooms.extend(s.rooms);
                    self.costs.insert(id, s.cost);
                    self.pending.remove(&id);
                    self.scans += 1;
                    n += 1;
                }
                Err(Unloaded) => {
                    self.pending.insert(id, now);
                }
            }
        }
        n
    }

    /// FILTH-FL3: the filth in the cell `p` changed from `old` to `new` (block ids; None: nothing there).
    /// The room holding it is brought up to date at once, to what the next scan will find. Filth is worth
    /// nothing and takes no space, so only cleanliness, beauty, impressiveness and the count move.
    pub fn adjust(&mut self, p: Pos, old: Option<&str>, new: Option<&str>) {
        let Some(r) = self.rooms.iter_mut().find(|r| r.contains(p)) else { return };
        let clean = |id: Option<&str>| id.map_or(0.0, beauty::cleanliness_of);
        let look = |id: Option<&str>| id.map_or(0.0, |id| beauty::beauty_of(id, None));
        let counts = |id: Option<&str>| u32::from(id.is_some_and(beauty::is_filth));
        r.stats.cleanliness += (clean(new) - clean(old)) / (r.floor as f32).max(1.0);
        r.stats.beauty += (look(new) - look(old)) / beauty_weight(r.floor);
        r.stats.impressiveness = impressiveness(r.stats.wealth, r.stats.beauty, r.stats.space, r.stats.cleanliness);
        r.filth = (r.filth + counts(new)).saturating_sub(counts(old));
    }

    /// The room whose cells hold `p`.
    pub fn room_at(&self, p: Pos) -> Option<&Room> {
        self.rooms.iter().find(|r| r.contains(p))
    }

    /// The bedroom-like room (bedroom, barracks, cell, hospital) a bed (either half) lies in.
    pub fn sleeping_room(&self, bed: Pos) -> Option<&Room> {
        self.rooms.iter().find(|r| matches!(r.role, Role::Bedroom | Role::Barracks | Role::PrisonCell | Role::PrisonBarracks | Role::Hospital) && r.has_bed(bed))
    }

    /// The nearest room of `role` to `from`.
    pub fn nearest(&self, role: Role, from: Pos) -> Option<&Room> {
        self.rooms.iter().filter(|r| r.role == role).min_by_key(|r| (manhattan(r.centre(), from), r.building))
    }
}

impl super::camp::Camp {
    /// The camp's buildings as rooms see them: every finished order that is a building level.
    fn room_buildings(&self) -> Vec<Building> {
        self.orders
            .iter()
            .filter(|o| o.done && !o.blueprint.parts.is_empty())
            .filter_map(|o| {
                let id = o.blueprint.building_id()?;
                let b = o.bounds();
                // A plot bigger than a building is no building (a pasted district): skip.
                let vol: i64 = (0..3).map(|k| (b.1[k] - b.0[k] + 1) as i64).product();
                if vol > 24_000 {
                    return None;
                }
                let work = super::building::work_of(&id);
                Some(Building { id: o.id, bounds: b, hint: Hint { hospital: work == Some(super::Work::Doctor), prison: work == Some(super::Work::Warden) } })
            })
            .chain(self.rt.rooms.extra.iter().copied())
            .collect()
    }

    /// A building appeared with no build order (a test paste): rooms scan it like the camp's own, and
    /// the next `update_rooms` does so (a paste raises no block-change event). Returns whether it is new.
    pub fn note_pasted(&mut self, bounds: (Pos, Pos), now: u64) -> bool {
        let extra = &mut self.rt.rooms.extra;
        if extra.iter().any(|b| b.bounds == bounds) {
            self.rt.rooms.mark_all(now);
            return false;
        }
        if extra.len() >= MAX_EXTRA {
            extra.remove(0);
        }
        // Ids count down from the top so they never meet an order's id.
        let id = u32::MAX - extra.iter().map(|b| u32::MAX - b.id + 1).max().unwrap_or(0);
        extra.push(Building { id, bounds, hint: Hint::default() });
        self.rt.rooms.mark_all(now);
        true
    }

    /// Keeps the rooms current: syncs the buildings, takes the blocks the game reported changed, and
    /// rescans a few marked buildings. Cheap when nothing changed.
    pub fn update_rooms(&mut self, w: &dyn World) {
        let now = w.time();
        let buildings = self.room_buildings();
        self.rt.rooms.sync(&buildings, now);
        for p in w.block_changes(&mut self.rt.changes_read) {
            self.rt.reach.touch(p);
            self.rt.rooms.touch(p, now);
            if self.rt.roof_dirty.len() < 256 {
                self.rt.roof_dirty.push(p);
            }
        }
        self.rt.rooms.update(&WithArt::new(w, &self.studio), now, PER_UPDATE);
        self.update_thermal(w);
    }

    /// Rescans every building now (`/foundry rooms`).
    pub fn rescan_rooms(&mut self, w: &dyn World) {
        let now = w.time();
        let buildings = self.room_buildings();
        self.rt.rooms.sync(&buildings, now);
        self.rt.rooms.mark_all(now);
        while self.rt.rooms.update(&WithArt::new(w, &self.studio), now, 16) > 0 {}
    }

    /// The room the colonist sleeps in.
    pub fn bedroom_of(&self, c: super::ColonistId) -> Option<&Room> {
        let bed = self.colonists.iter().find(|x| x.id == c)?.bed?;
        self.rt.rooms.sleeping_room(bed)
    }

    /// Where the colonist eats: the dining room nearest its bed (or the camp's centre).
    pub fn dining_room_of(&self, c: super::ColonistId) -> Option<&Room> {
        let from = self.colonists.iter().find(|x| x.id == c)?.bed.unwrap_or(self.center);
        self.rt.rooms.nearest(Role::Dining, from)
    }

    /// Where the colonist relaxes: the rec room nearest its bed (or the camp's centre).
    pub fn rec_room_of(&self, c: super::ColonistId) -> Option<&Room> {
        let from = self.colonists.iter().find(|x| x.id == c)?.bed.unwrap_or(self.center);
        self.rt.rooms.nearest(Role::Rec, from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mock world of explicit blocks; everything else below y=64 is stone, above is air.
    #[derive(Default)]
    struct Grid {
        blocks: HashMap<Pos, String>,
        unloaded: HashSet<Pos>,
        asked: std::cell::Cell<u32>,
    }

    impl Space for Grid {
        fn block(&self, p: Pos) -> BlockView {
            self.asked.set(self.asked.get() + 1);
            if self.unloaded.contains(&p) {
                return BlockView::Unloaded;
            }
            match self.blocks.get(&p) {
                Some(id) => BlockView::Block { id: id.clone(), mature: false },
                None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".into(), mature: false },
                None => BlockView::Air,
            }
        }
    }

    impl Grid {
        fn set(&mut self, p: Pos, id: &str) {
            self.blocks.insert(p, id.to_owned());
        }
        /// A walled box with a roof: floor y=63 (stone), inside x/z 0..w-1 at y 64..64+h-1, walls at -1 and w.
        fn hut(&mut self, w: i32, d: i32, h: i32, roof: bool) -> (Pos, Pos) {
            for x in -1..=w {
                for z in -1..=d {
                    for y in 64..64 + h {
                        let edge = x == -1 || x == w || z == -1 || z == d;
                        if edge {
                            self.set([x, y, z], "minecraft:oak_planks");
                        }
                    }
                    if roof {
                        self.set([x, 64 + h, z], "minecraft:oak_planks");
                    }
                }
            }
            ([-1, 64, -1], [w, 64 + h, d])
        }
    }

    fn one(g: &Grid, b: (Pos, Pos)) -> Vec<Room> {
        scan(g, b, Hint::default(), 1).unwrap().rooms
    }

    #[test]
    fn an_enclosed_hut_is_one_room() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let rooms = one(&g, b);
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].floor, 25);
        assert_eq!(rooms[0].cells.len(), 75);
        assert_eq!(rooms[0].role, Role::Room);
    }

    #[test]
    fn a_roofless_hut_is_outdoors() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, false);
        assert!(one(&g, b).is_empty());
    }

    #[test]
    fn a_hole_in_the_wall_is_outdoors_but_a_door_is_not() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        // A doorway left open: air in the wall.
        g.blocks.remove(&[-1, 64, 2]);
        g.blocks.remove(&[-1, 65, 2]);
        assert!(one(&g, b).is_empty(), "an open doorway leaks");
        g.set([-1, 64, 2], "minecraft:oak_door");
        g.set([-1, 65, 2], "minecraft:oak_door");
        let rooms = one(&g, b);
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].doors.len(), 2, "both halves of the door");
    }

    #[test]
    fn doors_split_rooms() {
        let mut g = Grid::default();
        let b = g.hut(10, 5, 3, true);
        // An inner wall at x=4 with a door at z=2.
        for z in 0..5 {
            for y in 64..67 {
                g.set([4, y, z], "minecraft:oak_planks");
            }
        }
        g.set([4, 64, 2], "minecraft:oak_door");
        g.set([4, 65, 2], "minecraft:oak_door");
        let rooms = one(&g, b);
        assert_eq!(rooms.len(), 2);
        let mut floors: Vec<u32> = rooms.iter().map(|r| r.floor).collect();
        floors.sort();
        assert_eq!(floors, [20, 25]);
        assert!(rooms.iter().all(|r| !r.doors.is_empty()));
    }

    #[test]
    fn furniture_does_not_wall_a_room_and_decides_the_role() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "minecraft:red_bed");
        g.set([1, 64, 2], "minecraft:red_bed");
        let r = &one(&g, b)[0];
        assert_eq!(r.role, Role::Bedroom);
        assert_eq!(r.bed_count(), 1);
        assert!(r.has_bed([1, 64, 2]));
        // A second bed makes barracks.
        g.set([3, 64, 1], "minecraft:red_bed");
        g.set([3, 64, 2], "minecraft:red_bed");
        assert_eq!(one(&g, b)[0].role, Role::Barracks);
    }

    #[test]
    fn roles_follow_references_scores() {
        let mut g = Grid::default();
        let b = g.hut(6, 6, 3, true);
        g.set([1, 64, 1], "foundry_settlements:dining_table");
        g.set([2, 64, 1], "foundry_settlements:chair");
        assert_eq!(one(&g, b)[0].role, Role::Dining);
        // Two games outscore one table (7 x 2 = 14 > 12).
        g.set([3, 64, 3], "foundry_settlements:chess_table");
        g.set([4, 64, 3], "foundry_settlements:poker_table");
        assert_eq!(one(&g, b)[0].role, Role::Rec);
        // Stoves: 28 each beat them.
        g.set([1, 64, 4], "minecraft:smoker");
        g.set([2, 64, 4], "minecraft:smoker");
        assert_eq!(one(&g, b)[0].role, Role::Kitchen);
        // Workshop.
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "minecraft:crafting_table");
        assert_eq!(one(&g, b)[0].role, Role::Workshop);
        // Storeroom.
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "minecraft:chest");
        g.set([2, 64, 1], "minecraft:barrel");
        assert_eq!(one(&g, b)[0].role, Role::Storeroom);
    }

    #[test]
    fn a_hospital_and_a_prison_use_their_beds_as_medical_and_prisoner_beds() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "minecraft:white_bed");
        g.set([1, 64, 2], "minecraft:white_bed");
        let hospital = scan(&g, b, Hint { hospital: true, prison: false }, 1).unwrap().rooms;
        assert_eq!(hospital[0].role, Role::Hospital);
        let prison = scan(&g, b, Hint { hospital: false, prison: true }, 1).unwrap().rooms;
        assert_eq!(prison[0].role, Role::PrisonCell);
        // A cot is a cell outside the prison hint too; two cots are a prison barracks (legacy 1x1).
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "foundry_settlements:prisoner_cot");
        assert_eq!(one(&g, b)[0].role, Role::PrisonCell);
        g.set([3, 64, 1], "foundry_settlements:prisoner_cot");
        assert_eq!(one(&g, b)[0].role, Role::PrisonBarracks);
        // 1x2 cots (adjacent head + foot) count as one cot each.
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "foundry_settlements:prisoner_cot");
        g.set([1, 64, 2], "foundry_settlements:prisoner_cot");
        assert_eq!(one(&g, b)[0].role, Role::PrisonCell);
        assert_eq!(one(&g, b)[0].bed_count(), 1);
        g.set([3, 64, 1], "foundry_settlements:prisoner_cot");
        g.set([3, 64, 2], "foundry_settlements:prisoner_cot");
        assert_eq!(one(&g, b)[0].role, Role::PrisonBarracks);
        assert_eq!(one(&g, b)[0].bed_count(), 2);
    }

    #[test]
    fn impressiveness_follows_the_wiki_formula() {
        // Neutral reference: wealth 1500, beauty 3, space 125, cleanliness 0 -> b = 1, 1, 1, 1: each m = 1.
        let i = impressiveness(1500.0, 3.0, 125.0, 0.0);
        assert!((i - (65.0 + 35.0)).abs() < 1e-3, "{i}");
        // Same stats with beauty 0: m = (1, 0, 1, 1): 65 * 3 / 4 + 35 * 0 = 48.75.
        let i = impressiveness(1500.0, 0.0, 125.0, 0.0);
        assert!((i - 48.75).abs() < 1e-3, "{i}");
        // The log curve: wealth 1500 * e -> m = 2.
        let i = impressiveness(1500.0 * std::f32::consts::E, 3.0, 125.0, 0.0);
        assert!((i - (65.0 * 5.0 / 4.0 + 35.0)).abs() < 1e-2, "{i}");
        // Negative beauty: -6 / 3 = -2 -> m = -(1 + ln 2).
        let m = -(1.0 + 2.0f32.ln());
        let i = impressiveness(1500.0, -6.0, 125.0, 0.0);
        assert!((i - (65.0 * (3.0 + m) / 4.0 + 35.0 * m)).abs() < 1e-3, "{i}");
        // The space soft-cap: tiny space (1 -> b 0.008) caps everything high.
        let uncapped = 65.0 * (1.0 + 1.0 + 0.008 + 1.0) / 4.0 + 35.0 * 0.008;
        let i = impressiveness(1500.0, 3.0, 1.0, 0.0);
        assert!(i <= uncapped + 1e-3);
        let cap = 500.0 * 0.008;
        assert!(i >= cap - 1e-3 && i < uncapped + 1e-3, "{i}");
        for (v, name) in [(19.9, "awful"), (20.0, "dull"), (39.9, "mediocre"), (40.0, "decent"), (64.9, "slightly impressive"), (84.0, "somewhat impressive"), (119.9, "very impressive"), (169.0, "extremely impressive"), (239.0, "unbelievably impressive"), (240.0, "wondrously impressive")] {
            assert_eq!(impressiveness_name(v), name);
        }
    }

    #[test]
    fn space_is_1_4_per_tile_less_0_9_per_blocking_object() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let r = &one(&g, b)[0];
        assert!((r.stats.space - 35.0).abs() < 1e-3, "{}", r.stats.space);
        // A chest takes a tile; a chair and a carpet don't.
        g.set([1, 64, 1], "minecraft:chest");
        g.set([2, 64, 1], "foundry_settlements:chair");
        g.set([3, 64, 1], "minecraft:red_carpet");
        let r = &one(&g, b)[0];
        assert!((r.stats.space - 34.1).abs() < 1e-3, "{}", r.stats.space);
        // Carpet and a flower raise beauty; cobweb lowers it.
        let rich = r.stats.beauty;
        g.set([4, 64, 1], "minecraft:cobweb");
        assert!(one(&g, b)[0].stats.beauty < rich);
    }

    #[test]
    fn cleanliness_is_the_average_floor_value() {
        let mut g = Grid::default();
        let b = g.hut(4, 5, 3, true);
        g.set([0, 63, 0], "minecraft:dirt");
        let r = &one(&g, b)[0];
        assert!((r.stats.cleanliness - (-1.0 / 20.0)).abs() < 1e-4, "{}", r.stats.cleanliness);
    }

    #[test]
    fn a_big_enclosure_is_outdoors_by_the_size_cap() {
        let mut g = Grid::default();
        // 21 x 21 = 441 floor cells > 400.
        let b = g.hut(21, 21, 3, true);
        assert!(one(&g, b).is_empty());
        // 20 x 20 = 400 is allowed.
        let mut g = Grid::default();
        let b = g.hut(20, 20, 3, true);
        assert_eq!(one(&g, b).len(), 1);
    }

    #[test]
    fn an_unloaded_chunk_decides_nothing() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.unloaded.insert([2, 64, 2]);
        assert!(scan(&g, b, Hint::default(), 1).is_err());
    }

    #[test]
    fn a_scan_asks_each_block_once_and_stays_in_the_footprint_box() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let s = scan(&g, b, Hint::default(), 1).unwrap();
        assert_eq!(s.cost.cells, 75);
        assert_eq!(g.asked.get(), s.cost.queries);
        // The box is 9 x 9 x 7 blocks (footprint 7 x 7 x 5 plus one around).
        assert!(s.cost.queries <= 9 * 9 * 7, "{}", s.cost.queries);
        // A roofless hut's fill stops at the box top: bounded too.
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, false);
        let s = scan(&g, b, Hint::default(), 1).unwrap();
        assert!(s.cost.queries <= 9 * 9 * 7);
    }

    fn book_for(g: &Grid, b: (Pos, Pos)) -> RoomBook {
        let mut book = RoomBook::default();
        book.sync(&[Building { id: 1, bounds: b, hint: Hint::default() }], 1000);
        assert_eq!(book.pending(), 1);
        assert_eq!(book.update(g, 1000, PER_UPDATE), 1);
        book
    }

    #[test]
    fn rescans_are_lazy_marked_by_changes_and_debounced() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let mut book = book_for(&g, b);
        assert_eq!(book.rooms.len(), 1);
        assert_eq!(book.scans, 1);
        // Nothing marked: nothing scanned, however often it is asked.
        for t in 1001..1100 {
            book.sync(&[Building { id: 1, bounds: b, hint: Hint::default() }], t);
            assert_eq!(book.update(&g, t, PER_UPDATE), 0);
        }
        assert_eq!(book.scans, 1);
        // A block changes far away: still nothing.
        book.touch([40, 64, 40], 1100);
        assert_eq!(book.pending(), 0);
        // The roof is broken: the change marks the building, the scan waits out the debounce.
        g.blocks.remove(&[2, 67, 2]);
        book.touch([2, 67, 2], 1100);
        assert_eq!(book.update(&g, 1100 + DEBOUNCE - 1, PER_UPDATE), 0);
        assert_eq!(book.rooms.len(), 1, "not rescanned yet");
        assert_eq!(book.update(&g, 1100 + DEBOUNCE, PER_UPDATE), 1);
        assert!(book.rooms.is_empty(), "the roofless hut is outdoors now");
        // Repaired: back to a room.
        g.set([2, 67, 2], "minecraft:oak_planks");
        book.touch([2, 67, 2], 2000);
        assert_eq!(book.update(&g, 2000 + DEBOUNCE, PER_UPDATE), 1);
        assert_eq!(book.rooms.len(), 1);
        assert_eq!(book.scans, 3);
    }

    #[test]
    fn a_new_building_is_scanned_once_and_a_gone_one_drops_its_rooms() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let mut book = book_for(&g, b);
        assert!(book.room_at([2, 64, 2]).is_some());
        assert!(book.room_at([20, 64, 20]).is_none());
        book.sync(&[], 1500);
        assert!(book.rooms.is_empty());
    }

    #[test]
    fn a_safety_rescan_of_everything_runs_every_so_often() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let mut book = book_for(&g, b);
        let hut = [Building { id: 1, bounds: b, hint: Hint::default() }];
        book.sync(&hut, 1000 + RESCAN_ALL - 1);
        assert_eq!(book.pending(), 0);
        book.sync(&hut, 1000 + RESCAN_ALL + 5);
        assert_eq!(book.pending(), 1);
    }

    #[test]
    fn an_unloaded_building_keeps_its_rooms_and_retries() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        let mut book = book_for(&g, b);
        g.unloaded.insert([1, 64, 1]);
        book.touch([1, 64, 1], 2000);
        assert_eq!(book.update(&g, 2100, PER_UPDATE), 0);
        assert_eq!(book.rooms.len(), 1, "old rooms stay");
        assert_eq!(book.pending(), 1);
        g.unloaded.clear();
        assert_eq!(book.update(&g, 2200, PER_UPDATE), 1);
    }

    #[test]
    fn lookups_find_the_bedroom_dining_and_rec_rooms() {
        let mut g = Grid::default();
        let b = g.hut(5, 5, 3, true);
        g.set([1, 64, 1], "minecraft:red_bed");
        g.set([1, 64, 2], "minecraft:red_bed");
        let book = book_for(&g, b);
        let room = book.sleeping_room([1, 64, 1]).unwrap();
        assert_eq!(room.role, Role::Bedroom);
        assert!(book.sleeping_room([4, 64, 4]).is_none());
        assert!(book.nearest(Role::Dining, [0, 64, 0]).is_none());
        let mut g2 = Grid::default();
        let b2 = g2.hut(5, 5, 3, true);
        g2.set([1, 64, 1], "foundry_settlements:chess_table");
        let book = book_for(&g2, b2);
        assert_eq!(book.nearest(Role::Rec, [0, 64, 0]).unwrap().role, Role::Rec);
    }
}
