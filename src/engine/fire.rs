//! FIRE-F2: the engine side of fire (FIRE.md sections 1, 3, 11, 12).
//!
//! - **Hooks.** `block_ignite`, `block_spread`, `block_burn` and a player's flint and steel run in the game's hot
//!   paths. They read a snapshot of the managed ground ([`refresh`], rebuilt with the claims) and push to a bounded
//!   queue that the camps' tick drains ([`take`], [`apply`]). They never touch the camps' state: both locks here are
//!   their own and are never held across a host call.
//! - **World.** What `core::World`'s fire methods do on the level (`engine/world.rs` calls these).
//! - **Looks.** Smoke drifting with the wind and the hiss of a fire put out.
//! - **Firefighting (F4).** A player's punch and water bucket, a bell rung by hand, the alarm's bells and chat.
//! - **Debug.** `/foundry fires` and `/foundry blaze ...` (op 2).

use super::state::{State, with_state};
use super::{DIMENSION, world};
use crate::core::camp::Camp;
use crate::core::fire::{self, Attached, BeatTarget, Cause, Doused, FireEvent, Footprint, owner_of};
use crate::core::fire_materials::{self as materials, FACES, offset};
use crate::core::fire_fighting::Alarm;
use crate::core::fire_weather::{self as weather, Precip};
use crate::core::{Pos, World};
use crate::{tr, trx};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

/// Vanilla's fire rule (26.3 has no `doFireTick`): fire advances within this far of a player; -1 everywhere.
const RADIUS_RULE: &str = "minecraft:fire_spread_radius_around_player";
const RADIUS_DEFAULT: i32 = 128;
/// Hook entries waiting for the tick; at the cap new ones are dropped (the fire tries again).
const QUEUE_CAP: usize = 256;
/// Smoke sends a tick for the whole world, and each fire's ticks between two.
const SMOKE_SENDS: u32 = 16;
const SMOKE_EVERY: u64 = 10;
/// From this many records an area draws every third fire.
const BIG_BLAZE: usize = 32;
/// Reach of the debug commands' look.
const LOOK: f64 = 48.0;

/// The fire odds `(ignite, burn)` Foundry's own blocks answer vanilla with (FIRE.md section 2).
const OWN_ODDS: [(&str, (i32, i32)); 13] = [
    ("hive", (30, 20)),
    ("shingles", (30, 20)),
    ("chair", (30, 20)),
    ("dining_table", (30, 20)),
    ("chess_table", (30, 20)),
    ("billiards_table", (30, 20)),
    ("poker_table", (30, 20)),
    ("game_of_ur_board", (30, 20)),
    ("horseshoe_pin", (30, 20)),
    ("sculptors_table", (30, 20)),
    ("food_trough", (30, 20)),
    ("prisoner_cot", (30, 20)),
    ("timber_frame", (5, 20)),
];

// ------------------------------------------------------------------------------------- registration

static SMOKE: OnceLock<[ParticleKey; 2]> = OnceLock::new();

/// Answers `fire_odds` for one of Foundry's blocks.
struct OwnOdds((i32, i32));

#[mod_api::sunrise_part]
impl BlockPart for OwnOdds {
    fn fire_odds(&self, _level: LevelSide, _event: &mut FireOddsEvent) -> Option<(i32, i32)> {
        Some(self.0)
    }
}

pub fn register(r: &mut dyn Registrar) {
    let _ = SMOKE.set([r.particle_key("minecraft:smoke"), r.particle_key("minecraft:large_smoke")]);
    for (name, odds) in OWN_ODDS {
        let key = r.block_key(&format!("foundry_settlements:{name}"));
        r.block_part(key, OwnOdds(odds));
    }
}

// ------------------------------------------------------------------------------------- hooks

/// What a queued entry asks the tick to do at its position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Give the vanilla fire block there a record, if it has none.
    Adopt(Cause),
    /// Vanilla fire spreading in from outside: a spark at or beside the position.
    Spark,
    /// FIRE-F4: a player punched the flames there.
    Punch,
    /// FIRE-F4: a player used a water bucket there.
    Water,
    /// FIRE-F4: a player rang the bell there.
    Bell,
}

