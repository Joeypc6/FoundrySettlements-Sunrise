//! GORE client effects (spec GORE-setting section 1 and 3): the player's own look, decided on the client.
//! The server sends facts only; this turns them into particles per mode. It caches the setting, forgets the
//! cache on `setting_changed`, plays the hit burst over a hurt colonist (ON: dark red dust sized by the
//! blow; OFF: nothing, the vanilla hurt flash only), and has the placed blocks that select by the option
//! (the blood decal, the body parts) remeshed when it moved.
//!
//! Waiting on other lanes: the bleed drips (`core::gore::bleed_fx`) need `Look.wounds`/`Look.blood` (BN2 and
//! C-downed-colonists), and the corpse and butcher looks (`corpse_look`, `butcher_look`) need B-corpses' entity
//! and table. Their pure side is in `core::gore`.

use super::COLONIST;
use crate::core::body::Damage;
use crate::core::break_visual::Fx;
use crate::core::filth::{BLOCK as FILTH_BLOCK, Kind as FilthKind};
use crate::core::gore::{self as core, GoreMode};
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const SPOT_LIFETIME: Duration = Duration::from_secs(3);
const SPOT_CAP: usize = 128;
const SPOT_RADIUS: f64 = 0.04;

struct Spot { at: [f64; 3], until: Instant }

#[derive(Default)]
struct Spots { level: Option<LevelRef>, spots: Vec<Spot> }

impl Spots {
    fn sync(&mut self, level: Option<LevelRef>, gore: bool, now: Instant) {
        if !gore || level.is_none() || self.level != level { self.spots.clear(); }
        self.level = if gore { level } else { None };
        self.spots.retain(|spot| spot.until > now);
    }

    fn add(&mut self, at: [f64; 3], now: Instant) {
        if self.spots.len() >= SPOT_CAP { self.spots.remove(0); }
        self.spots.push(Spot { at, until: now + SPOT_LIFETIME });
    }
}

static SPOTS: Mutex<Option<Spots>> = Mutex::new(None);

fn ground(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> Option<[f64; 3]> {
    let hit_at = |x: f64, z: f64| {
        let from = [x, at[1], z];
        let to = [x, at[1] - 3.0, z];
        match level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None, CollisionContext::Empty).ok()? {
            ClipOutcome::Hit(hit) if hit.face == BlockFace::Up && !hit.inside => Some(hit.location),
            _ => None,
        }
    };
    let point = hit_at(at[0], at[2])?;
    for (dx, dz) in [(-SPOT_RADIUS, -SPOT_RADIUS), (-SPOT_RADIUS, SPOT_RADIUS), (SPOT_RADIUS, -SPOT_RADIUS), (SPOT_RADIUS, SPOT_RADIUS)] {
        if (hit_at(at[0] + dx, at[2] + dz)?[1] - point[1]).abs() > 0.001 { return None; }
    }
    Some(point)
}

pub fn draw_spots(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let level = host.local_player().and_then(|p| p.level(host));
    let Ok(mut guard) = SPOTS.lock() else { return };
    let spots = guard.get_or_insert_with(Spots::default);
    spots.sync(level, mode(host).is_on(), Instant::now());
    for spot in &spots.spots {
        let [x, y, z] = spot.at;
        let r = SPOT_RADIUS;
        let y = y + 0.002;
        let quad = WorldQuad::new([[x-r, y, z-r], [x-r, y, z+r], [x+r, y, z+r], [x+r, y, z-r]], 0xb08c0505, WorldDepth::Tested);
        let _ = draw.quads(&[quad]);
    }
}

pub fn clear_spots() {
    if let Ok(mut guard) = SPOTS.lock() { *guard = None; }
}

#[cfg(test)]
mod spot_tests {
    use super::*;

