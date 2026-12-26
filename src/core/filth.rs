//! FILTH (FL1): the colony sim's filth as one block, `foundry_settlements:filth[kind, level]`, one per cell
//! (`specs/FILTH.md`). Here: the kinds and their numbers, how thickness stacks, where a new filth may lie,
//! the camp's saved index of filthy cells, and the capped writes. The world reads a filth block as the
//! pseudo id `foundry_settlements:filth_<kind>`, so room scans and litter stay string based.

use super::camp::Camp;
use super::rules::Rules;
use super::{BlockView, Line, Pos, World, beauty, claims, corpses, hazard};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The registered block (its `kind` and `level` states say what lies there).
pub const BLOCK: &str = "foundry_settlements:filth";
/// The decals of older saves: never placed again, converted when a scan finds them.
pub const OLD_BLOOD: &str = "foundry_settlements:blood";
pub const OLD_VOMIT: &str = "foundry_settlements:vomit";

/// New filth written per tick and world, and how many more wait for a later tick.
pub const WRITES_PER_TICK: u32 = 8;
pub const QUEUE_MAX: usize = 64;
/// Filthy cells one chunk, and one camp, may hold: past that filth only thickens.
pub const PER_CHUNK: usize = 64;
pub const PER_CAMP: usize = 2048;
/// The cells tried for new filth, in order (the same as [`super::spill_cell`]).
pub(super) const NEAR: [[i32; 2]; 9] = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];
/// Thickness at which blood stains visually and semantically form a blood pool (`NEW-BLOOD1`/`NEW-BLOOD2`).
pub const POOL_LEVEL: u8 = 3;

/// Whether `(kind, level)` is a blood pool (thickness 3..=5).
pub fn is_blood_pool(kind: Kind, level: u8) -> bool {
    kind == Kind::Blood && level >= POOL_LEVEL
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Dirt,
    Sand,
    Blood,
    InsectBlood,
    Vomit,
    Ash,
    Rubble,
    RockRubble,
    Slime,
    AnimalFilth,
    Bile,
    Fuel,
    Trash,
    /// DEF4: what a burst of quench foam leaves.
    Foam,
}

/// One row of the table (`specs/FILTH.md` 2.1).
#[derive(Debug)]
pub struct Def {
    /// The block's `kind` value.
    pub key: &'static str,
    /// The pseudo block id the world reads.
    pub id: &'static str,
    pub lang: &'static str,
    pub en: &'static str,
    /// Beauty in a room, and outdoors.
    pub beauty: f32,
    pub beauty_out: f32,
    /// Cleanliness, counted once per cell whatever the thickness.
    pub clean: f32,
    /// The colony sim work ticks to clean one level.
    pub work: u32,
    /// Thickest level.
    pub max: u8,
    /// Mean days for unsheltered filth to vanish.
    pub days: f32,
    /// Rain washes it away.
    pub rain: bool,
}

macro_rules! def {
    ($key:literal, $en:literal, $b:expr, $bo:expr, $c:expr, $work:expr, $max:expr, $days:expr, $rain:expr) => {
        Def { key: $key, id: concat!("foundry_settlements:filth_", $key), lang: concat!("filth.foundry_settlements.", $key), en: $en, beauty: $b, beauty_out: $bo, clean: $c, work: $work, max: $max, days: $days, rain: $rain }
    };
}

