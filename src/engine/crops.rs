//! FOOD2 + FOOD3: crop growth-rate (`crop_grow_pre`), harvest yield & wild grass seed drops
//! (`block_drops`), and Jade crop inspection (`jade_line`) for retuned vanilla crops and new
//! survival crops (`rice`, `corn`, `strawberry`, `soybean`).
//!
//! Touches no camp `STATE` lock inside hooks: reads only its own short-lived snapshot published
//! from `level_tick`.

use crate::core::{Line, Pos};
use crate::core::animals::Owner;
use crate::core::camp::Camp;
use crate::core::crops as core;
use crate::core::event_scope::{EventScope, Sky};
use crate::core::fertility::{Bed, BedKind, Soil};
use crate::core::hydroponics::{self, Greenhouse};
use crate::core::rules::Rules;
use crate::core::weather_events;
use mod_api::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CropCfg {
    rebalance: bool,
    growth_percent: i32,
    yield_percent: i32,
    season_days: i32,
    seasonal_temperature: bool,
    winter_freeze: bool,
}

const DEFAULT_CFG: CropCfg = CropCfg { rebalance: true, growth_percent: 100, yield_percent: 100, season_days: crate::core::seasons::SEASON_DAYS as i32, seasonal_temperature: true, winter_freeze: true };

impl Default for CropCfg {
    fn default() -> Self {
        DEFAULT_CFG
    }
}

