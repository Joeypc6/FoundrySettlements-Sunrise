use super::state::{CODEC, State};
use super::world::SunriseWorld;
use crate::core::Pos;
use crate::core::lava_flow::volcanic_biome;
use crate::core::river_flood::{self, FloodProbe, FloodRecord, Fluid};
use mod_api::client::fog::FogType;
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::{Mutex, Once, OnceLock};

const ATTACHMENT: &str = "foundry_settlements:event_fluids";
const FLOOD_WATER: &str = "foundry_settlements:flood_water";
const EVENT_LAVA: &str = "foundry_settlements:event_lava";
const RUNNING_WATER: &str = "foundry_settlements:flowing_flood_water";
const RUNNING_LAVA: &str = "foundry_settlements:flowing_event_lava";
const GROUND_COVER: [&str; 3] = [
    "minecraft:short_grass",
    "minecraft:fern",
    "minecraft:dead_bush",
];
const STEP: usize = 4;
/// Ticks between two looks at the same event fluid block; the wait is saved with its chunk.
const CHECK_TICKS: i32 = 600;
const MAX_STRAYS: usize = 4096;
/// Flood water slows as deep water does.
const WADING: f32 = 0.5;
/// How long the game's own lava sets something on fire.
const BURN_TICKS: i32 = 300;

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
/// Event fluid blocks to look at in the next level tick. Never held across a host call.
static STRAYS: Mutex<VecDeque<Pos>> = Mutex::new(VecDeque::new());

struct EventFluid {
    fluid: Fluid,
    block: BlockKey,
}

fn at(p: BlockPos) -> Pos {
    [p.x, p.y, p.z]
}

/// The eighths of fluid in a fluid block's `state`, by its written form: the contact hook's level cannot look up fluids.
fn eighths(state: &str) -> u8 {
    let level = state
        .split_once("level=")
        .and_then(|(_, rest)| rest.split([',', ']']).next()?.parse::<u8>().ok());
    match level {
        Some(level @ 1..=7) => 8 - level,
        _ => 8,
    }
}

/// Whether something with its feet at `feet` reaches into `amount` eighths of fluid in the block at `y`.
fn touches(feet: f64, y: i32, amount: u8) -> bool {
    feet < f64::from(y) + f64::from(amount) / 9.0
}

/// The parts of the two fluid blocks touch no state.
#[mod_api::sunrise_part]
impl BlockPart for EventFluid {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        level.schedule_block_tick(at(event.pos), self.block, CHECK_TICKS);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = at(event.pos);
        if event.dimension != LevelDimension::Overworld {
            // No event runs there.
            if let Some(air) = level.block_state_id("minecraft:air") {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                level.set_block(pos, air, flags);
            }
            return Flow::Cancel;
        }
        if self.fluid == Fluid::Lava {
            // Lava that ran dries when its source is gone, even if that was in another chunk.
            level.schedule_fluid_tick(pos, RUNNING_LAVA, 1);
        }
        look_at(pos);
        level.schedule_block_tick(pos, self.block, CHECK_TICKS);
        Flow::Cancel
    }

    fn entity_inside(&self, level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if self.fluid == Fluid::Water {
            event.apply(InsideEffect::Extinguish);
            return;
        }
        event.apply(InsideEffect::ClearFreeze);
        let y = event.pos.y;
        let amount = level.state_string(event.state).map_or(8, |s| eighths(&s));
        event.run_after(InsideEffect::LavaIgnite, move |entity| {
            if touches(entity.bounding_box()[0][1], y, amount) {
                entity.set_remaining_fire_ticks(entity.fire_ticks().max(BURN_TICKS));
                entity.hurt("minecraft:lava", 4.0);
            }
        });
    }

    fn block_speed_factor(&self, _context: &dyn LoopContext, event: &mut BlockSpeedFactorEvent) {
        event.factor = WADING;
    }

    fn block_path_type(
        &self,
        _level: &dyn LevelHost,
        _event: &mut BlockPathTypeEvent,
    ) -> Option<PathType> {
        (self.fluid == Fluid::Lava).then_some(PathType::Lava)
    }
}

pub fn register(r: &mut dyn Registrar) {
    for (id, fluid) in [(FLOOD_WATER, Fluid::Water), (EVENT_LAVA, Fluid::Lava)] {
        let block = r.block_key(id);
        r.block_part(block, EventFluid { fluid, block });
    }
    match r.register_attachment_type(
        AttachmentDescriptor::new(ATTACHMENT, Compound::new).serialize(CODEC),
    ) {
        Ok(key) => {
            let _ = SAVED.set(key);
        }
        Err(e) => log::error!("foundry: no floods or lava flows, their record is refused: {e:?}"),
    }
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
    let camps = state.loaded.then_some(&mut state.camps[..]);
    if river_flood::fluid_step(&mut w, camps, time) {
        state.dirty = true;
    }
}