impl Ask {
    /// Whether the entry is about vanilla fire (one a position), not a player's act.
    fn is_fire(self) -> bool {
        matches!(self, Ask::Adopt(_) | Ask::Spark)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub at: Pos,
    pub ask: Ask,
}

/// The managed ground, camp by camp.
static AREAS: RwLock<Vec<Footprint>> = RwLock::new(Vec::new());
static QUEUE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
/// FIRE-F4: the fire blocks that show a record, which a punch beats instead of breaking.
static FLAMES: RwLock<Vec<Pos>> = RwLock::new(Vec::new());

/// The snapshot the hooks read, rebuilt with the claims.
pub fn refresh(camps: &[Camp]) {
    let areas: Vec<Footprint> = camps.iter().map(Camp::fire_footprint).collect();
    let none = areas.is_empty();
    *AREAS.write().unwrap_or_else(|e| e.into_inner()) = areas;
    if none {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
        FLAMES.write().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// FIRE-F4: the snapshot of shown flames, after the camps' tick.
pub fn shown(camps: &[Camp]) {
    let flames: Vec<Pos> = camps.iter().flat_map(|c| c.fires.fires.iter().filter_map(|f| f.visual)).collect();
    *FLAMES.write().unwrap_or_else(|e| e.into_inner()) = flames;
}

pub(super) fn is_shown(p: Pos) -> bool {
    FLAMES.read().unwrap_or_else(|e| e.into_inner()).contains(&p)
}

/// Runs `f` with the snapshot and the queue, as a hook does.
pub(super) fn hooked<R>(f: impl FnOnce(&[Footprint], &mut Vec<Entry>) -> R) -> R {
    let areas = AREAS.read().unwrap_or_else(|e| e.into_inner());
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    f(&areas, &mut queue)
}

pub(super) fn managed(areas: &[Footprint], p: Pos) -> bool {
    areas.iter().any(|a| a.contains(p))
}

/// One fire entry per position (and one of each of a player's acts), at most [`QUEUE_CAP`].
fn push(queue: &mut Vec<Entry>, at: Pos, ask: Ask) {
    let same = |e: &Entry| e.at == at && (e.ask == ask || e.ask.is_fire() && ask.is_fire());
    if queue.len() < QUEUE_CAP && !queue.iter().any(same) {
        queue.push(Entry { at, ask });
    }
}

/// Fire about to be placed: in managed ground its record is made next tick; vanilla's block is the picture.
pub(super) fn on_ignite(areas: &[Footprint], queue: &mut Vec<Entry>, at: Pos, cause: &str) {
    if managed(areas, at) {
        let cause = match cause {
            "lava" => Cause::Lava,
            "lightning" => Cause::Lightning,
            _ => Cause::Adopted,
        };
        push(queue, at, Ask::Adopt(cause));
    }
}

/// Whether to cancel a spread: vanilla's fire neither spreads nor burns blocks away in or into managed ground. The
/// fire it comes from is adopted; one from outside becomes a spark at its target. Fluids are left alone.
pub(crate) fn on_spread(areas: &[Footprint], queue: &mut Vec<Entry>, kind: &str, from: Pos, to: Pos) -> bool {
    if kind != "fire" {
        return false;
    }
    let (inside, into) = (managed(areas, from), managed(areas, to));
    if inside {
        push(queue, from, Ask::Adopt(Cause::Adopted));
    } else if into {
        push(queue, to, Ask::Spark);
    }
    inside || into
}

fn at(p: BlockPos) -> Pos {
    [p.x, p.y, p.z]
}

pub fn block_ignite(event: &BlockIgniteEvent<'_>) {
    if event.dimension == LevelDimension::Overworld {
        hooked(|areas, queue| on_ignite(areas, queue, at(event.pos), event.cause));
    }
}

pub fn block_spread(event: &BlockSpreadEvent<'_>) -> Flow {
    // Fluids ask on every flow: no lock for them.
    if event.kind != "fire" || event.dimension != LevelDimension::Overworld {
        return Flow::Continue;
    }
    if hooked(|areas, queue| on_spread(areas, queue, event.kind, at(event.from), at(event.to))) { Flow::Cancel } else { Flow::Continue }
}

pub fn block_burn(event: &BlockBurnEvent) -> Flow {
    if event.dimension == LevelDimension::Overworld && hooked(|areas, _| managed(areas, at(event.pos))) { Flow::Cancel } else { Flow::Continue }
}

/// A player's flint and steel and fire charges never reach `block_ignite`: the cell they light is looked at next
/// tick. So are the cells a water bucket may pour into (FIRE-F4: out at once, even if scooped up again).
/// TODO(sunrise-org/sunrise#8296): drop the fire fallback once `block_ignite` fires for flint and steel, fire
/// charges, small fireballs and explosion fire.
pub fn right_click(host: &dyn ServerHost, event: &RightClickBlockEvent<'_>) {
    if event.click.dimension != LevelDimension::Overworld {
        return;
    }
    let Some(item) = event.click.stack.and_then(|s| s.item().id(host)) else { return };
    let (pos, target) = (event.click.pos, offset(event.click.pos, event.click.hit.face));
    match item {
        "minecraft:flint_and_steel" | "minecraft:fire_charge" => hooked(|areas, queue| on_ignite(areas, queue, target, "flint_and_steel")),
        "minecraft:water_bucket" => hooked(|areas, queue| {
            on_water(areas, queue, pos);
            on_water(areas, queue, target);
        }),
        _ => {}
    }
}

/// FIRE-F4: a water bucket used at `at`.
pub(super) fn on_water(areas: &[Footprint], queue: &mut Vec<Entry>, at: Pos) {
    if managed(areas, at) {
        push(queue, at, Ask::Water);
    }
}

/// FIRE-F4: a punch on the shown flame at `at`: whether to take the click (the block stays until the record's fire
/// is out, instead of coming back at its next pass).
pub(super) fn on_punch(areas: &[Footprint], queue: &mut Vec<Entry>, at: Pos) -> bool {
    let ours = managed(areas, at) && is_shown(at);
    if ours {
        push(queue, at, Ask::Punch);
    }
    ours
}

/// FIRE-F4: a player rang the bell at `at`.
pub(super) fn on_bell(areas: &[Footprint], queue: &mut Vec<Entry>, at: Pos, by_player: bool) {
    if by_player && managed(areas, at) {
        push(queue, at, Ask::Bell);
    }
}

/// FIRE-F4: `left_click_block`. Any player may beat a fire out.
pub fn left_click(host: &mut dyn ServerHost, event: &LeftClickBlockEvent) -> Flow {
    if !is_shown(event.pos) || event.state.block().id(&*host).is_none_or(|id| !materials::is_fire(id)) {
        return Flow::Continue;
    }
    // The hook names no level: the clicking player's.
    let overworld = host.level(DIMENSION);
    if host.players().acting_player().and_then(|p| p.level(&*host)) != overworld {
        return Flow::Continue;
    }
    if hooked(|areas, queue| on_punch(areas, queue, event.pos)) { Flow::Cancel } else { Flow::Continue }
}

/// FIRE-F4: `bell_ring`. The ring itself is left alone.
pub fn bell_ring(event: &BellRingEvent) {
    if event.dimension == LevelDimension::Overworld {
        hooked(|areas, queue| on_bell(areas, queue, at(event.pos), event.player.is_some()));
    }
}

/// Each entry with the camp whose ground holds it (the nearer heart where rims overlap).
fn assign(areas: &[Footprint], entries: Vec<Entry>) -> Vec<Vec<Entry>> {
    let mut out = vec![Vec::new(); areas.len()];
    for e in entries {
        if let Some(i) = owner_of(areas, e.at) {
            out[i].push(e);
        }
    }
    out
}

/// What the hooks queued, split over `camps`.
pub(crate) fn take(camps: &[Camp]) -> Vec<Vec<Entry>> {
    let entries = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    if entries.is_empty() {
        return vec![Vec::new(); camps.len()];
    }
    let areas: Vec<Footprint> = camps.iter().map(Camp::fire_footprint).collect();
    assign(&areas, entries)
}

pub(crate) fn apply(camp: &mut Camp, w: &mut dyn World, entries: Vec<Entry>) {
    for e in entries {
        match e.ask {
            Ask::Adopt(cause) => camp.adopt_fire(w, e.at, cause),
            Ask::Spark => camp.ignite_at(w, e.at, fire::MIN_SIZE, Cause::Spread),
            // FIRE-F4
            Ask::Punch => camp.punch_fire(w, e.at),
            Ask::Water => camp.water_fire(w, e.at),
            Ask::Bell => {
                camp.bell_rung();
                true
            }
        };
    }
}

// ------------------------------------------------------------------------------------- the level (`core::World`)

fn block_name(host: &dyn Host, level: LevelRef, p: Pos) -> Option<(BlockState, &str)> {
    let state = level.block_state(host, p)?;
    Some((state, state.block().id(host)?))
}

pub fn block_in_tag(host: &dyn Host, level: LevelRef, p: Pos, tag: &str) -> bool {
    let Some(state) = level.block_state(host, p) else { return false };
    let Some(key) = Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id)) else { return false };
    host.tags().block_in_tag(state.block(), key.typed::<BlockKey>()) == Some(true)
}

/// Vanilla's fire odds of the block at `p` (mods' answers, the data map, then vanilla's table).
pub fn fire_odds(host: &dyn Host, level: LevelRef, p: Pos) -> Option<(i32, i32)> {
    let state = level.block_state(host, p)?;
    level.fire_odds(host, p, state, Direction::Up).ok()
}

/// Water, or a block holding some (waterlogged, kelp, a bubble column).
pub fn is_water(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    let Some(fluid) = level.fluid_state(host, p).filter(|f| !f.is_empty()) else { return false };
    let Some(key) = Identifier::parse("minecraft:water").ok().and_then(|id| host.tags().key(&id)) else { return false };
    host.tags().fluid_in_tag(fluid.fluid, key.typed::<FluidKey>()) == Some(true)
}

/// Rain, or snow where it is cold, falling into the cell at `p`. `sky` is the cell's biome weather.
pub fn rain_on(host: &dyn Host, level: LevelRef, p: Pos, sky: crate::core::recreation::Weather) -> Option<Precip> {
    if level.is_raining_at(host, p) == Some(true) {
        return Some(Precip::Rain);
    }
    // `isRainingAt` is false where it snows.
    (sky.raining && sky.precipitation && sky.temperature < 0.15 && level.can_see_sky(host, p) == Some(true)).then_some(Precip::Snow)
}

/// Whether a player at one of `players` is within `radius` of the block at `p`, as vanilla's fire tick asks.
fn near(radius: i32, p: Pos, mut players: impl Iterator<Item = [f64; 3]>) -> bool {
    radius == -1
        || players.any(|at| {
            let d = |i: usize| at[i] - f64::from(p[i]);
            d(0) * d(0) + d(1) * d(1) + d(2) * d(2) < f64::from(radius) * f64::from(radius)
        })
}

/// Whether fire at `p` advances: the game rule, as vanilla.
pub fn ticking(host: &dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    let radius = match host.game_rule(RADIUS_RULE) {
        Ok(GameRuleValue::Int(r)) => r,
        _ => RADIUS_DEFAULT,
    };
    let players = host
        .players()
        .server_players()
        .into_iter()
        .filter(|player| player.level(host) == Some(level) && player.game_mode(host) != Some(GameMode::Spectator))
        .filter_map(|player| player.body(host).and_then(|body| body.entity().position(host)));
    near(radius, p, players)
}

fn state_of(host: &dyn Host, id: &str) -> Option<BlockState> {
    let states = host.block_states();
    let meta = states.metadata()?;
    meta.default_state(meta.key(id)?).ok()
}

fn is_fire_at(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    block_name(host, level, p).is_some_and(|(_, id)| materials::is_fire(id))
}

/// Where a fire block may stand beside a fuel block, up first.
const BESIDE: [[i32; 3]; 6] = [[0, 1, 0], [0, 0, -1], [0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, -1, 0]];
/// The faces a fire without a floor clings to, by property.
const CLINGS: [(&str, [i32; 3]); 5] = [("north", [0, 0, -1]), ("south", [0, 0, 1]), ("east", [1, 0, 0]), ("west", [-1, 0, 0]), ("up", [0, 1, 0])];

/// How a vanilla fire block would stand in the air cell `cell`: on a floor (no properties) or clinging to the faces
/// listed. `None` where vanilla would remove it at once (beside a chest or bed in mid-air).
fn stance(host: &dyn Host, level: LevelRef, cell: Pos) -> Option<Vec<&'static str>> {
    let burns = |p: Pos| fire_odds(host, level, p).is_some_and(|(ignite, _)| ignite > 0);
    let below = offset(cell, [0, -1, 0]);
    if burns(below) || level.block_face_sturdy(host, below, BlockFace::Up, SupportType::Full) == Some(true) {
        return Some(Vec::new());
    }
    let clings: Vec<&str> = CLINGS.iter().filter(|(_, d)| burns(offset(cell, *d))).map(|(name, _)| *name).collect();
    (!clings.is_empty()).then_some(clings)
}

