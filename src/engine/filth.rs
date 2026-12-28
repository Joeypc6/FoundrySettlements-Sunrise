//! FILTH (FL1), engine side: the filth block's states, `/foundry filth ...`, the Jade line, and the stubs the
//! later slices fill (the random tick: FL5; the death and explosion queues: FL2).

use super::commands::{Answer, int, player_of, with_view, word};
use super::lang::{lit, text};
use crate::core::camp::Camp;
use crate::core::filth::{BLOCK, Kind, OLD_BLOOD, OLD_VOMIT, QUEUE_MAX, Walker, is_blood_pool, rubble_slow};
use crate::core::room_info::cleanliness_line;
use crate::core::{Line, Pos, Reason, World, poison};
use crate::line;
use crate::{tr, trx};
use mod_api::*;
use std::collections::{HashSet, VecDeque};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// The filth a block state holds: the filth block's `kind` and `level`, an old decal one level thick.
pub fn read(host: &dyn Host, state: BlockState, id: &str) -> Option<(Kind, u8)> {
    match id {
        OLD_BLOOD => Some((Kind::Blood, 1)),
        OLD_VOMIT => Some((Kind::Vomit, 1)),
        BLOCK => {
            let states = host.block_states();
            let meta = states.metadata()?;
            let kind = state.property(&*meta, "kind").ok().flatten().and_then(|k| Kind::from_key(&k.to_string()))?;
            let level = state.property(&*meta, "level").ok().flatten().and_then(|l| l.to_string().parse().ok())?;
            Some((kind, level))
        }
        _ => None,
    }
}

/// Sets the filth block at `p` over air or other filth, or removes the filth there.
pub fn write(host: &mut dyn ServerHost, level: LevelRef, p: Pos, filth: Option<(Kind, u8)>) -> Result<(), Reason> {
    let refused = |why: &str| Reason::Refused(why.into());
    let old = level.block_state(&*host, p).ok_or(Reason::Unloaded)?;
    let here = old.block().id(&*host).and_then(|id| read(&*host, old, id));
    if here.is_none() && (filth.is_none() || host.block_states().is_air(old) != Some(true)) {
        return Err(refused("not filth"));
    }
    let next = {
        let states = host.block_states();
        let meta = states.metadata().ok_or_else(|| refused("no block states"))?;
        match filth {
            None => meta.key("minecraft:air").and_then(|k| meta.default_state(k).ok()),
            Some((kind, thickness)) => meta
                .key(BLOCK)
                .and_then(|k| meta.default_state(k).ok())
                .and_then(|s| meta.with(s, "kind", kind.key()).ok())
                .and_then(|s| meta.with(s, "level", &thickness.clamp(1, 5).to_string()).ok()),
        }
        .ok_or_else(|| refused("unknown block"))?
    };
    if next == old {
        return Ok(());
    }
    match level.set_block(host, p, next, BlockUpdateFlags::CLIENTS) {
        Ok(true) => Ok(()),
        _ => Err(refused("decal refused")),
    }
}

/// Average ticks between vanilla random ticks on one block at `random_tick_speed` 3.
pub const RANDOM_TICK_MEAN: f32 = 1365.0;
pub const TICKS_PER_DAY: f32 = 24_000.0;

/// What one weathering step does to a filth cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Stay,
    Thin(u8),
    Remove,
}

/// Per-random-tick removal chance for unsheltered filth when not washed by rain.
pub fn decay_probability(kind: Kind) -> f32 {
    RANDOM_TICK_MEAN / (kind.def().days * TICKS_PER_DAY)
}

/// Pure weathering step for a filth cell at `(kind, level)`.
pub fn weather_step(kind: Kind, level: u8, sheltered: bool, raining: bool, roll: f32) -> Weather {
    if sheltered {
        return Weather::Stay;
    }
    if raining && kind.def().rain {
        return if level <= 1 { Weather::Remove } else { Weather::Thin(level - 1) };
    }
    if roll < decay_probability(kind) { Weather::Remove } else { Weather::Stay }
}