/// In [`Kind::ALL`] order.
static DEFS: [Def; 14] = [
    def!("dirt", "Dirt", -15.0, -5.0, -5.0, 35, 5, 47.5, true),
    def!("sand", "Sand", -15.0, -5.0, -5.0, 35, 5, 47.5, false),
    def!("blood", "Blood", -30.0, -9.0, -10.0, 70, 5, 37.5, true),
    def!("insect_blood", "Insect blood", -40.0, -12.0, -15.0, 80, 5, 37.5, true),
    def!("vomit", "Vomit", -40.0, -12.0, -15.0, 70, 5, 37.5, true),
    def!("ash", "Ash", -12.0, -4.0, -15.0, 70, 5, 12.5, false),
    def!("rubble", "Building rubble", -15.0, -5.0, -5.0, 35, 5, 47.5, false),
    def!("rock_rubble", "Rock rubble", -15.0, -5.0, -5.0, 35, 5, 47.5, false),
    def!("slime", "Slime", -25.0, -8.0, -5.0, 70, 5, 37.5, true),
    def!("animal_filth", "Animal filth", -15.0, -5.0, -5.0, 35, 5, 47.5, true),
    def!("bile", "Corpse bile", -50.0, -15.0, -20.0, 80, 5, 37.5, true),
    def!("fuel", "Fuel puddle", -10.0, -3.0, -15.0, 70, 1, 37.5, true),
    def!("trash", "Trash", -15.0, -5.0, -5.0, 35, 5, 47.5, false),
    def!("foam", "Quench Foam", -4.0, -1.0, -2.0, 35, 1, 1.0, true),
];

impl Kind {
    pub const ALL: [Kind; 14] = [Kind::Dirt, Kind::Sand, Kind::Blood, Kind::InsectBlood, Kind::Vomit, Kind::Ash, Kind::Rubble, Kind::RockRubble, Kind::Slime, Kind::AnimalFilth, Kind::Bile, Kind::Fuel, Kind::Trash, Kind::Foam];

    pub fn def(self) -> &'static Def {
        &DEFS[self as usize]
    }

    pub fn key(self) -> &'static str {
        self.def().key
    }

    pub fn id(self) -> &'static str {
        self.def().id
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// The kind a block id stands for: a pseudo id, an old decal, or the bare block (dirt, its default).
    pub fn of_block(id: &str) -> Option<Kind> {
        let path = id.strip_prefix("foundry_settlements:")?;
        match path {
            "filth" => Some(Kind::Dirt),
            "blood" => Some(Kind::Blood),
            "vomit" => Some(Kind::Vomit),
            _ => Kind::from_key(path.strip_prefix("filth_")?),
        }
    }

    /// The kind's name, translated by the client.
    pub fn line(self) -> Line {
        let d = self.def();
        Line::new(d.lang, d.en)
    }
}

/// What adding filth to a cell does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stacked {
    Set(Kind, u8),
    /// The same kind, already as thick as it gets.
    Full,
    /// Something at least as dirty lies there.
    Weaker,
}

/// `n` levels of `new` onto a cell holding `old`: the same kind thickens, a dirtier one takes the cell
/// (keeping the thickness), anything else leaves it alone.
pub fn stack(old: Option<(Kind, u8)>, new: Kind, n: u8) -> Stacked {
    let max = new.def().max;
    let n = n.max(1);
    match old {
        None => Stacked::Set(new, n.min(max)),
        Some((kind, level)) if kind == new => {
            if level >= max {
                Stacked::Full
            } else {
                Stacked::Set(new, level.saturating_add(n).min(max))
            }
        }
        Some((kind, level)) if new.def().clean < kind.def().clean => Stacked::Set(new, level.max(n).min(max)),
        Some(_) => Stacked::Weaker,
    }
}

/// The camp's filthy cells by chunk, saved. The blocks are the truth: an entry whose block is gone is
/// dropped when read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Pos>", into = "Vec<Pos>")]
pub struct FilthIndex {
    chunks: BTreeMap<(i32, i32), Vec<Pos>>,
    len: usize,
}

impl From<Vec<Pos>> for FilthIndex {
    fn from(cells: Vec<Pos>) -> FilthIndex {
        let mut index = FilthIndex::default();
        for p in cells {
            index.insert(p);
        }
        index
    }
}

impl From<FilthIndex> for Vec<Pos> {
    fn from(index: FilthIndex) -> Vec<Pos> {
        index.cells().collect()
    }
}

fn chunk_key(p: Pos) -> (i32, i32) {
    let c = claims::chunk(p);
    (c[0], c[1])
}

