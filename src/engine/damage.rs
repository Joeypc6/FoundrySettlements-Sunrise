//! REPAIR-RP2 (`specs/REPAIR.md` sections 3, 5.1 and 12): what the hooks see of building blocks, written into the
//! camps' damage books by the tick. The hooks never take the state: they read a snapshot of the footprints and
//! push to a queue, both behind locks of their own that are never held across a host call.

use super::screens::CampKey;
use super::state::{self, State, with_state};
use super::{DIMENSION, FAKE_UUID, lang, townhall, world};
use crate::core::camp::Camp;
use crate::core::damage::{self, Cause, Props, Seen};
use crate::core::mobs::enderman::TERRAIN_KEY;
use crate::core::{Pos, World, blueprint, claims, filth};
use crate::{tr, trx};
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

/// Ticks an excused cell stays excused.
pub(crate) const EXCUSE_TICKS: u64 = 40;
const EXCUSE_CAP: usize = 1024;
/// Ticks Foundry's own state write at a cell stays recognised when its follow-up change arrives.
pub(crate) const INTENT_TICKS: u64 = 20;
pub(crate) const QUEUE_CAP: usize = 4096;
/// The farthest cell a piston's own extension or retraction touches: its head and twelve pushed blocks.
const PISTON_REACH: i32 = 13;
/// `block_changed` verdicts logged per server run (the PC probe reads them).
const PROBE_LINES: usize = 200;
const LISTED: usize = 20;

#[derive(Clone, Copy)]
struct Site {
    camp: usize,
    building: Pos,
}

/// The footprints and ghost cells as the last tick left them.
#[derive(Default)]
pub(crate) struct Snapshot {
    stamp: u64,
    camps: Vec<CampKey>,
    cells: HashMap<Pos, Site>,
    ghosts: HashMap<Pos, (Site, String)>,
}

impl Snapshot {
    pub(crate) fn of(camps: &[Camp]) -> Snapshot {
        let mut snap = Snapshot { stamp: stamp(camps), ..Snapshot::default() };
        for (camp, c) in camps.iter().enumerate() {
            snap.camps.push((c.owner, c.name.clone()));
            snap.cells.extend(c.footprint_cells().into_iter().map(|(p, building)| (p, Site { camp, building })));
            snap.ghosts.extend(c.damage.ghosts().iter().map(|g| (g.pos, (Site { camp, building: g.building }, g.block.clone()))));
        }
        snap
    }

    fn near(&self, p: Pos) -> bool {
        std::iter::once(p).chain(neighbours(p)).any(|c| self.cells.contains_key(&c) || self.ghosts.contains_key(&c))
    }

    fn note(&self, site: Site, pos: Pos, at: u64, what: What) -> Note {
        Note { camp: self.camps[site.camp].clone(), building: site.building, pos, at, what }
    }
}

fn stamp(camps: &[Camp]) -> u64 {
    let mut h = DefaultHasher::new();
    camps.len().hash(&mut h);
    for c in camps {
        (c.owner, &c.name, c.hall, c.damage.revision()).hash(&mut h);
        for o in c.orders.iter().filter(|o| o.done) {
            (o.id, o.origin, o.blueprint.parts.len()).hash(&mut h);
        }
    }
    h.finish()
}

fn neighbours([x, y, z]: Pos) -> [Pos; 6] {
    [[x, y + 1, z], [x, y - 1, z], [x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]]
}

enum What {
    /// The block went, or (`turned`) stayed and now stands another way.
    Gone { block: String, props: Props, turned: bool, cause: Cause },
    /// The ghost's block went in (`placed`) or changed its state.
    Filled { placed: bool },
    /// A member placed a block on the ghost.
    Placed,
}

pub(crate) struct Note {
    camp: CampKey,
    building: Pos,
    pos: Pos,
    at: u64,
    what: What,
}