static CROP_CFG: Mutex<CropCfg> = Mutex::new(DEFAULT_CFG);
/// Each settlement's climate and event weather and the tick they were read at, refreshed from `level_tick`, since
/// `LevelRandomHost` does not expose `biome_at`/`biome_properties`. Land no settlement's events reach falls back
/// to a temperate 20 C.
static SCOPE: Mutex<Option<(u64, Arc<EventScope>)>> = Mutex::new(None);
/// The running basins and sun lamps, refreshed from the power tick.
static GREENHOUSE: Mutex<Option<Arc<Greenhouse>>> = Mutex::new(None);
/// Cached `ItemKey`s for survival crop seeds so `block_drops` can add wild grass seed drops
/// without needing `&dyn Host`.
static SEED_KEYS: Mutex<Vec<(&'static str, ItemKey)>> = Mutex::new(Vec::new());

/// Publishes the current crop rules snapshot (and camp outdoor temperatures when a level is given).
pub fn publish(rules: &Rules) {
    let mut c = CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    c.rebalance = rules.food_rebalance;
    c.growth_percent = rules.crop_growth_percent;
    c.yield_percent = rules.crop_yield_percent;
    c.season_days = rules.season_days;
    c.seasonal_temperature = rules.seasonal_temperature;
    c.winter_freeze = rules.winter_crop_freeze;
}

/// The season's share of the temperature by the last published rules.
pub(super) fn season_c(day_clock: u64, biome_t: f32) -> f32 {
    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if cfg.seasonal_temperature { crate::core::seasons::season_c(day_clock, cfg.season_days.max(1) as u64, biome_t) } else { 0.0 }
}

pub(super) fn publish_greenhouse(greenhouse: Arc<Greenhouse>) {
    *GREENHOUSE.lock().unwrap_or_else(|e| e.into_inner()) = Some(greenhouse);
}

pub(super) fn greenhouse() -> Arc<Greenhouse> {
    GREENHOUSE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// Refreshes cached outdoor temperatures for active camps from `level_tick`.
pub fn publish_climates(host: &dyn Host, level: LevelRef, camps: &[Camp], time: u64) {
    let scope = EventScope::of(camps, time, |camp| super::climate::read(host, level, camp.center));
    *SCOPE.lock().unwrap_or_else(|e| e.into_inner()) = Some((time, Arc::new(scope)));
    let mut keys = SEED_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if keys.is_empty() {
        for &seed_id in core::SURVIVAL_SEEDS {
            if let Ok(ident) = Identifier::parse(seed_id) {
                if let Some(key) = host.item_key(&ident) {
                    keys.push((seed_id, key));
                }
            }
        }
    }
}

/// Resets the snapshots on server stop.
pub fn reset() {
    *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner()) = CropCfg::default();
    *SCOPE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *GREENHOUSE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    SEED_KEYS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Reads the sky over `pos` and the tick it was published.
fn sky_at<R>(pos: Pos, read: impl FnOnce(&Sky, u64) -> R) -> Option<R> {
    let (time, scope) = SCOPE.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    scope.sky_at(pos).map(|sky| read(sky, time))
}

/// The share near `pos` and the tick it was published.
pub fn wildlife_percent_near(pos: Pos) -> Option<(u8, u64)> {
    sky_at(pos, |sky, time| sky.wildlife_percent.map(|p| (p, time))).flatten()
}

/// Whether toxic ash at `pos` sickens an animal of `owner`.
pub(super) fn ash_sickens(pos: Pos, owner: Option<Owner>) -> bool {
    let scope = SCOPE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    scope.is_some_and(|(_, scope)| scope.ash_sickens(pos, owner))
}

/// How much the events over `pos` change its light.
pub(super) fn light_offset_near(pos: Pos) -> i32 {
    sky_at(pos, |sky, _| sky.light_offset).unwrap_or(0)
}

/// The temperature and light a crop gets, given what its place has without a sun lamp.
fn crop_air(pos: Pos, under_sky: bool, raw_light: i32, freeze: bool, green: &Greenhouse) -> (f32, u8) {
    let temp_c = sky_at(pos, |sky, _| sky.crop_c(pos, under_sky, freeze)).flatten().unwrap_or(20.0);
    let light = (raw_light.clamp(0, 15) + light_offset_near(pos)).clamp(0, 15) as u8;
    if green.shines_on(pos) { (temp_c.max(hydroponics::LAMP_C), 15) } else { (temp_c, light) }
}

/// Whether the sun stands high enough to light what the sky sees.
fn sun_up(sky_darken: i32) -> bool {
    15 - sky_darken >= 9
}

/// `crop_grow_pre` hook: gates retuned crop random-tick growth by local temperature, light,
/// farmland moisture/fertility, and `crop_growth_percent`.
pub fn crop_grow_pre(level: &mut dyn LevelRandomHost, event: &mut CropGrowPreEvent<'_>) {
    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let green = greenhouse();
    let under_sky = level.can_see_sky(pos) == Some(true);
    let (stopped, dry) = sky_at(pos, |sky, _| (sky.growth_stopped(pos) || sky.snap_stops(pos, under_sky, &green), sky.drought)).unwrap_or_default();
    if matches!(event.dimension, LevelDimension::Overworld) && stopped {
        *event.result = TriState::False;
        return;
    }
    let below = [pos[0], pos[1] - 1, pos[2]];
    let bed_state = level.block_state(below);
    let moisture = bed_state.and_then(|st| {
        let meta = level.block_states().metadata()?;
        st.property(&*meta, "moisture").ok().flatten()?.parse::<u8>().ok()
    });
    let kind = bed_state.and_then(|st| level.state_block(st)).map_or(BedKind::Ground, BedKind::of);
    if kind == BedKind::Basin && (!matches!(event.dimension, LevelDimension::Overworld) || !green.basins.contains(&below)) {
        *event.result = TriState::False;
        return;
    }
    let drought = weather_events::drought_growth_factor(dry, moisture);
    let def = level.state_block(event.state).and_then(core::def);
    let Some(def) = def.filter(|d| core::is_tuned(d, cfg.rebalance)) else {
        if drought < 1.0 && core::roll_at(pos, level.game_time().unwrap_or(0).max(0) as u64) >= drought {
            *event.result = TriState::False;
        }
        return;
    };

    let sky_darken = level.sky_darken().unwrap_or(0);
    let raw_light = level.raw_brightness(pos, sky_darken);
    // Seasons, settlements and the power grid are the overworld's.
    let (temp_c, light) = if matches!(event.dimension, LevelDimension::Overworld) {
        crop_air(pos, under_sky, raw_light, cfg.winter_freeze, &green)
    } else {
        (20.0, raw_light.clamp(0, 15) as u8)
    };
    let beneath = level.block_state([pos[0], pos[1] - 2, pos[2]]).and_then(|st| level.state_block(st)).map_or(Soil::Standard, Soil::beneath);
    let bed = Bed::new(kind, beneath, moisture, green.basin_speed(below, under_sky && sun_up(sky_darken)));

    let time = level.game_time().unwrap_or(0).max(0) as u64;
    let roll = core::roll_at(pos, time);
    *event.result = if roll < bed.growth_chance(def, temp_c, light, cfg.growth_percent) * drought {
        TriState::True
    } else {
        TriState::False
    };
}

/// `block_drops` hook: adds rare wild grass seed drops for survival crops and retunes mature
/// crop harvest drops to match `CropDef` yields before colony research bonuses are added.
pub fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let Some(block_id) = level.state_block(event.state) else { return Flow::Continue };
    let pos = [event.pos.x, event.pos.y, event.pos.z];

    // Wild grass occasionally drops survival crop seeds regardless of food_rebalance.
    if let Some(seed_id) = core::grass_seed_drop(block_id, core::roll_at(pos, 11), core::roll_at(pos, 29)) {
        let key = SEED_KEYS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(id, _)| *id == seed_id)
            .map(|(_, k)| *k);
        if let Some(stack) = key.and_then(|k| ItemStack::new(k, 1)) {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
            event.drops.push(ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10));
        }
        return Flow::Continue;
    }

    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.rebalance {
        return Flow::Continue;
    }
    let Some(def) = core::def(block_id) else { return Flow::Continue };

    // Only retune mature crops; immature breaks keep their single vanilla seed drop.
    let age = level
        .block_states()
        .metadata()
        .and_then(|meta| event.state.property(&*meta, "age").ok().flatten()?.parse::<u8>().ok());
    if age != Some(def.max_age) {
        return Flow::Continue;
    }

    let produce_count = core::roll_yield(def, cfg.yield_percent, core::roll_at(pos, 1));
    let seed_count = core::roll_seeds(def, core::roll_at(pos, 2));

    let mut produce_set = false;
    let mut seed_set = false;
    let mut idx = 0;
    while idx < event.drops.len() {
        let Some(mut drop) = event.drops.get(idx).and_then(|d| d.to_item_drop()) else {
            idx += 1;
            continue;
        };
        let Some(item_id) = level.item_id_of(drop.stack.item()) else {
            idx += 1;
            continue;
        };
        if item_id == def.produce {
            if !produce_set {
                produce_set = true;
                if drop.stack.set_count(produce_count).is_ok() {
                    let _ = event.drops.replace(idx, drop);
                }
                idx += 1;
            } else {
                let _ = event.drops.remove(idx);
            }
        } else if def.seed_max > 0 && item_id == def.seed && def.seed != def.produce {
            if !seed_set {
                seed_set = true;
                if seed_count > 0 && drop.stack.set_count(seed_count).is_ok() {
                    let _ = event.drops.replace(idx, drop);
                }
                idx += 1;
            } else {
                let _ = event.drops.remove(idx);
            }
        } else {
            idx += 1;
        }
    }
    Flow::Continue
}