/// Shows the fire on `fuel`: a fire block already beside it, else a new one where it can stand. Writing it fires no
/// `block_ignite`.
pub fn ignite_visual(host: &mut dyn ServerHost, level: LevelRef, fuel: Pos) -> Option<Pos> {
    let cells = || BESIDE.iter().map(|&d| offset(fuel, d));
    if let Some(shown) = cells().find(|&c| is_fire_at(&*host, level, c)) {
        return Some(shown);
    }
    let (cell, faces) = cells()
        .filter(|&c| level.block_state(&*host, c).is_some_and(|s| host.block_states().is_air(s) == Some(true)))
        .find_map(|c| stance(&*host, level, c).map(|faces| (c, faces)))?;
    let fire = state_of(&*host, "minecraft:fire")?;
    if !matches!(level.set_block(host, cell, fire, BlockUpdateFlags::CLIENTS), Ok(true)) {
        return None;
    }
    for face in faces {
        let _ = level.set_block_property(host, cell, face, "true", BlockUpdateFlags::CLIENTS);
    }
    Some(cell)
}

/// The other half of a bed, door or tall plant at `p`, from its `half`, `part` and `facing` properties.
fn other_half(p: Pos, half: Option<&str>, part: Option<&str>, facing: Option<&str>) -> Option<Pos> {
    match (half, part) {
        (Some("lower"), _) => Some(offset(p, [0, 1, 0])),
        (Some("upper"), _) => Some(offset(p, [0, -1, 0])),
        (_, Some(part @ ("head" | "foot"))) => {
            let step = match facing? {
                "north" => [0, 0, -1],
                "south" => [0, 0, 1],
                "east" => [1, 0, 0],
                "west" => [-1, 0, 0],
                _ => return None,
            };
            // The head lies in front of the foot.
            Some(offset(p, if part == "foot" { step } else { [-step[0], -step[1], -step[2]] }))
        }
        _ => None,
    }
}