/// What the hooks keep for the tick: the notes, and the cells whose loss is nobody's damage.
#[derive(Default)]
pub(crate) struct Pending {
    notes: Vec<Note>,
    /// Notes the full queue turned away, by building.
    lost: BTreeMap<(CampKey, Pos), usize>,
    excused: HashMap<Pos, (u64, u64)>,
    /// Cells recently broken by a player, so their ghosts are attributed to Cause::Player.
    player_breaks: HashMap<Pos, u64>,
    /// The state Foundry itself wrote at a cell and until when: a change ending in it is no damage.
    intended: HashMap<Pos, (u64, String, Props)>,
}

impl Pending {
    pub(crate) fn excuse(&mut self, pos: Pos, from: u64, until: u64) {
        if let Some(e) = self.excused.get_mut(&pos) {
            *e = if from <= e.1 && e.0 <= until { (e.0.min(from), e.1.max(until)) } else { (from, until) };
            return;
        }
        if self.excused.len() >= EXCUSE_CAP {
            self.excused.retain(|_, e| e.1 >= from);
        }
        if self.excused.len() >= EXCUSE_CAP {
            if let Some(oldest) = self.excused.iter().min_by_key(|(_, e)| e.1).map(|(p, _)| *p) {
                self.excused.remove(&oldest);
            }
        }
        self.excused.insert(pos, (from, until));
    }

    pub(crate) fn intend(&mut self, pos: Pos, block: String, props: Props, until: u64) {
        if self.intended.contains_key(&pos) {
            self.intended.insert(pos, (until, block, props));
            return;
        }
        if self.intended.len() >= EXCUSE_CAP {
            self.intended.retain(|_, e| e.0 >= until.saturating_sub(INTENT_TICKS));
        }
        if self.intended.len() >= EXCUSE_CAP {
            if let Some(oldest) = self.intended.iter().min_by_key(|(_, e)| e.0).map(|(p, _)| *p) {
                self.intended.remove(&oldest);
            }
        }
        self.intended.insert(pos, (until, block, props));
    }

    /// Whether `block` with `props` stands at `pos` the way Foundry last wrote it there.
    pub(crate) fn intends(&self, pos: Pos, at: u64, block: &str, props: &[(String, String)]) -> bool {
        self.intended.get(&pos).is_some_and(|(until, b, p)| at <= *until && b == block && !damage::reoriented(block, p, props))
    }

    pub(crate) fn covers(&self, pos: Pos, at: u64) -> bool {
        self.excused.get(&pos).is_some_and(|&(from, until)| from <= at && at <= until)
    }

    /// A torch, door half, gravel and the like that goes because an excused neighbour did is excused too.
    fn spread(&mut self, pos: Pos, block: &str, now: u64) -> bool {
        for n in neighbours(pos) {
            if let Some(&(from, until)) = self.excused.get(&n) {
                if from <= now && now <= until && damage::attached(block, pos[1] > n[1]) {
                    self.excuse(pos, now, now + (until - from));
                    return true;
                }
            }
        }
        false
    }

    fn push(&mut self, note: Note) {
        if self.notes.len() < QUEUE_CAP {
            self.notes.push(note);
        } else {
            *self.lost.entry((note.camp, note.building)).or_default() += 1;
        }
    }

    pub(crate) fn take(&mut self) -> (Vec<Note>, BTreeMap<(CampKey, Pos), usize>) {
        (std::mem::take(&mut self.notes), std::mem::take(&mut self.lost))
    }

    pub(crate) fn player_broke(&mut self, pos: Pos, until: u64) {
        if self.player_breaks.len() >= EXCUSE_CAP {
            self.player_breaks.retain(|_, t| *t >= until.saturating_sub(EXCUSE_TICKS));
        }
        if self.player_breaks.len() >= EXCUSE_CAP {
            if let Some(oldest) = self.player_breaks.iter().min_by_key(|(_, t)| **t).map(|(p, _)| *p) {
                self.player_breaks.remove(&oldest);
            }
        }
        self.player_breaks.insert(pos, until);
    }