impl FilthIndex {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn contains(&self, p: Pos) -> bool {
        self.chunks.get(&chunk_key(p)).is_some_and(|c| c.contains(&p))
    }

    /// Whether `p` is, or may become, an entry.
    pub fn has_room(&self, p: Pos) -> bool {
        self.contains(p) || self.len < PER_CAMP && self.chunks.get(&chunk_key(p)).is_none_or(|c| c.len() < PER_CHUNK)
    }

    /// Adds `p`; false when a cap is reached.
    pub fn insert(&mut self, p: Pos) -> bool {
        if !self.has_room(p) {
            return false;
        }
        let chunk = self.chunks.entry(chunk_key(p)).or_default();
        if !chunk.contains(&p) {
            chunk.push(p);
            self.len += 1;
        }
        true
    }

    pub fn remove(&mut self, p: Pos) {
        let key = chunk_key(p);
        let Some(chunk) = self.chunks.get_mut(&key) else { return };
        if let Some(i) = chunk.iter().position(|q| *q == p) {
            chunk.swap_remove(i);
            self.len -= 1;
        }
        if chunk.is_empty() {
            self.chunks.remove(&key);
        }
    }

    pub fn cells(&self) -> impl Iterator<Item = Pos> + '_ {
        self.chunks.values().flatten().copied()
    }

    /// Drops the entries of `p`'s chunk that hold no filth any more (unloaded ones stay).
    pub fn prune_chunk(&mut self, w: &dyn World, p: Pos) {
        let gone: Vec<Pos> = self.chunks.get(&chunk_key(p)).map(|c| c.iter().copied().filter(|q| gone(w, *q)).collect()).unwrap_or_default();
        for q in gone {
            self.remove(q);
        }
    }
}

fn gone(w: &dyn World, p: Pos) -> bool {
    w.block(p) != BlockView::Unloaded && w.filth_at(p).is_none()
}

/// The `filth*` rules a camp reads (set by the adapter each tick).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The `filth` rule is off: nothing new appears.
    pub off: bool,
    /// Scales tracked-in and animal filth (FL2).
    pub tracking_percent: i32,
    /// Scales blood stains and pools (NEW-BLOOD1; 0 suppresses new blood only).
    pub blood_percent: i32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { off: false, tracking_percent: 100, blood_percent: 100 }
    }
}

impl Settings {
    pub fn of(rules: &Rules) -> Settings {
        Settings { off: !rules.filth, tracking_percent: rules.filth_tracking_percent, blood_percent: rules.filth_blood_percent }
    }

    pub fn blood_suppressed(self) -> bool {
        self.blood_percent <= 0
    }

    pub fn blood_scale(self) -> f32 {
        self.blood_percent.max(0) as f32 / 100.0
    }
}

/// A write waiting for a tick with room under the cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pending {
    pub at: Pos,
    pub kind: Kind,
    pub n: u8,
    /// A bleeding colonist's drop: a full pool under it stays the only one.
    pub drip: bool,
    /// Carried on feet: never onto ground it is picked up from.
    pub tracked: bool,
}

/// A walker rubble may slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walker {
    Colonist,
    /// A player, with whether the `rubble_slows_players` rule is on.
    Player { slowed: bool },
}

/// FILTH-FL3: what rubble in the feet cell takes off a walker's speed, as a "multiply total" amount.
pub fn rubble_slow(who: Walker, filth: Option<(Kind, u8)>) -> f64 {
    if who == (Walker::Player { slowed: false }) {
        return 0.0;
    }
    match filth {
        Some((Kind::Rubble | Kind::RockRubble, level)) => {
            if level >= 3 { -0.3 } else { -0.15 }
        }
        _ => 0.0,
    }
}

