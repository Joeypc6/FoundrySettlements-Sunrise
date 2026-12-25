use super::state::{CODEC, State};
use super::world::SunriseWorld;
use crate::core::Pos;
use crate::core::lava_flow::lava_step;
use crate::core::river_flood::{
    self, FloodNote, FloodProbe, FloodRecord, FloodStage, Fluid, below, chunk_of,
};
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

const ATTACHMENT: &str = "foundry_settlements:river_flood";
const GROUND_COVER: [&str; 3] = [
    "minecraft:short_grass",
    "minecraft:fern",
    "minecraft:dead_bush",
];
const ICE: [&str; 2] = ["minecraft:ice", "minecraft:frosted_ice"];
const STEP: usize = 4;
/// Block changes kept between two ticks; past it every record is compared with the world instead.
const MAX_NOTES: usize = 4096;

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
static WATCH: Mutex<Watch> = Mutex::new(Watch {
    chunks: BTreeMap::new(),
    notes: Vec::new(),
    missed: false,
});
/// Whether any loaded chunk has event water or lava, so the hooks can return early.
static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Watch {
    chunks: BTreeMap<[i32; 2], Watched>,
    notes: Vec<FloodNote>,
    missed: bool,
}

/// The record of a loaded chunk, None when the saved one can't be read.
struct Watched {
    record: Option<Arc<FloodRecord>>,
    /// The sources that are the event's own.
    wet: BTreeMap<Pos, Fluid>,
    /// Every recorded cell and the block below it.
    near: BTreeSet<Pos>,
}

impl Watched {
    fn new(record: Option<Arc<FloodRecord>>) -> Watched {
        let (mut wet, mut near) = (BTreeMap::new(), BTreeSet::new());
        for part in record.iter().flat_map(|r| &r.parts) {
            for cell in &part.cells {
                near.extend([cell.pos, below(cell.pos)]);
                if cell.stage == FloodStage::Wet {
                    wet.insert(cell.pos, part.fluid);
                }
            }
        }
        Watched { record, wet, near }
    }
}

impl Watch {
    fn note(&mut self, note: FloodNote) {
        if self.notes.len() < MAX_NOTES {
            self.notes.push(note);
        } else {
            self.missed = true;
        }
    }
}

/// Never held across a host call: the hooks below run inside our own block writes.
fn watch() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(|e| e.into_inner())
}

/// The event fluid whose source stands at `p`.
fn fluid_at(p: Pos) -> Option<Fluid> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    watch().chunks.get(&chunk_of(p))?.wet.get(&p).copied()
}

fn is_wet(p: Pos) -> bool {
    fluid_at(p) == Some(Fluid::Water)
}

pub fn register(r: &mut dyn Registrar) {
    match r.register_attachment_type(
        AttachmentDescriptor::new(ATTACHMENT, Compound::new).serialize(CODEC),
    ) {
        Ok(key) => {
            let _ = SAVED.set(key);
        }
        Err(e) => log::error!("foundry: no river floods, their record is refused: {e:?}"),
    }
}

/// The server stopped: another world may open next.
pub fn reset() {
    let mut watch = watch();
    watch.chunks.clear();
    watch.notes.clear();
    watch.missed = false;
    ACTIVE.store(false, Ordering::Relaxed);
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, time: u64) {
    let mut w = SunriseWorld {
        traversal: Default::default(),
        host: RefCell::new(&mut *host),
        level,
        entities: HashMap::new(),
        cargo: &mut state.cargo,
        known: RefCell::new(&mut state.creatures),
        uuids: HashMap::new(),
        hands: None,
        time,
        night: false,
        power: None,
    };
    let floods = river_flood::flood_step(&mut w, &mut state.camps, time);
    let lava = lava_step(&mut w, &mut state.camps, time);
    if floods || lava {
        state.dirty = true;
    }
}