    pub(crate) fn was_player_break(&self, pos: Pos, block: &str, at: u64) -> bool {
        if self.player_breaks.get(&pos).is_some_and(|&until| at <= until) {
            return true;
        }
        neighbours(pos).into_iter().any(|n| self.player_breaks.get(&n).is_some_and(|&until| at <= until) && damage::attached(block, pos[1] > n[1]))
    }

    pub(crate) fn prune(&mut self, now: u64) {
        self.excused.retain(|_, e| e.1 >= now);
        self.player_breaks.retain(|_, until| *until >= now);
        self.intended.retain(|_, e| e.0 >= now);
    }
}

/// One changed block, as `block_changed` reports it.
pub(crate) struct Change {
    pub pos: Pos,
    pub old: String,
    pub old_props: Props,
    pub new: String,
    pub new_props: Props,
    /// The new state holds no block: air, replaceable, fire, fluid or filth.
    pub gone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Ignored,
    OwnWrite,
    Excused,
    Queued,
    Filled,
}

pub(crate) fn on_change(snap: &Snapshot, pending: &mut Pending, change: Change, now: u64) -> Verdict {
    let Change { pos, old, old_props, new, new_props, gone } = change;
    if gone {
        if old == new || !damage::ghostable(&old, &old_props) {
            return Verdict::Ignored;
        }
        if pending.covers(pos, now) || pending.spread(pos, &old, now) {
            return Verdict::Excused;
        }
        let Some(&site) = snap.cells.get(&pos) else { return Verdict::Ignored };
        let cause = if pending.was_player_break(pos, &old, now) { Cause::Player } else { Cause::Other };
        pending.push(snap.note(site, pos, now, What::Gone { block: old, props: old_props, turned: false, cause }));
        return Verdict::Queued;
    }
    if let Some((site, block)) = snap.ghosts.get(&pos).filter(|(_, block)| blueprint::same_block(&new, block)) {
        pending.push(snap.note(*site, pos, now, What::Filled { placed: !blueprint::same_block(&old, block) }));
        return Verdict::Filled;
    }
    if old != new || !damage::reoriented(&old, &old_props, &new_props) || !damage::ghostable(&old, &old_props) {
        return Verdict::Ignored;
    }
    let Some(&site) = snap.cells.get(&pos) else { return Verdict::Ignored };
    if pending.intends(pos, now, &new, &new_props) {
        return Verdict::OwnWrite;
    }
    if pending.covers(pos, now) {
        return Verdict::Excused;
    }
    pending.push(snap.note(site, pos, now, What::Gone { block: old, props: old_props, turned: true, cause: Cause::Other }));
    Verdict::Queued
}

pub(crate) fn step(facing: &str) -> Option<Pos> {
    Some(match facing {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => return None,
    })
}

/// Pistons move blocks, they don't damage (decision 8): the cells `along` the piston's axis are excused for this tick.
pub(crate) fn on_piston(snap: &Snapshot, pending: &mut Pending, pos: Pos, dir: Pos, along: std::ops::RangeInclusive<i32>, now: u64) {
    for k in along {
        let cell = [pos[0] + dir[0] * k, pos[1] + dir[1] * k, pos[2] + dir[2] * k];
        if snap.near(cell) {
            pending.excuse(cell, now, now);
        }
    }
}