    #[test]
    fn spots_expire_and_are_bounded() {
        let now = Instant::now();
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let mut spots = Spots::default();
        spots.sync(Some(level), true, now);
        for i in 0..=SPOT_CAP { spots.add([i as f64, 0.0, 0.0], now); }
        assert_eq!(spots.spots.len(), SPOT_CAP);
        assert_eq!(spots.spots[0].at[0], 1.0);
        spots.sync(Some(level), true, now + SPOT_LIFETIME);
        assert!(spots.spots.is_empty());
    }

    #[test]
    fn spots_clear_on_gore_off_and_level_change() {
        let now = Instant::now();
        let a = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let b = LevelRef::new(WorldEpoch::new(1), DimensionKey::NETHER);
        let mut spots = Spots::default();
        spots.sync(Some(a), true, now);
        spots.add([0.0; 3], now);
        spots.sync(Some(b), true, now);
        assert!(spots.spots.is_empty());
        spots.add([0.0; 3], now);
        spots.sync(Some(b), false, now);
        assert!(spots.spots.is_empty());
        spots.sync(Some(b), true, now);
        spots.add([0.0; 3], now);
        spots.sync(None, true, now);
        assert!(spots.spots.is_empty());
    }
}

/// The particle keys of every gore effect, resolved at registration.
static KEYS: OnceLock<HashMap<&'static str, ParticleKey>> = OnceLock::new();

/// 0 unknown, 1 ON, 2 OFF: the setting read once per change instead of once per particle.
static CACHE: AtomicU8 = AtomicU8::new(0);

/// The mode the block model property last answered (same codes as [`CACHE`]): what the placed blocks show.
static BLOCKS: AtomicU8 = AtomicU8::new(0);

/// Bumped on every setting change: the model bake epoch (BN2's citizen model cache keys on it).
static EPOCH: AtomicU32 = AtomicU32::new(0);

/// Client-side gore flag read by `FilthTint` on meshing workers; starts false (grey) until the setting is read.
static GORE_ON: AtomicBool = AtomicBool::new(false);

/// Last mode (`0` unsynced, `1` ON, `2` OFF) and epoch the client remeshed filth tints for.
static TINT_SYNCED: AtomicU8 = AtomicU8::new(0);
static TINT_EPOCH: AtomicU32 = AtomicU32::new(u32::MAX);

/// Block tint source for `foundry_settlements:filth`: tints blood, insect blood and bile by `GORE_ON`.
struct FilthTint;

impl BlockTintSource for FilthTint {
    fn color(&self, state: &BlockState, metadata: &dyn BlockMetadata) -> u32 {
        let kind = state.property(metadata, "kind").ok().flatten().and_then(|k| FilthKind::from_key(&k.to_string()));
        match kind {
            Some(k) => core::decal_tint(GoreMode::of(GORE_ON.load(Ordering::Relaxed)), k),
            None => core::NO_TINT,
        }
    }
}

/// Block tint source for `foundry_settlements:sculpture_{small,large,grand}`: tints by `material` slot.
struct SculptureTint;

impl BlockTintSource for SculptureTint {
    fn color(&self, state: &BlockState, metadata: &dyn BlockMetadata) -> u32 {
        let slot = state
            .property(metadata, "material")
            .ok()
            .flatten()
            .and_then(|v| v.to_string().parse::<usize>().ok())
            .unwrap_or(0);
        crate::core::sculpture_materials::tint_for_slot(slot)
    }
}

/// Registers the client block tint sources for filth decals and per-material sculptures.
pub fn register_tints(event: &mut RegisterBlockTintSourcesEvent<'_>) {
    event.sources.register(vec![TintLayer::Source(Arc::new(FilthTint))], vec![FILTH_BLOCK.to_owned()]);
    let sculptures = crate::core::sculpture::Size::ALL.into_iter().map(|s| s.block().to_owned()).collect();
    event.sources.register(vec![TintLayer::Source(Arc::new(SculptureTint))], sculptures);
}

/// Colonists seen hurt this frame (`MobRender.hurt_time` rose): network ids, drained on the client tick.
static HURT: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The last `hurt_time` seen per colonist, to find the rising edge.
static LAST: Mutex<Option<HashMap<u32, i32>>> = Mutex::new(None);