/// `Hooks::block_changed` (server). Never touches `STATE`.
pub fn block_changed(level: &dyn LevelHost, event: &BlockChangedEvent) {
    if !ACTIVE.load(Ordering::Relaxed) || event.dimension != LevelDimension::Overworld {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if !watched(pos) {
        return;
    }
    let Some(meta) = level.block_states().metadata() else {
        return;
    };
    let block = meta.name(event.new.block()).unwrap_or_default().to_owned();
    let held = match fluid_at(pos) {
        Some(Fluid::Lava) => super::lava_flow::is_source(&*meta, event.new),
        _ => holds_water(&*meta, event.new),
    };
    changed(pos, held, block);
}

fn watched(p: Pos) -> bool {
    watch()
        .chunks
        .get(&chunk_of(p))
        .is_some_and(|c| c.near.contains(&p))
}

/// The state-free half of [`block_changed`].
pub(crate) fn changed(pos: Pos, held: bool, block: String) {
    watch().note(FloodNote::Changed { pos, held, block });
}

/// `Hooks::entity_place` (server): ice someone places in flood water is theirs.
pub fn entity_place(host: &dyn ServerHost, event: &EntityPlaceEvent) {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if event.cancelled || !is_wet(pos) {
        return;
    }
    let overworld = host.level(super::DIMENSION);
    let here = event.placer.is_none_or(|p| p.level(host) == overworld);
    if here && event.state.block().id(host).is_some_and(|id| ICE.contains(&id)) {
        watch().note(FloodNote::Poured(pos));
    }
}

/// `Hooks::vanilla_game_event` (server): a fluid poured into the same fluid changes no block.
pub fn game_event(event: &VanillaGameEventEvent<'_>) {
    if event.event != "minecraft:fluid_place" || event.dimension != super::DIMENSION {
        return;
    }
    let pos = event.pos.map(|v| v.floor() as i32);
    if fluid_at(pos).is_some() {
        watch().note(FloodNote::Poured(pos));
    }
}

/// `Hooks::fluid_passage` (server): flood water stands still, so it washes nothing away.
pub fn fluid_passage(event: &mut FluidPassageEvent<'_>) {
    if event.dimension == LevelDimension::Overworld
        && is_wet([event.from.x, event.from.y, event.from.z])
    {
        event.passes = false;
    }
}

/// `Hooks::create_fluid_source` (server): event water and lava make no new sources.
pub fn create_fluid_source(event: &mut CreateFluidSourceEvent) {
    if event.dimension == LevelDimension::Overworld
        && fluid_at([event.pos.x, event.pos.y, event.pos.z]).is_some()
    {
        event.can_convert = false;
    }
}

fn decode(data: &Compound) -> Option<FloodRecord> {
    let Some(Tag::ByteArray(bytes)) = data.get(&JavaString::from("json")) else {
        log::error!("foundry: a chunk's river flood record has no data");
        return None;
    };
    ::serde_json::from_slice(bytes)
        .map_err(|e| log::error!("foundry: a chunk's river flood record can't be read: {e}"))
        .ok()
}

/// The loaded chunks with a record, and whether each has to be compared with the world.
pub fn chunks(host: &dyn Host) -> Vec<([i32; 2], bool)> {
    let known: BTreeSet<[i32; 2]> = watch().chunks.keys().copied().collect();
    let (loaded, read) = match read_records(host, &known) {
        Ok(found) => found,
        Err(e) => {
            log::warn!("foundry: river flood records not read, tried again: {e}");
            return Vec::new();
        }
    };
    let mut watch = watch();
    let missed = std::mem::take(&mut watch.missed);
    watch.chunks.retain(|chunk, _| loaded.contains(chunk));
    watch.chunks.extend(read);
    ACTIVE.store(!watch.chunks.is_empty(), Ordering::Relaxed);
    loaded
        .into_iter()
        .map(|chunk| (chunk, missed || !known.contains(&chunk)))
        .collect()
}

type Records = (BTreeSet<[i32; 2]>, Vec<([i32; 2], Watched)>);

fn read_records(host: &dyn Host, known: &BTreeSet<[i32; 2]>) -> Result<Records, AttachmentRowError> {
    let (mut loaded, mut read) = (BTreeSet::new(), Vec::new());
    let Some(key) = SAVED.get() else {
        return Ok((loaded, read));
    };
    let query = AttachmentQueries::query(host, key).map_err(AttachmentRowError::Value)?;
    let mut rows = query.iter();
    while let Some(row) = rows.try_next()? {
        let AttachmentHolder::Chunk(chunk) = row.holder else {
            continue;
        };
        let chunk = chunk.pos();
        loaded.insert(chunk);
        if !known.contains(&chunk) {
            let record = row.with_value(host.attachment_read_scope()?, decode)?;
            read.push((chunk, Watched::new(record.map(Arc::new))));
        }
    }
    Ok((loaded, read))
}

pub fn record(chunk: [i32; 2]) -> Option<Arc<FloodRecord>> {
    watch().chunks.get(&chunk)?.record.clone()
}

/// Saves a chunk's record with its blocks, or removes an empty one.
pub fn set_record(host: &mut dyn ServerHost, chunk: [i32; 2], record: FloodRecord) -> bool {
    let Some(key) = SAVED.get() else { return false };
    if watch()
        .chunks
        .get(&chunk)
        .is_some_and(|c| c.record.is_none())
    {
        return false;
    }
    let holder = Holder::Chunk(chunk);
    let empty = record.parts.is_empty();
    let written = if empty {
        key.remove(host, holder).map(|_| ())
    } else {
        let Ok(bytes) = ::serde_json::to_vec(&record) else {
            return false;
        };
        let mut out = Compound::new();
        out.insert(JavaString::from("json"), Tag::ByteArray(bytes));
        key.set(host, holder, out)
    };
    if let Err(e) = written {
        log::warn!("foundry: a chunk's river flood record was not saved: {e:?}");
        return false;
    }
    let mut watch = watch();
    if empty {
        watch.chunks.remove(&chunk);
    } else {
        watch
            .chunks
            .insert(chunk, Watched::new(Some(Arc::new(record))));
    }
    ACTIVE.store(!watch.chunks.is_empty(), Ordering::Relaxed);
    true
}

pub fn take_notes() -> Vec<FloodNote> {
    std::mem::take(&mut watch().notes)
}

/// The nearest sampled river-biome column within `radius` whose surface is water.
pub fn river(host: &dyn Host, level: LevelRef, center: Pos, radius: i32) -> Option<Pos> {
    let mut columns = Vec::new();
    for dx in (-radius..=radius).step_by(STEP) {
        for dz in (-radius..=radius).step_by(STEP) {
            columns.push((center[0] + dx, center[2] + dz));
        }
    }
    columns.sort_by_key(|&(x, z)| (x - center[0]).pow(2) + (z - center[2]).pow(2));
    let mut tops = Vec::with_capacity(columns.len());
    let _ = level.visit_surface_heights(
        host,
        &columns,
        Heightmap::MotionBlocking,
        &mut |column, h| {
            tops.push((column, h));
            ControlFlow::Continue(())
        },
    );
    tops.into_iter().find_map(|((x, z), h)| {
        let p = [x, h? - 1, z];
        let river = level
            .biome_at(host, p)
            .is_some_and(|b| b.ends_with("river"));
        // Another flood's water is no river to flood from.
        (river && !is_wet(p) && probe(host, level, p) == FloodProbe::Water).then_some(p)
    })
}

pub fn probe(host: &dyn Host, level: LevelRef, p: Pos) -> FloodProbe {
    if !level.is_loaded(host, p) {
        return FloodProbe::Keep;
    }
    let Some(state) = level.block_state(host, p) else {
        return FloodProbe::Keep;
    };
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return FloodProbe::Air;
    }
    match state.block().id(host) {
        Some("minecraft:water") => match states.metadata() {
            Some(meta) if holds_water(&*meta, state) => FloodProbe::Water,
            Some(_) => FloodProbe::Stream,
            None => FloodProbe::Keep,
        },
        Some(id) if GROUND_COVER.contains(&id) => FloodProbe::Plant(id.to_owned()),
        Some(_) if states.collision_is_full_block(state) == Some(true) => FloodProbe::Solid,
        _ => FloodProbe::Keep,
    }
}