/// Writes the notes into the camps' books; whether any book or town hall changed.
pub(crate) fn apply(camps: &mut [Camp], w: &mut dyn World, notes: Vec<Note>, lost: BTreeMap<(CampKey, Pos), usize>, excused: &dyn Fn(Pos, u64) -> bool) -> bool {
    let before: Vec<(u64, Option<Pos>)> = camps.iter().map(|c| (c.damage.revision(), c.hall)).collect();
    let now = w.time();
    let mut gone: BTreeMap<(CampKey, Pos, u8), (Cause, Vec<Seen>)> = BTreeMap::new();
    let mut back = Vec::new();
    for note in notes {
        match note.what {
            // A piston's own marks can come after the write they excuse.
            What::Gone { .. } if excused(note.pos, note.at) => {}
            What::Gone { block, props, turned, cause } => {
                gone.entry((note.camp, note.building, cause as u8))
                    .or_insert_with(|| (cause, Vec::new()))
                    .1
                    .push(Seen { pos: note.pos, block, props, turned });
            }
            what => back.push((note.camp, note.pos, what)),
        }
    }
    let find = |camps: &[Camp], key: &CampKey| camps.iter().position(|c| c.owner == key.0 && c.name == key.1);
    for ((key, building, _), (cause, cells)) in gone {
        if let Some(i) = find(camps, &key) {
            camps[i].record_removed_with(building, cells, cause, now);
        }
    }
    for (key, pos, what) in back {
        let Some(i) = find(camps, &key) else { continue };
        match what {
            What::Filled { placed } => camps[i].refill(w, pos, placed),
            _ => camps[i].redesign(w, pos),
        };
    }
    // Overflow: nothing is guessed from the blueprint (decision 9); only recorded ghosts are looked at again.
    for ((key, building), n) in lost {
        let Some(i) = find(camps, &key) else { continue };
        log::warn!("foundry: {}: change queue full, dropped {n} changes of the building at {building:?}", key.1);
        let recorded: Vec<Pos> = camps[i].damage.ghosts().iter().filter(|g| g.building == building).map(|g| g.pos).collect();
        for pos in recorded {
            camps[i].refill(w, pos, false);
        }
    }
    camps.iter().zip(before).any(|(c, (revision, hall))| c.damage.revision() != revision || c.hall != hall)
}

static SNAPSHOT: RwLock<Option<Arc<Snapshot>>> = RwLock::new(None);
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
/// The overworld's game time at its last tick: the hit and block hooks have no clock of their own.
static NOW: AtomicU64 = AtomicU64::new(0);
static PROBED: AtomicUsize = AtomicUsize::new(0);
/// Whether the rules let a lost block be written down, for hooks that must not take the state.
static RECORDING: AtomicBool = AtomicBool::new(false);

pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::Relaxed);
}

pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

fn snapshot() -> Option<Arc<Snapshot>> {
    SNAPSHOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn pending() -> MutexGuard<'static, Option<Pending>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn hooked<T>(f: impl FnOnce(&mut Pending) -> T) -> T {
    f(pending().get_or_insert_with(Pending::default))
}

pub(crate) fn now() -> u64 {
    NOW.load(Ordering::Relaxed)
}

pub fn set_now(time: u64) {
    NOW.store(time, Ordering::Relaxed);
}

/// Rebuilds the hooks' snapshot when orders, a town hall or a book changed.
pub fn publish(camps: &[Camp]) {
    if snapshot().is_some_and(|s| s.stamp == stamp(camps)) {
        return;
    }
    let next = Arc::new(Snapshot::of(camps));
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
}

pub fn reset() {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = None;
    *pending() = None;
    NOW.store(0, Ordering::Relaxed);
    PROBED.store(0, Ordering::Relaxed);
    set_recording(false);
}

/// The colony takes the block at `pos` itself (or lets a member): its loss, and what falls with it, is no damage.
pub fn excuse(pos: Pos) {
    let t = now();
    hooked(|p| p.excuse(pos, t, t + EXCUSE_TICKS));
}

/// Records Foundry's own state write at `pos` (safe under `with_state`) so its follow-up change is no damage.
pub fn intend(pos: Pos, block: String, props: Props) {
    let t = now();
    hooked(|p| p.intend(pos, block, props, t + INTENT_TICKS));
}

fn probe(pos: Pos, old: &str, new: &str, verdict: Verdict) {
    if verdict != Verdict::Ignored && PROBED.fetch_add(1, Ordering::Relaxed) < PROBE_LINES {
        log::info!("foundry repair: block_changed {} {} {} {old} -> {new}: {verdict:?}", pos[0], pos[1], pos[2]);
    }
}