/// Removes the burnt-out `block` at `pos` without drops of its own, both halves; neighbour updates pop what hung on
/// it.
pub fn burn_away(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str) -> bool {
    let Some(air) = state_of(&*host, "minecraft:air") else { return false };
    let other = {
        let h: &dyn Host = &*host;
        let Some((state, id)) = block_name(h, level, pos) else { return false };
        if id != block {
            return false;
        }
        let meta = h.block_states().metadata();
        let property = |key: &str| meta.as_ref().and_then(|m| state.property(&**m, key).ok().flatten().map(|v| v.to_string()));
        let (half, part, facing) = (property("half"), property("part"), property("facing"));
        other_half(pos, half.as_deref(), part.as_deref(), facing.as_deref()).filter(|&o| block_name(h, level, o).is_some_and(|(_, id)| id == block))
    };
    // The other half first, without shape updates, so neither half pops the other as an item.
    if let Some(o) = other {
        let _ = level.set_block(host, o, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
        super::rooms::changed(o);
    }
    let gone = matches!(level.set_block(host, pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true));
    super::rooms::changed(pos);
    gone
}

const PRIMED_TNT_FUSE: i16 = 80;

fn primed_tnt_pos(pos: Pos) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5]
}

fn primed_tnt_nbt() -> Compound {
    Compound::from([(JavaString::from("fuse"), Tag::Short(PRIMED_TNT_FUSE))])
}