/// Lock-free snapshot of sheltered spaces (rooms and finished buildings) and `filth_weathering`.
#[derive(Clone, Debug)]
struct Shelter {
    enabled: bool,
    stamp: (bool, usize, usize, usize, usize, usize),
    boxes: Vec<(Pos, Pos)>,
    rooms: HashSet<Pos>,
}

impl Default for Shelter {
    fn default() -> Self {
        Self { enabled: true, stamp: (true, 0, 0, 0, 0, 0), boxes: Vec::new(), rooms: HashSet::new() }
    }
}

impl Shelter {
    fn stamp_of(camps: &[Camp], enabled: bool) -> (bool, usize, usize, usize, usize, usize) {
        let mut done = 0usize;
        let mut extra = 0usize;
        let mut rooms = 0usize;
        let mut cells = 0usize;
        for c in camps {
            done += c.orders.iter().filter(|o| o.done && !o.blueprint.parts.is_empty()).count();
            extra += c.rt.rooms.extra.len();
            rooms += c.rt.rooms.rooms.len();
            cells += c.rt.rooms.rooms.iter().map(|r| r.cells.len()).sum::<usize>();
        }
        (enabled, camps.len(), done, extra, rooms, cells)
    }

    fn of(camps: &[Camp], enabled: bool) -> Self {
        let stamp = Self::stamp_of(camps, enabled);
        let mut boxes = Vec::new();
        let mut rooms = HashSet::new();
        for c in camps {
            for o in c.orders.iter().filter(|o| o.done && !o.blueprint.parts.is_empty()) {
                boxes.push(o.bounds());
            }
            for b in &c.rt.rooms.extra {
                boxes.push(b.bounds);
            }
            for r in &c.rt.rooms.rooms {
                rooms.extend(r.cells.iter().copied());
            }
        }
        Self { enabled, stamp, boxes, rooms }
    }

    fn contains(&self, p: Pos) -> bool {
        self.rooms.contains(&p) || self.boxes.iter().any(|&(lo, hi)| (0..3).all(|k| lo[k] <= p[k] && p[k] <= hi[k]))
    }
}

static SHELTER: RwLock<Option<Arc<Shelter>>> = RwLock::new(None);
// Fallback queue if `remove_block` inside `random_tick` ever declines.
static WEATHER_REMOVALS: Mutex<VecDeque<Pos>> = Mutex::new(VecDeque::new());

/// Publishes the sheltered-spaces snapshot for `FilthPart::random_tick` (called from `level_tick`).
pub fn publish(camps: &[Camp], weathering: bool) {
    let stamp = Shelter::stamp_of(camps, weathering);
    if SHELTER.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.stamp == stamp) {
        return;
    }
    let next = Arc::new(Shelter::of(camps, weathering));
    *SHELTER.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
}

pub fn reset() {
    forget_species();
    *SHELTER.write().unwrap_or_else(|e| e.into_inner()) = None;
    WEATHER_REMOVALS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    take_deaths();
    take_explosions();
    take_combat_hits();
}

fn shelter_snapshot() -> Arc<Shelter> {
    SHELTER.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| Arc::new(Shelter::default()))
}

fn parse_state_string(s: &str) -> Option<(Kind, u8)> {
    let inner = s.split_once('[')?.1.strip_suffix(']')?;
    let mut kind = None;
    let mut level = None;
    for pair in inner.split(',') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        match k.trim() {
            "kind" => kind = Kind::from_key(v.trim()),
            "level" => level = v.trim().parse().ok(),
            _ => {}
        }
    }
    Some((kind?, level?))
}

/// The filth block's part.
pub struct FilthPart;

#[mod_api::sunrise_part]
impl BlockPart for FilthPart {
    /// Always taken: the snow template's own random tick would melt the filth in light. Touches no state.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let shelter = shelter_snapshot();
        if !shelter.enabled {
            return Flow::Cancel;
        }
        let Some(serialized) = level.state_string(event.state) else { return Flow::Cancel };
        let Some((kind, thickness)) = parse_state_string(&serialized) else { return Flow::Cancel };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if shelter.contains(pos) {
            return Flow::Cancel;
        }
        let raining = level.is_raining_at(pos);
        let roll = if raining && kind.def().rain { 1.0 } else { level.with_random(|rng| rng.next_float()).unwrap_or(1.0) };
        match weather_step(kind, thickness, false, raining, roll) {
            Weather::Stay => {}
            Weather::Thin(next) => {
                let _ = level.set_block_property(pos, "level", &next.to_string(), BlockUpdateFlags::CLIENTS);
            }
            Weather::Remove => {
                if !level.remove_block(pos, false) {
                    push(&WEATHER_REMOVALS, QUEUE_MAX, pos);
                }
            }
        }
        Flow::Cancel
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    r.block_part(key, FilthPart);
}