/// A client cannot read the blow's size (the server does not send it; no wire field says "gore"): bursts use a
/// middling blow, so ON shows five dust puffs.
const BLOW: f32 = 10.0;

/// How many hurt colonists one tick plays, and how far from the player (blocks) a burst still draws.
const MAX_PER_TICK: usize = 8;
const RANGE: f64 = 48.0;

/// Resolve the particle keys (client and server both register; only the client plays them).
pub fn register(r: &mut dyn Registrar) {
    let mut keys = HashMap::new();
    for id in ["minecraft:dust", "minecraft:smoke", "minecraft:poof"] {
        keys.insert(id, r.particle_key(id));
    }
    let _ = KEYS.set(keys);
}

/// The player's mode (cached; default ON).
pub fn mode(host: &dyn Host) -> GoreMode {
    match CACHE.load(Ordering::Relaxed) {
        1 => GoreMode::On,
        2 => GoreMode::Off,
        _ => {
            let mode = GoreMode::of(super::gore::gore_on(host));
            CACHE.store(if mode.is_on() { 1 } else { 2 }, Ordering::Relaxed);
            GORE_ON.store(mode.is_on(), Ordering::Relaxed);
            mode
        }
    }
}

/// The block model property was asked and answered `mode`.
pub fn blocks_answered(mode: GoreMode) {
    BLOCKS.store(if mode.is_on() { 1 } else { 2 }, Ordering::Relaxed);
}

/// Ask the block model properties again when the player's option is not what the placed blocks show: after a toggle,
/// or when the saved option was only readable after resources loaded. The game remeshes only the sections holding a
/// block that selects by it.
fn sync_blocks(host: &mut dyn ClientHost) {
    let now = GoreMode::of(super::gore::gore_on(&*host));
    GORE_ON.store(now.is_on(), Ordering::Relaxed);
    let shown = match BLOCKS.load(Ordering::Relaxed) {
        1 => Some(GoreMode::On),
        2 => Some(GoreMode::Off),
        _ => None,
    };
    if core::blocks_stale(shown, now) {
        // Noted first: with no select loaded the refresh asks nobody, and must not repeat every tick.
        blocks_answered(now);
        host.refresh_block_model_properties();
    }
    let code = if now.is_on() { 1 } else { 2 };
    let ep = epoch();
    if TINT_SYNCED.load(Ordering::Relaxed) != code || TINT_EPOCH.load(Ordering::Relaxed) != ep {
        if let Some(pos) = host.local_player().and_then(|p| p.body(&*host)).and_then(|body| body.entity().position(&*host)) {
            TINT_SYNCED.store(code, Ordering::Relaxed);
            TINT_EPOCH.store(ep, Ordering::Relaxed);
            remesh_around(host, pos);
        }
    }
}

/// Marks loaded chunk sections around `pos` dirty so filth block tints rebuild without a restart.
fn remesh_around(host: &mut dyn ClientHost, pos: [f64; 3]) {
    let sx = (pos[0].floor() as i32) >> 4;
    let sy = (pos[1].floor() as i32) >> 4;
    let sz = (pos[2].floor() as i32) >> 4;
    for dx in -8..=8 {
        for dz in -8..=8 {
            for dy in -4..=4 {
                let _ = host.set_section_dirty([sx + dx, sy + dy, sz + dz], false);
            }
        }
    }
}

/// The bake epoch: changes whenever the player flips the setting, so cached models rebuild.
pub fn epoch() -> u32 {
    EPOCH.load(Ordering::Relaxed)
}

/// `setting_changed` (client): drop the cache and bump the epoch when our toggle moved.
pub fn setting_changed(event: &SettingChangedEvent<'_>) {
    if event.key != core::KEY {
        return;
    }
    CACHE.store(0, Ordering::Relaxed);
    if let SettingValue::Toggle(on) = event.value {
        super::citizens::set_gore_on(on);
        GORE_ON.store(on, Ordering::Relaxed);
        if !on { clear_spots(); }
    }
    EPOCH.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut hurt) = HURT.lock() {
        hurt.clear();
    }
}