/// `block_changed` (server): every state written through the level.
pub fn block_changed(level: &dyn LevelHost, event: &mut BlockChangedEvent) {
    if event.dimension != LevelDimension::Overworld {
        return;
    }
    let Some(snap) = snapshot().filter(|s| !s.cells.is_empty() || !s.ghosts.is_empty()) else { return };
    let states = level.block_states();
    let Some(meta) = states.metadata() else { return };
    let (Ok(old), Ok(new)) = (meta.name(event.old.block()), meta.name(event.new.block())) else { return };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let facing = |s: BlockState| s.property(&*meta, "facing").ok().flatten().and_then(step);
    let extended = |s: BlockState| s.property(&*meta, "extended").ok().flatten() == Some("true");
    if old == new && matches!(old, "minecraft:piston" | "minecraft:sticky_piston") && extended(event.old) != extended(event.new) {
        if let Some(dir) = facing(event.new) {
            hooked(|p| on_piston(&snap, p, pos, dir, 0..=PISTON_REACH, now()));
        }
        return;
    }
    let moving = if new == "minecraft:moving_piston" { Some(event.new) } else { (old == "minecraft:moving_piston").then_some(event.old) };
    if let Some(dir) = moving.and_then(facing) {
        hooked(|p| on_piston(&snap, p, pos, dir, -1..=1, now()));
    }
    if !snap.near(pos) {
        return;
    }
    let gone = new != "minecraft:moving_piston"
        && (states.is_air(event.new) == Some(true)
            || states.replaceable(event.new) == Some(true)
            || matches!(new, "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:lava")
            || filth::Kind::of_block(new).is_some());
    let (mut old_props, mut new_props) = (Vec::new(), Vec::new());
    if (gone || (old == new && snap.cells.contains_key(&pos))) && !state::held() {
        let _ = event.old.visit_properties(&*meta, &mut |k, v| old_props.push((k.to_owned(), v.to_owned())));
        let _ = event.new.visit_properties(&*meta, &mut |k, v| new_props.push((k.to_owned(), v.to_owned())));
    }
    heard(&snap, Change { pos, old: old.to_owned(), old_props, new: new.to_owned(), new_props, gone });
}

/// The half of [`block_changed`] past the level reads.
fn heard(snap: &Snapshot, change: Change) -> Verdict {
    let (pos, old, new) = (change.pos, change.old.clone(), change.new.clone());
    let verdict = if !state::held() {
        hooked(|p| on_change(snap, p, change, now()))
    } else if ((change.gone && old != new) || (!change.gone && old == new)) && snap.cells.contains_key(&pos) {
        // Foundry's own write: its destructive paths record for themselves.
        Verdict::OwnWrite
    } else {
        Verdict::Ignored
    };
    probe(pos, &old, &new, verdict);
    verdict
}

/// A creature takes the claim's block at `pos`: queued ahead of `block_changed`, so the record names it.
pub(crate) fn taken(pos: Pos, block: String, props: Props) {
    let Some(camp) = townhall::claim_at(pos) else { return };
    let building = snapshot().and_then(|s| s.cells.get(&pos).map(|site| site.building)).unwrap_or(TERRAIN_KEY);
    let at = now();
    hooked(|p| p.push(Note { camp, building, pos, at, what: What::Gone { block, props, turned: false, cause: Cause::Mob } }));
}

/// [`heard`] for a footprint block going at `pos`, as the re-entrancy table fires it.
#[cfg(test)]
pub(crate) fn changed_core(pos: Pos) {
    let mut snap = Snapshot { camps: vec![(0, String::new())], ..Snapshot::default() };
    snap.cells.insert(pos, Site { camp: 0, building: pos });
    let change = Change { pos, old: "minecraft:stone".into(), old_props: Vec::new(), new: "minecraft:air".into(), new_props: Vec::new(), gone: true };
    assert_eq!(heard(&snap, change) == Verdict::OwnWrite, state::held());
}