/// The filth part of the camp's runtime state (not saved).
#[derive(Clone, Debug, Default)]
pub struct FilthRt {
    pub settings: Settings,
    /// Writes left this tick, the world's share; `None` (commands, tests) is unlimited.
    pub allowance: Option<u32>,
    /// Writes other camps of the world have waiting.
    pub others: usize,
    pub queue: VecDeque<Pending>,
    /// Old `blood` and `vomit` decals a scan found, to convert.
    pub old: BTreeSet<Pos>,
    /// FILTH-FL2
    pub sources: super::filth_sources::Sources,
}

/// Whether new filth may lie in the empty cell `c`: plain air (never over a plant, water or another
/// replaceable) over a sturdy block that is no hazard, decal or corpse.
fn free_floor(w: &dyn World, c: Pos) -> bool {
    let below = [c[0], c[1] - 1, c[2]];
    w.plain_air(c)
        && match w.block(below) {
            BlockView::Block { id, .. } => !hazard(&id) && !beauty::is_filth_block(&id) && id != corpses::BLOCK && w.sturdy_top(below),
            _ => false,
        }
}

/// What a cell answers to `n` levels of `kind`; `None` when it can't hold filth at all.
fn answer(w: &dyn World, c: Pos, kind: Kind, n: u8) -> Option<(Stacked, bool)> {
    if w.block(c) == BlockView::Unloaded {
        return None;
    }
    match w.filth_at(c) {
        Some(old) => Some((stack(Some(old), kind, n), false)),
        None => free_floor(w, c).then(|| (stack(None, kind, n), true)),
    }
}

/// Puts the filth at `at` or a neighbour `may` allows; the cell written.
///
/// For `Kind::Blood`, when the centre cell is already at max thickness (5) and `!p.drip`,
/// overflow spills 1 level into an adjacent floor cell, preferring cells that already hold
/// blood below max thickness before empty floor cells so pools grow organically.
fn place(w: &mut dyn World, p: Pending, may: &mut dyn FnMut(&dyn World, Pos, bool) -> bool) -> Option<(Pos, Option<Kind>, Kind)> {
    let mut center_full = false;
    if let Some((stacked, new)) = answer(w, p.at, p.kind, p.n) {
        match stacked {
            Stacked::Set(kind, level) => {
                if may(w, p.at, new) {
                    let old = w.filth_at(p.at).map(|(k, _)| k);
                    return w.set_filth(p.at, Some((kind, level))).is_ok().then_some((p.at, old, kind));
                }
            }
            Stacked::Full if p.drip => return None,
            Stacked::Full => center_full = true,
            Stacked::Weaker => {}
        }
    }
    let spill_n = if p.kind == Kind::Blood && center_full { 1 } else { p.n };
    // When blood overflows a full cell, thicken an adjacent blood stain first so pools connect.
    if p.kind == Kind::Blood && center_full {
        for d in &NEAR[1..] {
            let c = [p.at[0] + d[0], p.at[1], p.at[2] + d[1]];
            if !matches!(w.filth_at(c), Some((Kind::Blood, l)) if l < Kind::Blood.def().max) {
                continue;
            }
            let Some((Stacked::Set(kind, level), new)) = answer(w, c, p.kind, spill_n) else { continue };
            if may(w, c, new) {
                let old = w.filth_at(c).map(|(k, _)| k);
                return w.set_filth(c, Some((kind, level))).is_ok().then_some((c, old, kind));
            }
        }
    }
    for d in &NEAR[1..] {
        let c = [p.at[0] + d[0], p.at[1], p.at[2] + d[1]];
        let Some((stacked, new)) = answer(w, c, p.kind, spill_n) else { continue };
        if let Stacked::Set(kind, level) = stacked {
            if may(w, c, new) {
                let old = w.filth_at(c).map(|(k, _)| k);
                return w.set_filth(c, Some((kind, level))).is_ok().then_some((c, old, kind));
            }
        }
    }
    None
}

/// FIRE's burn-out: the same stacking, with no claim, no index and not under the filth cap (FIRE counts
/// the write). A camp scan adopts what lands on its land.
pub fn burnt(w: &mut dyn World, at: Pos, kind: Kind) -> Option<Pos> {
    place(w, Pending { at, kind, n: 1, drip: false, tracked: false }, &mut |_, _, _| true).map(|(c, _, _)| c)
}