/// Whether a state is still the water source it once was: standing, frozen or inside a block.
fn holds_water(meta: &dyn BlockMetadata, state: BlockState) -> bool {
    let is = |name: &str, value: &str| state.property(meta, name).ok().flatten() == Some(value);
    match meta.name(state.block()) {
        Ok("minecraft:water") => is("level", "0"),
        Ok("minecraft:bubble_column") => true,
        Ok(id) => ICE.contains(&id) || is("waterlogged", "true"),
        Err(_) => false,
    }
}

pub fn held(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    level.is_loaded(host, p)
        && level.block_state(host, p).is_some_and(|state| {
            host.block_states()
                .metadata()
                .is_some_and(|meta| holds_water(&*meta, state))
        })
}

fn default_state(meta: &dyn BlockMetadata, id: &str) -> Option<BlockState> {
    meta.default_state(meta.key(id)?).ok()
}

pub fn fill(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if !matches!(
        probe(&*host, level, p),
        FloodProbe::Air | FloodProbe::Plant(_)
    ) {
        return false;
    }
    let meta = host.block_states().metadata();
    let Some(water) = meta.and_then(|meta| default_state(&*meta, "minecraft:water")) else {
        return false;
    };
    // No fluid tick: the water stands still.
    let flags = BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::KNOWN_SHAPE
        | BlockUpdateFlags::SKIP_ON_PLACE;
    matches!(level.set_block(host, p, water, flags), Ok(true))
}

/// Takes the water out of a cell and puts ground cover back; a block standing in it only dries.
pub fn drain(host: &mut dyn ServerHost, level: LevelRef, p: Pos, plant: Option<&str>) -> bool {
    if !level.is_loaded(&*host, p) {
        return false;
    }
    let Some(state) = level.block_state(&*host, p) else {
        return false;
    };
    let Some(meta) = host.block_states().metadata() else {
        return false;
    };
    if !holds_water(&*meta, state) {
        return true;
    }
    let logged = state.property(&*meta, "waterlogged").ok().flatten().is_some();
    let dry = if logged {
        state.with(&*meta, "waterlogged", "false").ok()
    } else {
        plant
            .and_then(|id| default_state(&*meta, id))
            .filter(|&s| level.can_survive(&*host, p, s) == Ok(true))
            .or_else(|| default_state(&*meta, "minecraft:air"))
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    dry.is_some_and(|dry| matches!(level.set_block(host, p, dry, flags), Ok(true)))
}