/// FILTH-FL3: how often rubble underfoot is looked at.
pub const SLOW_EVERY: u64 = 5;
const SPEED: &str = "minecraft:movement_speed";
const RUBBLE_MODIFIER: &str = "foundry_settlements:rubble";

/// Gives `entity` the speed modifier `name` at `want` (0: none), writing only when it differs from what it has.
pub(super) fn set_speed_modifier(host: &mut dyn ServerHost, entity: EntityRef, name: &str, want: f64) {
    let Some(living) = host.living(entity) else { return };
    let mut has = 0.0;
    // Read from the entity, not remembered: the modifier is transient and goes with a reload or a relog.
    let _ = living.visit_attribute_modifiers(&*host, SPEED, &mut |m| {
        if m.id == name {
            has = m.amount;
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if (has - want).abs() < 1e-9 {
        return;
    }
    let Ok(id) = Identifier::parse(name) else { return };
    if want == 0.0 {
        living.remove_attribute_modifier(host, SPEED, &id);
    } else {
        living.replace_attribute_modifier(host, SPEED, AttributeModifier::new(id, want, AttributeOperation::AddMultipliedTotal), ModifierLifetime::Transient);
    }
}

/// What the rubble in the entity's feet cell takes off its speed.
fn underfoot(host: &dyn ServerHost, level: LevelRef, who: Walker, entity: EntityRef) -> f64 {
    let Some(at) = entity.position(host) else { return 0.0 };
    // A hair up, so a floor a little lower than a block (a path) still reads the cell above it.
    let cell = [at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32];
    let Some(state) = level.block_state(host, cell) else { return 0.0 };
    rubble_slow(who, state.block().id(host).and_then(|id| read(host, state, id)))
}

/// Server only: every [`SLOW_EVERY`] ticks, each online player and each colonist walks slower in rubble.
/// Called after the tick has let go of the state; the attribute writes run no hook of this mod.
pub fn slow_pass(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    for pos in drain(&WEATHER_REMOVALS) {
        let _ = write(host, level, pos, None);
    }
    if time % SLOW_EVERY != 0 {
        return;
    }
    let Some((players_too, colonists)) = super::state::try_with_state(|s| {
        (s.rules.rubble_slows_players, s.camps.iter().flat_map(|c| c.colonists.iter().map(|c| c.uuid)).collect::<Vec<_>>())
    }) else {
        return;
    };
    for p in host.players().server_players() {
        // A player gone to another dimension, or the rule turned off, loses the modifier.
        let who = Walker::Player { slowed: players_too };
        let Some(body) = p.body(&*host) else { continue };
        let want = if p.level(&*host) == Some(level) { underfoot(&*host, level, who, body.entity()) } else { 0.0 };
        set_speed_modifier(host, body.entity(), RUBBLE_MODIFIER, want);
    }
    for uuid in colonists {
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
        let want = underfoot(&*host, level, Walker::Colonist, e);
        set_speed_modifier(host, e, RUBBLE_MODIFIER, want);
    }
}

/// Deaths and explosions waiting for the tick (FL2 drains them): their hooks fire under the state lock and
/// must not take it. Their own queues, so a mob farm can't crowd out `state::defer`.
pub const DEATHS_MAX: usize = 64;
pub const EXPLOSIONS_MAX: usize = 16;
pub const CELLS_PER_EXPLOSION: usize = 8;
pub const COMBAT_HITS_MAX: usize = 128;
static DEATHS: Mutex<VecDeque<(String, Pos)>> = Mutex::new(VecDeque::new());
static EXPLOSIONS: Mutex<VecDeque<Vec<Pos>>> = Mutex::new(VecDeque::new());
static COMBAT_HITS: Mutex<VecDeque<(u32, String, String, f32)>> = Mutex::new(VecDeque::new());

fn push<T>(queue: &Mutex<VecDeque<T>>, max: usize, item: T) {
    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < max {
        q.push_back(item);
    }
}

fn drain<T>(queue: &Mutex<VecDeque<T>>) -> Vec<T> {
    queue.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
}

pub fn note_death(kind: &str, pos: Pos) {
    push(&DEATHS, DEATHS_MAX, (kind.to_owned(), pos));
}

pub fn note_explosion(mut cells: Vec<Pos>) {
    cells.truncate(CELLS_PER_EXPLOSION);
    push(&EXPLOSIONS, EXPLOSIONS_MAX, cells);
}

pub fn take_deaths() -> Vec<(String, Pos)> {
    drain(&DEATHS)
}

pub fn take_explosions() -> Vec<Vec<Pos>> {
    drain(&EXPLOSIONS)
}

/// Queues a combat hit for blood splatter without touching `STATE` (NEW-BLOOD1).
pub fn note_combat_hit(entity_id: u32, kind: &str, damage_type: &str, amount: f32) {
    if amount <= 0.0 || !crate::core::filth_sources::combat_bleeds(kind) || !crate::core::filth_sources::bleeding_damage_type(damage_type) {
        return;
    }
    push(&COMBAT_HITS, COMBAT_HITS_MAX, (entity_id, kind.to_owned(), damage_type.to_owned(), amount));
}

pub fn take_combat_hits() -> Vec<(u32, String, String, f32)> {
    drain(&COMBAT_HITS)
}

static SPECIES_KNOWN: AtomicBool = AtomicBool::new(false);

/// Tags or data maps changed: the mod kinds are read again.
pub fn forget_species() {
    SPECIES_KNOWN.store(false, Ordering::Relaxed);
}

/// Reads what every mod's mob leaves when it bleeds, once per load, for the hooks that have no registry.
pub fn learn_species(host: &dyn Host) {
    if SPECIES_KNOWN.load(Ordering::Relaxed) {
        return;
    }
    let keys = host.entity_type_keys();
    if keys.is_empty() {
        return;
    }
    crate::core::filth_sources::forget_species();
    for key in keys {
        let Some(kind) = key.id(host).map(|n| n.as_str().to_owned()) else { continue };
        if !crate::core::animals::data::is_mod_kind(&kind) {
            continue;
        }
        let Some(category) = key.category(host) else { continue };
        let Some(body) = super::health::plan_id(host, &kind) else { continue };
        let def = super::animals::def(host, &kind);
        let traits = crate::core::filth_sources::SpeciesTraits {
            body: &body,
            flesh_group: matches!(category, MobCategory::Monster | MobCategory::Creature | MobCategory::Axolotls),
            skeleton: host.entity_type_in_tag(&kind, "minecraft:skeletons"),
            arthropod: host.entity_type_in_tag(&kind, "minecraft:arthropod"),
            mechanical: super::health::is_mechanical(host, &kind),
            pen: def.as_ref().is_some_and(|d| d.pen()),
            body_size: def.as_ref().map_or(0.0, |d| d.body_size()),
        };
        crate::core::filth_sources::note_species(&kind, crate::core::filth_sources::mod_species(traits));
    }
    SPECIES_KNOWN.store(true, Ordering::Relaxed);
}

/// Whether the raid code paints this body's blood itself. A tamed ravager is an animal like any other.
fn raider_blood(kind: &str, tamed: bool) -> bool {
    crate::core::raiders::unit_of(kind, tamed).is_some()
}

/// `living_damage_post`: captures combat hits on colonists, players and bleeding mobs without locking `STATE`.
/// Raiders have their own hit-blood path in `core::raid_fate`.
pub fn damage_post(event: &LivingDamagePostEvent<'_>) {
    if event.entity <= 0 || raider_blood(event.kind, super::animals::table::get(event.entity as u32).tamed) {
        return;
    }
    note_combat_hit(event.entity as u32, event.kind, event.source.damage_type, event.container.new_damage());
}

/// `living_death`: what an animal or monster of the overworld leaves where it dies. Takes no state.
pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    let Some((filth, _)) = crate::core::filth_sources::death_filth(event.kind) else { return };
    let Some(entity) = host.entity(event.entity) else { return };
    if entity.tags(&*host).is_some_and(|t| t.contains(super::raid_world::RAID_TAG)) {
        return;
    }
    // A small slime is a drop in itself.
    if filth == Kind::Slime && host.living(entity).and_then(|l| l.max_health(&*host)).is_none_or(|h| h <= 1.0) {
        return;
    }
    if entity.level(&*host) != host.level(super::DIMENSION) {
        return;
    }
    if let Some(at) = entity.position(&*host) {
        note_death(event.kind, crate::core::filth_sources::feet_cell(at));
    }
}

/// `explosion_detonate`: the broken cells that keep a floor under them. Takes no state.
pub fn explosion(dimension: &str, blocks: &[Pos]) {
    if dimension != super::DIMENSION {
        return;
    }
    let broken: std::collections::HashSet<Pos> = blocks.iter().copied().collect();
    let floor: Vec<Pos> = blocks.iter().copied().filter(|p| !broken.contains(&[p[0], p[1] - 1, p[2]])).take(CELLS_PER_EXPLOSION).collect();
    if !floor.is_empty() {
        note_explosion(floor);
    }
}

fn thickness_line(kind: Kind, level: u8) -> Line {
    let label = if is_blood_pool(kind, level) {
        Line::new("filth.foundry_settlements.blood_pool", "Blood pool")
    } else {
        kind.line()
    };
    line!("message.foundry_settlements.filth_jade", "%s, thickness %s", label, level)
}

/// Jade on a filth block.
#[cfg_attr(not(feature = "jade"), allow(dead_code))]
pub fn jade_line(host: &mut dyn ServerHost, pos: Pos) -> Option<Line> {
    let host: &dyn ServerHost = host;
    let level = host.level(super::DIMENSION)?;
    let state = level.block_state(host, pos)?;
    let (kind, thickness) = read(host, state, state.block().id(host)?)?;
    Some(thickness_line(kind, thickness))
}

/// The block cell the player stands in.
fn feet(host: &dyn ServerHost, source: &CommandSource) -> Result<Pos, Box<Text>> {
    let at = player_of(source)?.body(host).and_then(|body| body.entity().position(host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    // A hair up: standing on a decal's block or a path is still the cell above the floor.
    Ok([at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32])
}

fn run(host: &mut dyn ServerHost, source: &CommandSource, f: impl FnOnce(&mut Camp, &mut super::world::SunriseWorld<'_, '_>, Pos) -> Vec<Text>) -> Answer {
    let at = feet(&*host, source)?;
    with_view(host, source, |camp, w| f(camp, w, at))
}

fn kind_of(cmd: &CommandInvocation) -> Result<Kind, Box<Text>> {
    let name = word(cmd, "kind").unwrap_or_default();
    Kind::from_key(name).ok_or_else(|| {
        let all: Vec<&str> = Kind::ALL.iter().map(|k| k.key()).collect();
        Box::new(tr!("message.foundry_settlements.filth_unknown", "Filth kinds: %s", all.join(", ")))
    })
}

/// The cleanliness of the room holding `at`; `None` outdoors.
fn room_clean(camp: &mut Camp, w: &dyn World, at: Pos) -> Option<f32> {
    camp.rescan_rooms(w);
    camp.rt.rooms.room_at(at).map(|r| r.stats.cleanliness)
}

fn report(camp: &mut Camp, w: &dyn World, at: Pos) -> Vec<Text> {
    let cells = camp.filth_cells(w);
    let mut out = vec![trx!("message.foundry_settlements.filth_total", "Filth on this land: %s cells", lit(cells.len().to_string()))];
    for kind in Kind::ALL {
        let (mut n, mut levels) = (0u32, 0u32);
        for (_, k, level) in &cells {
            if *k == kind {
                n += 1;
                levels += u32::from(*level);
            }
        }
        if n > 0 {
            out.push(trx!("message.foundry_settlements.filth_row", "%s: %s cells, thickness %s", text(&kind.line()), lit(n.to_string()), lit(levels.to_string())));
        }
    }
    out.push(match room_clean(camp, w, at) {
        Some(c) => trx!("message.foundry_settlements.filth_room", "This room: cleanliness %s (%s)", lit(format!("{c:.2}")), text(&cleanliness_line(c))),
        None => tr!("message.foundry_settlements.filth_outdoors", "You are not in a room."),
    });
    out
}

pub fn commands() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry filth", 2).executes(|host, source, _| run(host, source, |camp, w, at| report(camp, w, at))),
        Command::op("foundry filth kitchen", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| {
                let clean = room_clean(camp, w, at);
                let chance = lit(format!("{:.1}", poison::p_kitchen(clean) * 100.0));
                vec![match clean {
                    Some(c) => trx!("message.foundry_settlements.filth_kitchen", "Kitchen cleanliness %s (%s): %s%% of batches poisoned", lit(format!("{c:.2}")), text(&cleanliness_line(c)), chance),
                    None => trx!("message.foundry_settlements.filth_kitchen_outdoors", "Outdoors: %s%% of batches poisoned", chance),
                }]
            })
        }),
        Command::op("foundry filth add <kind:word> <level:integer(1,5)>", 2).executes(|host, source, cmd| {
            let kind = kind_of(cmd)?;
            let level = int(cmd, "level").unwrap_or(1).clamp(1, 5) as u8;
            run(host, source, move |camp, w, at| {
                // A debug write: the `filth` rule does not stop it.
                let settings = std::mem::take(&mut camp.rt.filth.settings);
                let added = camp.add_filth(w, at, kind, level);
                camp.rt.filth.settings = settings;
                vec![if added {
                    match w.filth_at(at) {
                        Some((k, l)) => trx!("message.foundry_settlements.filth_added", "Filth added. Underfoot: %s", text(&thickness_line(k, l))),
                        None => tr!("message.foundry_settlements.filth_added_beside", "Filth added beside you."),
                    }
                } else {
                    tr!("message.foundry_settlements.filth_no_place", "No filth fits here (colony land, plain air over a solid floor).")
                }]
            })
        }),
        Command::op("foundry filth fill <kind:word>", 2).executes(|host, source, cmd| {
            let kind = kind_of(cmd)?;
            run(host, source, move |camp, w, at| {
                vec![match camp.fill_filth(w, at, kind) {
                    Some(n) => trx!("message.foundry_settlements.filth_filled", "%s on %s floor cells", text(&kind.line()), lit(n.to_string())),
                    None => tr!("message.foundry_settlements.filth_outdoors", "You are not in a room."),
                }]
            })
        }),
        Command::op("foundry filth clear", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| vec![trx!("message.foundry_settlements.filth_cleared", "Cleared %s filth cells", lit(camp.clear_filth_around(w, at).to_string()))])
        }),
        Command::op("foundry filth weather", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| vec![trx!("message.foundry_settlements.filth_weathered", "Weathering changed %s filth cells", lit(weather_around(camp, w, at).to_string()))])
        }),
    ]
}