/// Has the next level tick compare an event fluid block with its chunk's record.
pub(crate) fn look_at(pos: Pos) {
    let mut strays = STRAYS.lock().unwrap_or_else(|e| e.into_inner());
    if strays.len() < MAX_STRAYS {
        strays.push_back(pos);
    }
}

pub fn strays(max: usize) -> Vec<Pos> {
    let mut strays = STRAYS.lock().unwrap_or_else(|e| e.into_inner());
    let n = strays.len().min(max);
    strays.drain(..n).collect()
}

/// Whether an event's fluid may run into a block, None for any other fluid; `to` is None for air.
/// Flood water stands still; event lava stays at its height and takes nothing but ground cover.
fn may_run(fluid: &str, direction: Direction, to: Option<&str>) -> Option<bool> {
    match fluid {
        FLOOD_WATER | RUNNING_WATER => Some(false),
        EVENT_LAVA | RUNNING_LAVA => Some(
            !matches!(direction, Direction::Down)
                && to.is_none_or(|id| id == EVENT_LAVA || GROUND_COVER.contains(&id)),
        ),
        _ => None,
    }
}

/// `Hooks::fluid_passage` (server).
pub fn fluid_passage(level: &dyn LevelHost, event: &mut FluidPassageEvent<'_>) {
    let air = level.block_states().is_air(event.to_state) == Some(true);
    let to = (!air).then(|| level.state_block(event.to_state).unwrap_or_default());
    if let Some(runs) = may_run(event.fluid, event.direction, to) {
        event.passes &= runs;
    }
}

/// `Hooks::register_fluid_models` (client).
pub fn fluid_models(event: &mut RegisterFluidModelsEvent<'_>) {
    let mut lava = FluidModel::default();
    lava.fluid = EVENT_LAVA.to_owned();
    lava.flowing = Some("minecraft:block/lava_flow".to_owned());
    event.register(lava);
}

/// `Hooks::camera_submersion` (client): the fog of the game's own fluids.
pub fn camera_submersion(host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>) {
    if *event.fog_type != FogType::Atmospheric {
        return;
    }
    let h: &dyn Host = host;
    let pos = event.camera.map(|v| v.floor() as i32);
    let state = host
        .local_player()
        .and_then(|p| p.level(h))
        .and_then(|level| level.block_state(h, pos));
    let Some(state) = state else { return };
    let fog = match state.block().id(h) {
        Some(FLOOD_WATER) => FogType::Water,
        Some(EVENT_LAVA) => FogType::Lava,
        _ => return,
    };
    let depth = 8 - flow_level(h, state).unwrap_or(0).min(7);
    if event.camera[1] - f64::from(pos[1]) < f64::from(depth) / 9.0 {
        *event.fog_type = fog;
    }
}

/// A fluid block's `level`: 0 for a source.
fn flow_level(host: &dyn Host, state: BlockState) -> Option<u8> {
    let meta = host.block_states().metadata()?;
    state.property(&*meta, "level").ok()??.parse().ok()
}

/// One bad record must not fill the log every tick.
fn unreadable(e: &dyn std::fmt::Display) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| log::error!("foundry: an event fluid record can't be read: {e}"));
}

/// Says once for each chunk that its record is of no use.
fn broken(chunk: [i32; 2], e: &str) {
    static SAID: Mutex<BTreeSet<[i32; 2]>> = Mutex::new(BTreeSet::new());
    if SAID.lock().unwrap_or_else(|e| e.into_inner()).insert(chunk) {
        log::error!(
            "foundry: the event fluid record of chunk {chunk:?} can't be read; it is kept, and the event fluids there are left alone: {e}"
        );
    }
}