/// `break_block`: only the colony crew's own breaks are excused; player breaks leave ghosts (#188).
pub fn break_block(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    if let Some(player) = host.players().acting_player() {
        broken_by(player.uuid(), event.pos);
    }
}

pub(crate) fn broken_by(player: u128, pos: Pos) {
    if player == FAKE_UUID {
        excuse(pos);
    } else {
        let t = now();
        hooked(|p| p.player_broke(pos, t + EXCUSE_TICKS));
    }
}

/// `entity_place`, once protection let it pass: a member building on a ghost may be redesigning.
pub fn entity_place(host: &mut dyn ServerHost, event: &EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    if super::kind_of(host, placer) != "minecraft:player" {
        return;
    }
    if let Some(uuid) = placer.uuid(host) {
        placed_by(uuid, [event.pos.x, event.pos.y, event.pos.z]);
    }
}

/// The state-free half of [`entity_place`].
pub(crate) fn placed_by(player: u128, pos: Pos) {
    let Some(snap) = snapshot() else { return };
    let ghost = snap.ghosts.get(&pos).map(|g| g.0);
    if (ghost.is_none() && !snap.cells.contains_key(&pos)) || !townhall::member(player, pos) {
        return;
    }
    let t = now();
    hooked(|p| match ghost {
        Some(site) => p.push(snap.note(site, pos, t, What::Placed)),
        // A member's placement may turn the building's own block (a second slab): not damage.
        None => p.excuse(pos, t, t),
    });
}

/// Whether a town hall placed at `pos` by `player` goes back onto their colony's own ghost.
pub fn on_hall_ghost(player: u128, pos: Pos) -> bool {
    snapshot().is_some_and(|s| s.ghosts.get(&pos).is_some_and(|(_, block)| block == damage::TOWN_HALL)) && townhall::member(player, pos)
}

/// The town hall is back on its ghost: its colony has it again; the colony's name.
pub(crate) fn restore_hall(camps: &mut [Camp], player: u128, pos: Pos) -> Option<String> {
    let camp = camps.iter_mut().find(|c| c.damage.get(pos).is_some_and(|g| g.block == damage::TOWN_HALL) && c.permissions.is_member(player, c.owner))?;
    camp.hall = Some(pos);
    Some(camp.name.clone())
}

/// Whether a `block` placed at `pos` only fills a ghost of itself.
pub(crate) fn refills(camps: &[Camp], pos: Pos, block: &str) -> bool {
    camps.iter().any(|c| c.damage.get(pos).is_some_and(|g| g.block == block))
}