/// Turns the TNT block at `pos` into primed TNT (vanilla's priming by fire is cancelled with the
/// burn). `tnt_explodes` off keeps the block, as vanilla does. Uses `LevelRef::summon` so it works
/// in singleplayer as well as LAN/dedicated; TODO(sunrise-org/sunrise#8297): `summon` still skips
/// `tnt_primed` until a dedicated prime-TNT API exists.
pub fn prime_tnt(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    if host.game_rule("minecraft:tnt_explodes") == Ok(GameRuleValue::Bool(false)) {
        return false;
    }
    if block_name(&*host, level, pos).is_none_or(|(_, id)| id != materials::TNT_ID) {
        return false;
    }
    let Some(air) = state_of(&*host, "minecraft:air") else { return false };
    match level.summon(host, materials::TNT_ID, primed_tnt_pos(pos), primed_tnt_nbt()) {
        Ok(Some(_)) => {}
        Ok(None) => return false,
        Err(err) => {
            log::warn!("Foundry Settlements: summoning primed TNT at {pos:?} failed: {err:?}");
            return false;
        }
    }
    let _ = level.set_block(host, pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    level.play_sound(host, "minecraft:entity.tnt.primed", centre, SoundSource::Blocks, 1.0, 1.0, None);
    super::rooms::changed(pos);
    true
}

// ------------------------------------------------------------------------------------- looks

/// FIRE-F4: what the colony is told.
fn alarm_text(note: &Alarm) -> Text {
    match note {
        Alarm::Fire { building, direction } => {
            let place = match building {
                Some(id) => {
                    let title = crate::core::hall::hut_title(id);
                    super::lang::trt(&title.key, &title.en, Vec::new())
                }
                None => trx!("message.foundry_settlements.fire_the_camp", "the camp"),
            };
            trx!("message.foundry_settlements.fire_alarm", "Fire at %s, %s!", place, super::lang::text(direction))
        }
        Alarm::Inferno => tr!("message.foundry_settlements.fire_inferno", "The fire is too big, pull back and cut it off."),
    }
}

/// FIRE-F4: the alarm's bells and chat, and the splash of thrown water.
fn sound_alarm(host: &mut dyn ServerHost, level: LevelRef, camp: &mut Camp) {
    let centre = |p: Pos| [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5];
    for at in std::mem::take(&mut camp.rt.fight.ring) {
        level.play_sound(host, "minecraft:block.bell.use", centre(at), SoundSource::Blocks, 2.0, 1.0, None);
    }
    for at in std::mem::take(&mut camp.rt.fight.splashes) {
        level.play_sound(host, "minecraft:item.bucket.empty", centre(at), SoundSource::Blocks, 1.0, 1.0, None);
    }
    for note in std::mem::take(&mut camp.rt.fight.notes) {
        super::tell(host, camp, || alarm_text(&note));
    }
}

/// After a camp's tick: the hiss of fires put out, the alarm, and smoke drifting with the day's wind. `sends` is
/// the world's smoke budget for this tick.
pub fn show(host: &mut dyn ServerHost, level: LevelRef, camp: &mut Camp, time: u64, sends: &mut u32) {
    for event in std::mem::take(&mut camp.rt.blaze.events) {
        // Later slices add their sounds and chat here.
        if let FireEvent::Out { pos, why: Doused::Water | Doused::Rain | Doused::Beaten } = event {
            let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
            level.play_sound(host, "minecraft:block.fire.extinguish", centre, SoundSource::Blocks, 0.5, 1.2, None);
        }
    }
    sound_alarm(host, level, camp);
    let Some(smoke) = SMOKE.get() else { return };
    let wind = camp.rt.blaze.wind.unwrap_or_else(|| weather::wind(time / crate::core::thoughts::DAY));
    let [wx, wz] = weather::DIRS[usize::from(wind.dir % 8)];
    let drift = [f64::from(wx) * f64::from(wind.w) * 0.06, 0.07, f64::from(wz) * f64::from(wind.w) * 0.06];
    let step = if camp.fires.fires.len() >= BIG_BLAZE { 3 } else { 1 };
    for (i, f) in camp.fires.fires.iter().enumerate().step_by(step) {
        if *sends == 0 {
            break;
        }
        if (time + i as u64) % SMOKE_EVERY != 0 {
            continue;
        }
        let options = ParticleOptions::simple(smoke[usize::from(f.size >= fire::SPREAD_SIZE)]);
        let above = [f64::from(f.at[0]) + 0.5, f64::from(f.at[1]) + 1.1, f64::from(f.at[2]) + 0.5];
        // A count of zero sends one particle moving along the spread.
        let _ = level.send_particles(host, &options, None, above, drift, 1.0, 0);
        *sends -= 1;
    }
}

/// The world's smoke budget for one tick.
pub fn smoke_budget() -> u32 {
    SMOKE_SENDS
}

// ------------------------------------------------------------------------------------- debug commands

/// The block `player` looks at.
fn looked_at(host: &dyn ServerHost, player: PlayerRef) -> Option<Pos> {
    let entity = player.body(host)?.entity();
    let level = player.level(host)?;
    let eye = entity.eye_position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let to = [eye[0] + dir[0] * LOOK, eye[1] + dir[1] * LOOK, eye[2] + dir[2] * LOOK];
    match level.clip(host, eye, to, ClipBlock::Outline, ClipFluid::None, CollisionContext::Entity(entity)) {
        Ok(ClipOutcome::Hit(hit)) => Some(hit.block),
        _ => None,
    }
}

/// Runs `f` on camp `i` of the state with a world view of the overworld, as a command.
fn with_world<R>(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, i: usize, f: impl FnOnce(&mut Camp, &mut dyn World) -> R) -> R {
    let others = state.camps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c.fires.fires.len()).sum();
    let settings = fire::Settings::of(&state.rules);
    let mut camp = std::mem::replace(&mut state.camps[i], Camp::new(0, "", [0, 0, 0]));
    camp.rt.blaze.settings = settings;
    camp.rt.blaze.others = others;
    camp.rt.blaze.spare = Some(fire::WRITES_PER_TICK);
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let mut w = world::SunriseWorld { traversal: Default::default(),
        host: RefCell::new(host),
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
    let out = f(&mut camp, &mut w);
    state.camps[i] = camp;
    state.dirty = true;
    out
}

fn spot(p: Pos) -> Text {
    super::lang::text(&crate::core::line::coords(p))
}

fn no_overworld() -> Text {
    tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")
}

/// PWR1: starts a Foundry fire at `pos` in whichever colony owns that spot (if any).
pub fn ignite_in_colony(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, pos: Pos, size: f32, cause: Cause) -> bool {
    let areas: Vec<Footprint> = state.camps.iter().map(Camp::fire_footprint).collect();
    let Some(i) = owner_of(&areas, pos) else { return false };
    with_world(host, level, state, i, |camp, w| camp.ignite_at(w, pos, size, cause))
}

/// `/foundry blaze ignite [size]`: lights the block looked at (or the fuel beside it).
pub fn ignite_command(host: &mut dyn ServerHost, player: PlayerRef, size: f32) -> Result<Text, Text> {
    let level = host.level(DIMENSION).ok_or_else(no_overworld)?;
    let target = looked_at(&*host, player).filter(|_| player.level(&*host) == Some(level));
    let target = target.ok_or_else(|| tr!("message.foundry_settlements.blaze_no_block", "Look at a block first."))?;
    with_state(|state| {
        let areas: Vec<Footprint> = state.camps.iter().map(Camp::fire_footprint).collect();
        let i = owner_of(&areas, target).ok_or_else(|| tr!("message.foundry_settlements.blaze_outside", "That block is outside every colony's land."))?;
        if with_world(host, level, state, i, |camp, w| camp.ignite_at(w, target, size, Cause::Debug)) {
            Ok(trx!("message.foundry_settlements.blaze_lit", "Fire lit at %s.", spot(target)))
        } else {
            Err(tr!("message.foundry_settlements.blaze_nothing", "Nothing there catches fire."))
        }
    })
}

/// `/foundry blaze out`: puts every fire and burning colonist out.
pub fn out_command(host: &mut dyn ServerHost) -> Result<(i32, Text), Text> {
    let level = host.level(DIMENSION).ok_or_else(no_overworld)?;
    let (mut fires, mut people) = (0u32, 0u32);
    with_state(|state| {
        for i in 0..state.camps.len() {
            with_world(host, level, state, i, |camp, w| {
                let burning: Vec<Pos> = camp.fires.fires.iter().map(|f| f.at).collect();
                for at in burning {
                    // Every fire block beside it too, or a second one would light it again.
                    for cell in FACES.iter().map(|&d| offset(at, d)) {
                        if w.block_id(cell).is_some_and(|id| materials::is_fire(&id)) {
                            w.clear_fire(cell);
                        }
                    }
                    fires += u32::from(camp.beat(w, BeatTarget::Fire(at), fire::MAX_SIZE * 2.0));
                }
                let alight: Vec<_> = camp.colonists.iter().filter(|c| c.burning.is_some()).map(|c| c.id).collect();
                for id in alight {
                    people += u32::from(camp.beat(w, BeatTarget::Colonist(id), fire::MAX_SIZE * 2.0));
                }
            });
        }
    });
    Ok((fires as i32, tr!("message.foundry_settlements.blaze_out", "Put out %s fires and %s burning colonists.", fires.to_string(), people.to_string())))
}

/// `/foundry blaze burn <name>`: sets a colonist on fire.
pub fn burn_command(host: &mut dyn ServerHost, name: &str) -> Result<Text, Text> {
    let level = host.level(DIMENSION).ok_or_else(no_overworld)?;
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let found = with_state(|state| {
        state.camps.iter_mut().find_map(|camp| {
            let i = camp.index(camp.by_name(name)?)?;
            camp.colonists[i].burning = Some(Attached { size: 0.2, next: now + fire::PASS_TICKS });
            Some(camp.colonists[i].name.clone())
        })
    });
    match found {
        Some(who) => Ok(tr!("message.foundry_settlements.blaze_burning", "%s is on fire.", who)),
        None => Err(tr!("message.foundry_settlements.blaze_no_colonist", "No colonist is named %s.", name.to_owned())),
    }
}

/// `/foundry fires`: the day's wind and every record (the first dozen listed).
pub fn list_command(host: &mut dyn ServerHost) -> (i32, Vec<Text>) {
    let now = host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let wind = weather::wind(now / crate::core::thoughts::DAY);
    let [wx, wz] = weather::DIRS[usize::from(wind.dir % 8)];
    let (total, rows) = with_state(|state| {
        let all = || state.camps.iter().flat_map(|c| c.fires.fires.iter());
        let rows: Vec<Text> = all()
            .take(12)
            .map(|f| {
                trx!(
                    "message.foundry_settlements.blaze_row",
                    "%s at %s: size %s, fuel %s, cause %s",
                    super::lang::lit(crate::core::short(&f.block)),
                    spot(f.at),
                    super::lang::lit(format!("{:.2}", f.size)),
                    super::lang::lit(format!("{:.0}", f.hp)),
                    super::lang::lit(format!("{:?}", f.cause))
                )
            })
            .collect();
        (all().count(), rows)
    });
    let head = tr!(
        "message.foundry_settlements.blaze_list",
        "Fires: %s. Wind %s of 100 toward x %s, z %s.",
        total.to_string(),
        format!("{:.0}", wind.w * 100.0),
        wx.to_string(),
        wz.to_string()
    );
    (total as i32, std::iter::once(head).chain(rows).collect())
}

#[cfg(test)]
#[path = "fire_tests.rs"]
mod tests;