impl Camp {
    /// Whether `p` is on the colony's land.
    pub fn filth_claim(&self, p: Pos) -> bool {
        let (a, b) = (claims::chunk(self.hall.unwrap_or(self.center)), claims::chunk(p));
        (a[0] - b[0]).abs() <= self.claim_radius && (a[1] - b[1]).abs() <= self.claim_radius
    }

    /// `n` levels of `kind` at `at` or beside it, on the colony's land. True when written or waiting.
    pub fn add_filth(&mut self, w: &mut dyn World, at: Pos, kind: Kind, n: u8) -> bool {
        self.queue_filth(w, Pending { at, kind, n, drip: false, tracked: false })
    }

    /// One drop of a bleeding colonist's blood: it thickens the pool underfoot.
    pub fn add_drip(&mut self, w: &mut dyn World, at: Pos) -> bool {
        self.queue_filth(w, Pending { at, kind: Kind::Blood, n: 1, drip: true, tracked: false })
    }

    /// Queues filth without a world handle, drained on the next camp tick.
    pub(crate) fn defer_filth(&mut self, at: Pos, kind: Kind, n: u8) -> bool {
        if self.rt.filth.settings.off || (kind == Kind::Blood && self.rt.filth.settings.blood_suppressed()) || !self.filth_claim(at) {
            return false;
        }
        let room = self.rt.filth.queue.len() + self.rt.filth.others < QUEUE_MAX;
        if room {
            self.rt.filth.queue.push_back(Pending { at, kind, n, drip: false, tracked: false });
        }
        room
    }

    pub(super) fn queue_filth(&mut self, w: &mut dyn World, p: Pending) -> bool {
        if self.rt.filth.settings.off || (p.kind == Kind::Blood && self.rt.filth.settings.blood_suppressed()) || !self.filth_claim(p.at) {
            return false;
        }
        if self.rt.filth.allowance == Some(0) {
            let room = self.rt.filth.queue.len() + self.rt.filth.others < QUEUE_MAX;
            if room {
                self.rt.filth.queue.push_back(p);
            }
            return room;
        }
        self.write_filth(w, p).is_some()
    }

    /// Places `p` on the land and notes it in the index; one write off the tick's allowance.
    fn write_filth(&mut self, w: &mut dyn World, p: Pending) -> Option<Pos> {
        let (hall, center, radius) = (self.hall, self.center, self.claim_radius);
        let heart = claims::chunk(hall.unwrap_or(center));
        let index = &mut self.filth;
        let (at, old, kind) = place(w, p, &mut |w, c, new| {
            let b = claims::chunk(c);
            if (heart[0] - b[0]).abs() > radius || (heart[1] - b[1]).abs() > radius {
                return false;
            }
            if p.tracked && w.block([c[0], c[1] - 1, c[2]]).id().is_some_and(|f| super::filth_sources::pickup(f).is_some()) {
                return false;
            }
            if new && !index.has_room(c) {
                index.prune_chunk(w, c);
            }
            !new || index.has_room(c)
        })?;
        self.filth.insert(at);
        // FILTH-FL3: the room feels it at once.
        self.rt.rooms.adjust(at, old.map(Kind::id), Some(kind.id()));
        if let Some(left) = self.rt.filth.allowance.as_mut() {
            *left = left.saturating_sub(1);
        }
        Some(at)
    }