pub(crate) fn view<'h, 'c>(host: &'h mut dyn ServerHost, level: LevelRef, cargo: &'c mut HashMap<u128, state::Cargo>, creatures: &'c mut HashMap<u64, u128>) -> world::SunriseWorld<'h, 'c> {
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    world::SunriseWorld { traversal: Default::default(), host: RefCell::new(host), level, entities: HashMap::new(), cargo, known: RefCell::new(creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None }
}

/// Writes what the hooks queued into the books. The tick does it before the camps run, so their filled pass
/// can't clear a ghost before its orientation is back.
pub fn drain(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let (notes, lost) = hooked(Pending::take);
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    if !notes.is_empty() || !lost.is_empty() {
        let settings = damage::Settings::of(&state.rules);
        for camp in &mut state.camps {
            camp.rt.damage.settings = settings;
        }
        let mut w = view(host, level, &mut state.cargo, &mut state.creatures);
        if apply(&mut state.camps, &mut w, notes, lost, &|pos, at| hooked(|p| p.covers(pos, at))) {
            state.dirty = true;
            townhall::refresh(&state.camps);
        }
    }
    hooked(|p| p.prune(time));
}

/// [`drain`] for a click or command, so an edit made this tick is in the book too.
pub fn drain_now(host: &mut dyn ServerHost) {
    if let Some(level) = host.level(DIMENSION) {
        with_state(|state| drain(host, level, state));
    }
}

// ------------------------------------------------------------------------------------- commands

type Answer = Result<i32, Box<Text>>;

fn colony_at(camps: &[Camp], at: Pos) -> Option<usize> {
    claims::claimed_by(&camps.iter().map(claims::Claim::of).collect::<Vec<_>>(), at)
}

fn no_colony() -> Box<Text> {
    Box::new(tr!("message.foundry_settlements.repair_no_colony", "No colony holds this spot."))
}

fn feet(host: &dyn ServerHost, source: &CommandSource) -> Result<Pos, Box<Text>> {
    let player = super::commands::player_of(source)?;
    let at = player.body(host).and_then(|body| body.entity().position(host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    Ok([at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32])
}

fn xyz(p: Pos) -> Text {
    lang::text(&crate::core::line::coords(p))
}

fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

fn cause_text(cause: Cause) -> Text {
    match cause {
        Cause::Fire => tr!("message.foundry_settlements.damage_cause_fire", "fire"),
        Cause::Explosion => tr!("message.foundry_settlements.damage_cause_explosion", "explosion"),
        Cause::Raider => tr!("message.foundry_settlements.damage_cause_raider", "raiders"),
        Cause::Mob => tr!("message.foundry_settlements.damage_cause_mob", "a creature"),
        Cause::Player => tr!("message.foundry_settlements.damage_cause_player", "a player"),
        Cause::Other => tr!("message.foundry_settlements.damage_cause_other", "unknown"),
    }
}

/// One header per damaged building, then its cells.
pub(crate) fn report(camp: &Camp) -> Vec<Text> {
    let ghosts = camp.damage.ghosts();
    if ghosts.is_empty() {
        return vec![tr!("message.foundry_settlements.repair_none", "%s has no damaged blocks.", camp.name)];
    }
    let mut buildings: Vec<Pos> = ghosts.iter().map(|g| g.building).collect();
    buildings.sort_unstable();
    buildings.dedup();
    let mut lines = vec![tr!("message.foundry_settlements.repair_head", "%s: %s damaged blocks in %s buildings.", camp.name, ghosts.len(), buildings.len())];
    for building in buildings {
        let here: Vec<_> = ghosts.iter().filter(|g| g.building == building).collect();
        let mut items: BTreeMap<&str, u32> = BTreeMap::new();
        let mut causes: Vec<Cause> = Vec::new();
        for g in &here {
            if let Some(item) = g.item.as_ref().filter(|_| !g.turned) {
                *items.entry(crate::core::short(item)).or_default() += 1;
            }
            if !causes.contains(&g.cause) {
                causes.push(g.cause);
            }
        }
        let needs: Vec<String> = items.iter().map(|(item, n)| format!("{n} {item}")).collect();
        let mut why = cause_text(causes[0]);
        for cause in &causes[1..] {
            why = trx!("message.foundry_settlements.damage_causes", "%s, %s", why, cause_text(*cause));
        }
        lines.push(trx!(
            "message.foundry_settlements.repair_building",
            "Building at %s: %s blocks. Needs: %s. Cause: %s.",
            // Taken terrain has no building position: name its first block.
            xyz(if building == TERRAIN_KEY { here[0].pos } else { building }),
            lang::lit(here.len().to_string()),
            lang::lit(if needs.is_empty() { "-".to_owned() } else { needs.join(", ") }),
            why
        ));
        if let Some(o) = camp.ghost_order(building) {
            lines.push(tr!("message.foundry_settlements.repair_ordered", "Repair order #%s, priority %s.", o.id, o.priority));
        }
        if camp.repair_held(building) {
            lines.push(tr!("message.foundry_settlements.repair_held", "Waiting for the fire to go out."));
        } else if camp.damage.paused.contains(&building) {
            lines.push(tr!("message.foundry_settlements.repair_paused", "Not repaired: its order was cancelled."));
        }
        lines.extend(here.iter().take(LISTED).map(|g| match g.turned {
            true => trx!("message.foundry_settlements.repair_turned", "- %s %s (turned)", xyz(g.pos), lang::lit(crate::core::short(&g.block))),
            false => trx!("message.foundry_settlements.repair_ghost", "- %s %s", xyz(g.pos), lang::lit(crate::core::short(&g.block))),
        }));
        if here.len() > LISTED {
            lines.push(tr!("message.foundry_settlements.repair_more", "- and %s more", here.len() - LISTED));
        }
    }
    lines
}

pub fn report_command(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let at = feet(&*host, source)?;
    drain_now(host);
    let (count, lines) = with_state(|s| colony_at(&s.camps, at).map(|i| (s.camps[i].damage.ghosts().len(), report(&s.camps[i])))).ok_or_else(no_colony)?;
    for line in lines {
        say(host, line);
    }
    Ok(count as i32)
}

/// `/foundry repair clear [at]`: every ghost of the colony here, or of the building at `at`.
pub fn clear_command(host: &mut dyn ServerHost, source: &CommandSource, building_at: Option<Pos>) -> Answer {
    let at = match building_at {
        Some(at) => at,
        None => feet(&*host, source)?,
    };
    drain_now(host);
    let cleared = with_state(|s| {
        let i = colony_at(&s.camps, at).ok_or_else(no_colony)?;
        let camp = &mut s.camps[i];
        let building = match building_at {
            Some(at) => Some(camp.building_at(at).ok_or_else(|| Box::new(trx!("message.foundry_settlements.repair_no_building", "No building at %s.", xyz(at))))?),
            None => None,
        };
        s.dirty = true;
        Ok::<_, Box<Text>>(camp.forget_damage(building))
    })?;
    say(host, tr!("message.foundry_settlements.repair_cleared", "Cleared %s damaged blocks.", cleared));
    Ok(cleared as i32)
}

/// `/foundry repair now`: orders the colony's repairs here without waiting.
pub fn now_command(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let at = feet(&*host, source)?;
    drain_now(host);
    let done = with_state(|s| {
        let i = colony_at(&s.camps, at).ok_or_else(no_colony)?;
        s.dirty = true;
        Ok::<_, Box<Text>>(s.camps[i].repair_now())
    })?;
    say(host, tr!("message.foundry_settlements.repair_now", "Ordered %s repairs; %s wait for a fire to go out.", done.orders, done.held));
    Ok(done.orders as i32)
}

/// `/foundry repair damage <radius>` (test aid): records and removes the building blocks around the player.
pub fn damage_command(host: &mut dyn ServerHost, source: &CommandSource, radius: i32) -> Answer {
    let at = feet(&*host, source)?;
    let level = host.level(DIMENSION).ok_or_else(|| Box::new(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")))?;
    drain_now(host);
    let removed = with_state(|s| {
        let i = colony_at(&s.camps, at).ok_or_else(no_colony)?;
        let settings = damage::Settings::of(&s.rules);
        s.dirty = true;
        let State { camps, cargo, creatures, .. } = s;
        let camp = &mut camps[i];
        camp.rt.damage.settings = settings;
        let mut w = view(host, level, cargo, creatures);
        let mut removed = 0;
        let around = -radius..=radius;
        for dy in around.clone() {
            for dx in around.clone() {
                for dz in around.clone() {
                    if !camp.damage(&w, [at[0] + dx, at[1] + dy, at[2] + dz], Cause::Other) {
                        continue;
                    }
                    let air: Vec<Pos> = camp.damage.ghosts().iter().rev().take(2).map(|g| g.pos).filter(|p| w.full_state(*p).is_some_and(|(b, _)| b != "minecraft:air")).collect();
                    for p in air {
                        removed += i32::from(w.restore_block(p, "minecraft:air", &[]));
                    }
                }
            }
        }
        Ok::<_, Box<Text>>(removed)
    })?;
    say(host, tr!("message.foundry_settlements.repair_damaged", "Damaged %s blocks.", removed));
    Ok(removed)
}

#[cfg(test)]
#[path = "damage_tests.rs"]
mod tests;