/// The bed at `pos` as the crop over it finds it.
fn bed_at(host: &dyn ServerHost, level: LevelRef, pos: Pos, sunny: bool, green: &Greenhouse) -> Option<Bed> {
    let id_at = |p: Pos| level.block_state(host, p).and_then(|s| s.block().id(host).map(str::to_owned));
    let kind = BedKind::of(&id_at(pos)?);
    let meta = host.block_states().metadata()?;
    let moisture = level.block_state(host, pos).and_then(|st| st.property(&*meta, "moisture").ok().flatten()?.parse::<u8>().ok());
    let beneath = id_at([pos[0], pos[1] - 1, pos[2]]).map_or(Soil::Standard, |id| Soil::beneath(&id));
    Some(Bed::new(kind, beneath, moisture, green.basin_speed(pos, sunny)))
}

/// Jade: a crop's growth, what holds it back and its bed's fertility; for a bed itself just the fertility.
pub fn jade_lines(host: &mut dyn ServerHost, pos: Pos) -> Vec<Line> {
    let host: &dyn ServerHost = host;
    let Some(level) = host.level(super::DIMENSION) else { return Vec::new() };
    crop_lines(host, level, pos).unwrap_or_default()
}

fn crop_lines(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<Vec<Line>> {
    let state = level.block_state(host, pos)?;
    let block_id = state.block().id(host)?;
    let green = greenhouse();
    let sky_darken = level.get_sky_darken(host).unwrap_or(0);
    let sunny = |p: Pos| sun_up(sky_darken) && level.can_see_sky(host, p) == Some(true);
    if block_id == "minecraft:farmland" || BedKind::of(block_id) != BedKind::Ground {
        return Some(vec![bed_at(host, level, pos, sunny([pos[0], pos[1] + 1, pos[2]]), &green)?.line()]);
    }
    let def = core::def(block_id)?;
    let meta = host.block_states().metadata()?;
    let age = state.property(&*meta, "age").ok().flatten()?.parse::<u8>().ok()?;
    let bed = bed_at(host, level, [pos[0], pos[1] - 1, pos[2]], sunny(pos), &green)?;
    // Enough light where it can't be read, so temperature and soil still show.
    let raw_light = match (level.brightness(host, LightLayer::Block, pos), level.brightness(host, LightLayer::Sky, pos)) {
        (Some(block), Some(sky)) => block.max(sky - sky_darken),
        _ => 15,
    };
    let freeze = CROP_CFG.lock().unwrap_or_else(|e| e.into_inner()).winter_freeze;
    let (temp_c, light) = crop_air(pos, level.can_see_sky(host, pos) == Some(true), raw_light, freeze, &green);
    Some(vec![core::jade_status(def, age, temp_c, light, &bed), bed.line()])
}

#[cfg(test)]
pub(super) fn test_air(pos: Pos, raw_light: i32) -> (f32, u8) {
    crop_air(pos, true, raw_light, true, &greenhouse())
}

/// Pure helper exposed for `reentry_tests`: reads the crop config snapshot without touching `STATE`.
#[cfg(test)]
pub(crate) fn snapshot_for_test() -> (bool, i32, i32) {
    let c = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    (c.rebalance, c.growth_percent, c.yield_percent)
}