/// The loaded chunks whose record has something due.
pub fn chunks(host: &dyn Host, now: u64) -> Vec<[i32; 2]> {
    let mut due = Vec::new();
    let Some(key) = SAVED.get() else { return due };
    let query = match AttachmentQueries::query(host, key) {
        Ok(query) => query,
        Err(e) => {
            unreadable(&AttachmentRowError::Value(e));
            return due;
        }
    };
    let mut rows = query.iter();
    loop {
        let row = match rows.try_next() {
            Ok(Some(row)) => row,
            Ok(None) => return due,
            // Only this row is passed over; its chunk is tried again.
            Err(e @ AttachmentRowError::Value(_)) => {
                unreadable(&e);
                continue;
            }
            Err(e) => {
                unreadable(&e);
                return due;
            }
        };
        let AttachmentHolder::Chunk(chunk) = row.holder else {
            continue;
        };
        let next = host
            .attachment_read_scope()
            .and_then(|scope| row.with_value(scope, next_of));
        match next {
            Ok(next) if next <= now => due.push(chunk.pos()),
            Ok(_) => {}
            Err(e) => unreadable(&e),
        }
    }
}

/// When a chunk is due; without that time its record says so, and a broken one never is.
fn next_of(data: &Compound) -> u64 {
    match data.get(&JavaString::from("next")) {
        Some(Tag::Long(next)) => u64::try_from(*next).unwrap_or(0),
        _ => decode(Some(data)).map_or(u64::MAX, |record| record.next()),
    }
}

/// A chunk's saved record, empty when it has none; an error when it has a broken one.
fn decode(data: Option<&Compound>) -> Result<FloodRecord, String> {
    let Some(data) = data else {
        return Ok(FloodRecord::default());
    };
    match data.get(&JavaString::from("json")) {
        Some(Tag::ByteArray(json)) => {
            ::serde_json::from_slice(json.as_slice()).map_err(|e| e.to_string())
        }
        _ => Err("its text is missing".to_owned()),
    }
}

fn encode(record: &FloodRecord) -> Option<Compound> {
    let json = ::serde_json::to_vec(record).ok()?;
    let next = i64::try_from(record.next()).unwrap_or(i64::MAX);
    let mut out = Compound::new();
    out.insert(JavaString::from("next"), Tag::Long(next));
    out.insert(JavaString::from("json"), Tag::ByteArray(json));
    Some(out)
}

/// A chunk's record, None when it can't be read.
fn read(
    key: &AttachmentKey<Compound>,
    host: &mut dyn ServerHost,
    chunk: [i32; 2],
) -> Option<FloodRecord> {
    key.get_existing(host, Holder::Chunk(chunk), decode)
        .unwrap_or_else(|e| Err(format!("{e:?}")))
        .map_err(|e| broken(chunk, &e))
        .ok()
}

/// A loaded chunk's record, None when it can't be read now.
pub fn record(host: &mut dyn ServerHost, level: LevelRef, chunk: [i32; 2]) -> Option<FloodRecord> {
    if !level.is_loaded(&*host, [chunk[0] << 4, 64, chunk[1] << 4]) {
        return None;
    }
    read(SAVED.get()?, host, chunk)
}

/// Saves a chunk's record with its blocks, or removes an empty one.
pub fn set_record(host: &mut dyn ServerHost, chunk: [i32; 2], record: &FloodRecord) -> bool {
    let Some(key) = SAVED.get() else { return false };
    let holder = Holder::Chunk(chunk);
    let written = if record.parts.is_empty() {
        key.remove(host, holder).map(|_| ())
    } else {
        let Some(data) = encode(record) else {
            return false;
        };
        key.set(host, holder, data)
    };
    written
        .map_err(|e| log::warn!("foundry: an event fluid record was not saved: {e:?}"))
        .is_ok()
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
        (river && probe(host, level, p) == FloodProbe::Water).then_some(p)
    })
}

pub fn volcanic(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    level
        .biome_at(host, p)
        .is_some_and(|b| volcanic_biome(&b.to_string()))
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
    let source = || flow_level(host, state) == Some(0);
    match state.block().id(host) {
        Some("minecraft:water") if source() => FloodProbe::Water,
        Some("minecraft:water") => FloodProbe::Stream,
        Some("minecraft:lava") if source() => FloodProbe::Lava,
        Some(FLOOD_WATER) => FloodProbe::Source(Fluid::Water),
        Some(EVENT_LAVA) if source() => FloodProbe::Source(Fluid::Lava),
        Some(EVENT_LAVA) => FloodProbe::Running,
        Some(id) if GROUND_COVER.contains(&id) => FloodProbe::Plant(id.to_owned()),
        Some(_) if states.collision_is_full_block(state) == Some(true) => FloodProbe::Solid,
        _ => FloodProbe::Keep,
    }
}

fn default_state(host: &dyn Host, id: &str) -> Option<BlockState> {
    let meta = host.block_states().metadata()?;
    meta.default_state(meta.key(id)?).ok()
}