    /// The tick's filth work: the waiting writes, then old decals to convert, under the cap.
    pub(crate) fn filth_tick(&mut self, w: &mut dyn World) {
        while self.rt.filth.allowance != Some(0) {
            let Some(p) = self.rt.filth.queue.pop_front() else { break };
            if !self.rt.filth.settings.off && !(p.kind == Kind::Blood && self.rt.filth.settings.blood_suppressed()) {
                self.write_filth(w, p);
            }
        }
        while self.rt.filth.allowance != Some(0) {
            let Some(at) = self.rt.filth.old.pop_first() else { break };
            if !matches!(w.block(at).id(), Some(OLD_BLOOD | OLD_VOMIT)) {
                continue;
            }
            let Some(f) = w.filth_at(at) else { continue };
            if w.set_filth(at, Some(f)).is_ok() {
                if let Some(left) = self.rt.filth.allowance.as_mut() {
                    *left = left.saturating_sub(1);
                }
            }
        }
    }

    /// After a camp scan: filth it saw on the land joins the index (commands' and older worlds'), and old
    /// decals wait to be converted.
    pub(crate) fn adopt_filth(&mut self) {
        let seen: Vec<(Pos, bool)> = self
            .rt
            .litter
            .iter()
            .filter(|(p, id)| beauty::is_filth_block(id) && self.filth_claim(*p))
            .map(|(p, id)| (*p, id == OLD_BLOOD || id == OLD_VOMIT))
            .collect();
        for (p, old) in seen {
            self.filth.insert(p);
            if old {
                self.rt.filth.old.insert(p);
            }
        }
    }

    /// The indexed filth as it lies now; entries whose block is gone are dropped.
    pub fn filth_cells(&mut self, w: &dyn World) -> Vec<(Pos, Kind, u8)> {
        let cells: Vec<Pos> = self.filth.cells().collect();
        let mut found = Vec::new();
        for p in cells {
            match w.filth_at(p) {
                Some((kind, level)) => found.push((p, kind, level)),
                None if gone(w, p) => self.filth.remove(p),
                None => {}
            }
        }
        found
    }

    /// Removes the filth at `p`.
    pub fn clear_filth(&mut self, w: &mut dyn World, p: Pos) -> bool {
        let Some((kind, _)) = w.filth_at(p) else { return false };
        let cleared = w.set_filth(p, None).is_ok();
        if cleared {
            self.filth.remove(p);
            self.rt.rooms.adjust(p, Some(kind.id()), None);
        }
        cleared
    }

    /// `/foundry filth fill`: `kind` at level 1 on every free floor cell of the room holding `at`, written
    /// at once, at most [`PER_CHUNK`] cells. `None` when `at` is in no room.
    pub fn fill_filth(&mut self, w: &mut dyn World, at: Pos, kind: Kind) -> Option<u32> {
        self.rescan_rooms(w);
        let mut cells: Vec<Pos> = self.rt.rooms.room_at(at)?.cells.iter().copied().collect();
        cells.sort_unstable();
        let mut written = 0;
        for c in cells {
            if written as usize >= PER_CHUNK {
                break;
            }
            if w.filth_at(c).is_none() && free_floor(w, c) && self.filth.has_room(c) && w.set_filth(c, Some((kind, 1))).is_ok() {
                self.filth.insert(c);
                written += 1;
            }
        }
        self.rescan_rooms(w);
        Some(written)
    }

    /// `/foundry filth clear`: the filth of the room holding `at`, or within 8 blocks outdoors.
    pub fn clear_filth_around(&mut self, w: &mut dyn World, at: Pos) -> u32 {
        self.rescan_rooms(w);
        let cells: Vec<Pos> = match self.rt.rooms.room_at(at) {
            Some(room) => room.cells.iter().copied().collect(),
            None => (-8..=8).flat_map(|x| (-8..=8).flat_map(move |z| (-2..=2).map(move |y| [at[0] + x, at[1] + y, at[2] + z]))).collect(),
        };
        let cleared = cells.into_iter().filter(|p| self.clear_filth(w, *p)).count() as u32;
        self.rescan_rooms(w);
        cleared
    }

    /// FL5 (weathering): one step on the filth within 8 blocks of `at`; the cells changed. A stub until then.
    pub fn weather_filth(&mut self, _w: &mut dyn World, _at: Pos) -> u32 {
        0
    }
}