fn weather_roll(p: Pos, time: u64) -> f32 {
    let mut x = time
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((p[0] as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add((p[1] as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
        .wrapping_add((p[2] as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    ((x >> 40) as f32) / ((1u64 << 24) as f32)
}

/// One weathering step on every filth cell within 8 blocks of `at`; returns how many cells changed.
fn weather_around(camp: &mut Camp, w: &mut dyn World, at: Pos) -> u32 {
    camp.rescan_rooms(w);
    let shelter = Shelter::of(std::slice::from_ref(camp), true);
    let time = w.time();
    let mut changed = 0u32;
    for x in -8..=8 {
        for z in -8..=8 {
            for y in -2..=2 {
                let p = [at[0] + x, at[1] + y, at[2] + z];
                let Some((kind, thickness)) = w.filth_at(p) else { continue };
                let sheltered = shelter.contains(p);
                let sky = w.weather(p);
                let raining = sky.raining && sky.precipitation && sky.temperature >= 0.15 && w.open_sky(p);
                match weather_step(kind, thickness, sheltered, raining, weather_roll(p, time)) {
                    Weather::Stay => {}
                    Weather::Thin(next) => {
                        if w.set_filth(p, Some((kind, next))).is_ok() {
                            changed += 1;
                        }
                    }
                    Weather::Remove => {
                        if camp.clear_filth(w, p) {
                            changed += 1;
                        }
                    }
                }
            }
        }
    }
    if changed > 0 {
        camp.rescan_rooms(w);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recreation::Weather as SkyWeather;

    #[test]
    fn a_tamed_ravager_bleeds_as_other_animals_do() {
        let ravager = "minecraft:ravager";
        assert!(!raider_blood(ravager, true) && crate::core::filth_sources::combat_bleeds(ravager));
        assert!(raider_blood(ravager, false), "a raid's ravager is painted by the raid code");
        assert!(!raider_blood("minecraft:cow", false));
    }
    use crate::core::rooms::pasted_bounds;
    use crate::core::{BlockView, ColonistId, Counts, Face, Vec3};
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestWorld {
        time: u64,
        raining: bool,
        blocks: HashMap<Pos, BlockView>,
        filth: HashMap<Pos, (Kind, u8)>,
    }

    impl TestWorld {
        fn solid(&mut self, p: Pos, id: &str) {
            self.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
        }
    }

    impl World for TestWorld {
        fn time(&self) -> u64 { self.time }
        fn is_night(&self) -> bool { false }
        fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> { None }
        fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
        fn stop(&mut self, _c: ColonistId) {}
        fn block(&self, p: Pos) -> BlockView {
            if let Some((k, _)) = self.filth.get(&p) {
                return BlockView::Block { id: k.id().into(), mature: false };
            }
            self.blocks.get(&p).cloned().unwrap_or(BlockView::Air)
        }
        fn filth_at(&self, p: Pos) -> Option<(Kind, u8)> { self.filth.get(&p).copied() }
        fn set_filth(&mut self, p: Pos, filth: Option<(Kind, u8)>) -> Result<(), Reason> {
            match filth {
                Some(f) => { self.filth.insert(p, f); }
                None => { self.filth.remove(&p); }
            }
            Ok(())
        }
        fn weather(&self, _p: Pos) -> SkyWeather {
            SkyWeather { temperature: 0.8, precipitation: true, raining: self.raining }
        }
        fn open_sky(&self, p: Pos) -> bool {
            !(p[1] + 1..p[1] + 10).any(|y| matches!(self.blocks.get(&[p[0], y, p[2]]), Some(BlockView::Block { .. })))
        }
        fn container(&self, _p: Pos) -> Option<Counts> { None }
        fn cargo(&self, _c: ColonistId) -> Counts { Counts::default() }
        fn take(&mut self, _c: ColonistId, _f: Pos, _fa: Face, _i: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
        fn put(&mut self, _c: ColonistId, _t: Pos, _fa: Face, _i: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
        fn place(&mut self, _c: ColonistId, _p: Pos, _i: &str, _y: Option<f32>, _pr: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
        fn harvest(&mut self, _c: ColonistId, _p: Pos) -> Result<(), Reason> { Ok(()) }
        fn use_on(&mut self, _c: ColonistId, _p: Pos, _i: &str) -> Result<(), Reason> { Ok(()) }
        fn eat(&mut self, _c: ColonistId, _i: &str) -> Result<u32, Reason> { Ok(0) }
        fn sleep(&mut self, _c: ColonistId, _b: Option<Pos>) -> Result<(), Reason> { Ok(()) }
    }

    #[test]
    fn sheltered_filth_never_weathers() {
        for kind in Kind::ALL {
            for level in 1..=kind.def().max {
                assert_eq!(weather_step(kind, level, true, true, 0.0), Weather::Stay, "{kind:?} {level}");
                assert_eq!(weather_step(kind, level, true, false, 0.0), Weather::Stay, "{kind:?} {level}");
            }
        }
    }

    #[test]
    fn rain_thins_and_removes_only_washing_kinds() {
        for kind in Kind::ALL {
            if kind.def().rain {
                assert_eq!(weather_step(kind, 1, false, true, 1.0), Weather::Remove, "{kind:?}");
                if kind.def().max > 1 {
                    assert_eq!(weather_step(kind, 5, false, true, 1.0), Weather::Thin(4), "{kind:?}");
                }
            } else {
                assert_eq!(weather_step(kind, 1, false, true, 0.5), Weather::Stay, "{kind:?}");
                assert_eq!(weather_step(kind, 5, false, true, 0.5), Weather::Stay, "{kind:?}");
            }
        }
    }

    #[test]
    fn decay_probability_matches_table_mean_days() {
        for kind in Kind::ALL {
            let expected = 1365.0 / (kind.def().days * 24_000.0);
            assert!((decay_probability(kind) - expected).abs() < 1e-8, "{kind:?}");
            assert_eq!(weather_step(kind, 3, false, false, expected * 0.5), Weather::Remove, "{kind:?}");
            assert_eq!(weather_step(kind, 3, false, false, expected * 1.5), Weather::Stay, "{kind:?}");
        }
        assert!(decay_probability(Kind::Ash) > decay_probability(Kind::Blood));
        assert!(decay_probability(Kind::Blood) > decay_probability(Kind::Dirt));
    }

    #[test]
    fn parse_state_string_reads_kind_and_level() {
        assert_eq!(parse_state_string("foundry_settlements:filth[kind=blood,layers=1,level=3]"), Some((Kind::Blood, 3)));
        assert_eq!(parse_state_string("foundry_settlements:filth[kind=insect_blood,level=5]"), Some((Kind::InsectBlood, 5)));
        assert_eq!(parse_state_string("minecraft:air"), None);
    }

    #[test]
    fn shelter_snapshot_tracks_buildings_rooms_and_rule() {
        let mut camp = Camp::new(1, "Shelter", [0, 64, 0]);
        let mut offsets = Vec::new();
        for x in 0..5 {
            for z in 0..5 {
                for y in 0..4 {
                    offsets.push([x, y, z]);
                }
            }
        }
        let bounds = pasted_bounds(&offsets, [0, 63, 0], 0);
        camp.note_pasted(bounds, 100);
        let shelter = Shelter::of(&[camp], false);
        assert!(!shelter.enabled);
        assert!(shelter.contains([2, 64, 2]));
        assert!(!shelter.contains([10, 64, 10]));
    }

    #[test]
    fn weather_command_washes_outdoor_blood_and_spares_ash_and_indoor_blood() {
        let mut m = TestWorld { time: 10_000, raining: true, ..Default::default() };
        for x in -12..=12 {
            for z in -12..=12 {
                m.solid([x, 63, z], "minecraft:stone");
            }
        }
        let mut camp = Camp::new(1, "Rain", [0, 64, 0]);
        // Closed 5x5 hut around [0..5, 63..67, 0..5]; indoor cell [2, 64, 2].
        let mut offsets = Vec::new();
        for x in 0..5 {
            for z in 0..5 {
                for y in 0..4 {
                    offsets.push([x, y, z]);
                    let wall = x == 0 || x == 4 || z == 0 || z == 4 || y == 0 || y == 3;
                    if wall {
                        m.solid([x, 63 + y, z], "minecraft:oak_planks");
                    }
                }
            }
        }
        camp.note_pasted(pasted_bounds(&offsets, [0, 63, 0], 0), m.time);
        camp.rescan_rooms(&m);
        let indoor_blood = [2, 64, 2];
        let outdoor_blood = [7, 64, 2];
        let outdoor_ash = [7, 64, 4];
        assert!(camp.add_filth(&mut m, indoor_blood, Kind::Blood, 1));
        assert!(camp.add_filth(&mut m, outdoor_blood, Kind::Blood, 1));
        assert!(camp.add_filth(&mut m, outdoor_ash, Kind::Ash, 1));
        let changed = weather_around(&mut camp, &mut m, [5, 64, 2]);
        assert_eq!(changed, 1);
        assert_eq!(m.filth_at(outdoor_blood), None, "outdoor blood washed away");
        assert_eq!(m.filth_at(outdoor_ash), Some((Kind::Ash, 1)), "outdoor ash stays in rain");
        assert_eq!(m.filth_at(indoor_blood), Some((Kind::Blood, 1)), "indoor blood is sheltered");
    }
}