pub fn put(host: &mut dyn ServerHost, level: LevelRef, p: Pos, fluid: Fluid) {
    let (id, flags) = match fluid {
        // The water stands still.
        Fluid::Water => (FLOOD_WATER, BlockUpdateFlags::KNOWN_SHAPE),
        Fluid::Lava => (EVENT_LAVA, BlockUpdateFlags::NEIGHBORS),
    };
    if let Some(state) = default_state(&*host, id) {
        let _ = level.set_block(host, p, state, flags | BlockUpdateFlags::CLIENTS);
    }
}

/// Takes a fluid out of a cell and leaves `leave` if that can stand there; whether it did.
pub fn clear(host: &mut dyn ServerHost, level: LevelRef, p: Pos, leave: Option<&str>) -> bool {
    let state = leave
        .and_then(|id| default_state(&*host, id))
        .filter(|&s| level.can_survive(&*host, p, s) == Ok(true))
        .or_else(|| default_state(&*host, "minecraft:air"));
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    state.is_some_and(|state| matches!(level.set_block(host, p, state, flags), Ok(true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::river_flood::{FloodCell, FloodPart};
    use mod_api::testing::{FakeHost, install_attachment_fixture};

    #[test]
    fn event_fluids_run_only_where_they_may() {
        let sides = [
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ];
        for side in sides {
            for to in [None, Some("minecraft:short_grass"), Some(EVENT_LAVA)] {
                assert_eq!(may_run(FLOOD_WATER, side, to), Some(false));
                assert_eq!(may_run(EVENT_LAVA, side, to), Some(true));
                assert_eq!(may_run(RUNNING_LAVA, side, to), Some(true));
            }
            for to in ["minecraft:torch", "minecraft:water", "minecraft:wheat", ""] {
                assert_eq!(may_run(RUNNING_LAVA, side, Some(to)), Some(false), "{to}");
            }
        }
        assert_eq!(may_run(EVENT_LAVA, Direction::Down, None), Some(false));
        assert_eq!(may_run("minecraft:water", Direction::Down, None), None);
        assert_eq!(may_run("minecraft:flowing_lava", Direction::North, None), None);
    }

    #[test]
    fn a_broken_record_is_told_from_none_and_never_due() {
        let key = install_attachment_fixture(
            "foundry_settlements",
            AttachmentDescriptor::new(ATTACHMENT, Compound::new).serialize(CODEC),
        );
        let mut host = FakeHost::new();
        let chunk = [3, -2];
        let none = read(&key, &mut host, chunk);
        assert_eq!(none, Some(FloodRecord::default()));

        let cell = FloodCell {
            pos: [50, 64, -30],
            plant: None,
            ground: None,
            due: Some(500),
        };
        let part = FloodPart {
            until: 900,
            camp: 1,
            home: [0, 64, 0],
            fluid: Fluid::Lava,
            cells: vec![cell],
        };
        let record = FloodRecord { parts: vec![part] };
        let mut good = encode(&record).unwrap();
        key.set(&mut host, Holder::Chunk(chunk), good.clone()).unwrap();
        assert_eq!(read(&key, &mut host, chunk), Some(record));
        assert_eq!(next_of(&good), 500);
        good.remove(&JavaString::from("next"));
        assert_eq!(next_of(&good), 500);

        for json in [Tag::ByteArray(b"{".to_vec()), Tag::Int(1)] {
            let mut data = Compound::new();
            data.insert(JavaString::from("json"), json);
            assert_eq!(next_of(&data), u64::MAX);
            data.insert(JavaString::from("next"), Tag::Long(500));
            key.set(&mut host, Holder::Chunk(chunk), data.clone()).unwrap();
            assert_eq!(read(&key, &mut host, chunk), None);
            let kept = key.get_existing(&mut host, Holder::Chunk(chunk), |v| v.cloned());
            assert_eq!(kept.unwrap(), Some(data));
        }
    }

    #[test]
    fn event_lava_burns_only_what_reaches_into_it() {
        // A source is 8/9 high; the last of what runs from it 2/9.
        assert!(touches(64.0, 64, 8) && touches(64.5, 64, 8) && touches(64.0, 64, 2));
        assert!(!touches(64.9, 64, 8) && !touches(64.5, 64, 2));
        assert!(!touches(64.0, 64, 0));
        assert_eq!(eighths("foundry_settlements:event_lava[level=0]"), 8);
        assert_eq!(eighths("foundry_settlements:event_lava[level=6]"), 2);
        assert_eq!(eighths("foundry_settlements:event_lava[level=8]"), 8);
        assert_eq!(eighths("foundry_settlements:event_lava"), 8);
    }
}