/// `render_living_pre` (client): note a colonist whose hurt flash just started. Pure bookkeeping, no world access.
pub fn note_render(entity: &MobRender<'_>) {
    if entity.kind != COLONIST {
        return;
    }
    let Ok(mut last) = LAST.lock() else { return };
    let last = last.get_or_insert_with(HashMap::new);
    let before = last.insert(entity.id, entity.hurt_time).unwrap_or(0);
    if entity.hurt_time > before {
        if let Ok(mut hurt) = HURT.lock() {
            if hurt.len() < 64 {
                hurt.push(entity.id);
            }
        }
    }
    if last.len() > 512 {
        last.clear();
    }
}

/// `client_tick_post`: keep the placed blocks on the player's option, and play the bursts for the colonists that were
/// hurt since the last tick.
pub fn client_tick(host: &mut dyn ClientHost) {
    sync_blocks(host);
    let gore = mode(&*host).is_on();
    let drips = super::wound_render::take_drips(gore);
    let level = host.local_player().and_then(|p| p.level(&*host));
    if let Ok(mut guard) = SPOTS.lock() {
        let spots = guard.get_or_insert_with(Spots::default);
        let now = Instant::now();
        spots.sync(level, gore, now);
        if let Some(level) = level.filter(|_| gore) {
            for &at in &drips {
                if let Some(point) = ground(&*host, level, at) { spots.add(point, now); }
            }
        }
    }
    if let Some(key) = KEYS.get().and_then(|keys| keys.get("minecraft:dust")) {
        let particle = ParticleOptions::dust(*key, [0.55, 0.02, 0.02], 0.8);
        for at in drips { let _ = host.add_particle(&particle, at, [0.0, -0.03, 0.0]); }
    }
    let ids: Vec<u32> = match HURT.lock() {
        Ok(mut hurt) => std::mem::take(&mut *hurt),
        Err(_) => return,
    };
    if ids.is_empty() {
        return;
    }
    let mode = mode(&*host);
    let fx = core::hit_fx(mode, BLOW, Damage::Cut);
    if fx.is_empty() {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(level) = player.level(&*host) else { return };
    let Some(here) = player.body(&*host).and_then(|body| body.entity().position(&*host)) else { return };
    let (min, max) = ([here[0] - RANGE, here[1] - RANGE, here[2] - RANGE], [here[0] + RANGE, here[1] + RANGE, here[2] + RANGE]);
    let mut at: Vec<[f64; 3]> = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e: EntityRef| {
        if ids.contains(&e.id().get()) {
            if let Some(p) = e.position(&*host) {
                at.push(p);
            }
        }
        if at.len() >= MAX_PER_TICK { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
    });
    for p in at {
        play(host, p, &fx);
    }
}

/// Draw `fx` around `feet` once.
fn play(host: &mut dyn ClientHost, feet: [f64; 3], fx: &[Fx]) {
    let Some(keys) = KEYS.get() else { return };
    for f in fx {
        let Some(key) = keys.get(f.id) else { continue };
        let options = match f.tint {
            Some([r, g, b, scale]) => ParticleOptions::dust(*key, [r, g, b], scale),
            None => ParticleOptions::simple(*key),
        };
        for i in 0..f.count.max(0) {
            // A fixed spread pattern, no randomness needed: the bursts overlap enough to read as a spray.
            let t = f64::from(i) * 2.399_963; // golden angle
            let r = f64::from(i + 1) / f64::from(f.count.max(1));
            let at = [feet[0] + f.at[0] + t.cos() * f.spread[0] * r, feet[1] + f.at[1] + (r - 0.5) * f.spread[1], feet[2] + f.at[2] + t.sin() * f.spread[2] * r];
            let _ = host.add_particle(&options, at, [t.cos() * 0.03, 0.04, t.sin() * 0.03]);
        }
    }
}
