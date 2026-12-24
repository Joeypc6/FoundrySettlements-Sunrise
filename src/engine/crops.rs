//! FOOD2 + FOOD3: crop growth-rate (`crop_grow_pre`), harvest yield & wild grass seed drops
//! (`block_drops`), and Jade crop inspection (`jade_line`) for retuned vanilla crops and new
//! survival crops (`rice`, `corn`, `strawberry`, `soybean`).
//!
//! Touches no camp `STATE` lock inside hooks: reads only its own short-lived snapshot published
//! from `level_tick`.

use crate::core::{Line, Pos};
use crate::core::camp::Camp;
use crate::core::crops as core;
use crate::core::events::{growth_stopped, wildlife_percent_at, wildlife_snapshot};
use crate::core::rules::Rules;
use crate::core::temperature::outdoor_c;
use crate::core::weather_events;
use mod_api::*;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CropCfg {
    rebalance: bool,
    growth_percent: i32,
    yield_percent: i32,
}

impl Default for CropCfg {
    fn default() -> Self {
        Self { rebalance: true, growth_percent: 100, yield_percent: 100 }
    }
}

static CROP_CFG: Mutex<CropCfg> = Mutex::new(CropCfg { rebalance: true, growth_percent: 100, yield_percent: 100 });
/// Cached `(camp_center, outdoor_temp_c)` refreshed from `level_tick`, since `LevelRandomHost`
/// does not expose `biome_at`/`biome_properties`. Crops within 128 blocks of a camp use that
/// camp's outdoor temperature; crops outside any camp fall back to a temperate 20 C.
static CAMP_TEMPS: Mutex<Vec<(Pos, f32, i32)>> = Mutex::new(Vec::new());
static CAMP_DROUGHTS: Mutex<Vec<Pos>> = Mutex::new(Vec::new());
static GROWTH_STOPS: Mutex<Vec<(Pos, u32)>> = Mutex::new(Vec::new());
static CAMP_COLD: Mutex<Vec<Pos>> = Mutex::new(Vec::new());
static CAMP_WILDLIFE: Mutex<(u64, Vec<(Pos, u8)>)> = Mutex::new((0, Vec::new()));
/// Cached `ItemKey`s for survival crop seeds so `block_drops` can add wild grass seed drops
/// without needing `&dyn Host`.
static SEED_KEYS: Mutex<Vec<(&'static str, ItemKey)>> = Mutex::new(Vec::new());

/// Publishes the current crop rules snapshot (and camp outdoor temperatures when a level is given).
pub fn publish(rules: &Rules) {
    let mut c = CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    c.rebalance = rules.food_rebalance;
    c.growth_percent = rules.crop_growth_percent;
    c.yield_percent = rules.crop_yield_percent;
}

/// Refreshes cached outdoor temperatures for active camps from `level_tick`.
pub fn publish_climates(host: &dyn Host, level: LevelRef, camps: &[Camp], time: u64) {
    let mut temps = Vec::with_capacity(camps.len());
    for camp in camps {
        if let Some(climate) = super::climate::read(host, level, camp.center) {
            temps.push((camp.center, outdoor_c(&climate) + camp.event_temp_offset(time), camp.event_light_offset(time)));
        }
    }
    *CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner()) = temps;
    *CAMP_DROUGHTS.lock().unwrap_or_else(|e| e.into_inner()) = camps.iter().filter(|c| c.event_drought(time)).map(|c| c.center).collect();
    *CAMP_WILDLIFE.lock().unwrap_or_else(|e| e.into_inner()) = (time, wildlife_snapshot(camps, time));
    *CAMP_COLD.lock().unwrap_or_else(|e| e.into_inner()) = crate::core::events::cold_snap_centers(camps, time);
    *GROWTH_STOPS.lock().unwrap_or_else(|e| e.into_inner()) = camps
        .iter()
        .flat_map(|c| c.trade.events.growth_stops.iter().filter(|g| g.until > time).map(|g| (g.center, g.radius)))
        .collect();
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
    CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    CAMP_DROUGHTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    GROWTH_STOPS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    CAMP_COLD.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SEED_KEYS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *CAMP_WILDLIFE.lock().unwrap_or_else(|e| e.into_inner()) = (0, Vec::new());
}

/// The share near `pos` and the tick it was published.
pub fn wildlife_percent_near(pos: Pos) -> Option<(u8, u64)> {
    let snapshot = CAMP_WILDLIFE.lock().unwrap_or_else(|e| e.into_inner());
    Some((wildlife_percent_at(&snapshot.1, pos)?, snapshot.0))
}

pub(super) fn climate_near(pos: Pos) -> (f32, i32) {
    let temps = CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner());
    temps
        .iter()
        .filter_map(|&(center, t, l)| {
            let dx = (pos[0] - center[0]).abs();
            let dz = (pos[2] - center[2]).abs();
            (dx <= 128 && dz <= 128).then_some((dx + dz, t, l))
        })
        .min_by_key(|&(d, _, _)| d)
        .map_or((20.0, 0), |(_, t, l)| (t, l))
}

fn drought_near(pos: Pos) -> bool {
    CAMP_DROUGHTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|c| (pos[0] - c[0]).abs() <= 128 && (pos[2] - c[2]).abs() <= 128)
}

/// `crop_grow_pre` hook: gates retuned crop random-tick growth by local temperature, light,
/// farmland moisture/fertility, and `crop_growth_percent`.
pub fn crop_grow_pre(level: &mut dyn LevelRandomHost, event: &mut CropGrowPreEvent<'_>) {
    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if matches!(event.dimension, LevelDimension::Overworld) && growth_stopped(&GROWTH_STOPS.lock().unwrap_or_else(|e| e.into_inner()), pos) {
        *event.result = TriState::False;
        return;
    }
    let cold = CAMP_COLD.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|c| crate::core::events::in_event_box([pos[0], pos[2]], [c[0], c[2]]));
    if matches!(event.dimension, LevelDimension::Overworld) && cold && level.can_see_sky(pos) == Some(true) {
        *event.result = TriState::False;
        return;
    }
    let below = [pos[0], pos[1] - 1, pos[2]];
    let moisture = level.block_state(below).and_then(|st| {
        let meta = level.block_states().metadata()?;
        st.property(&*meta, "moisture").ok().flatten()?.parse::<u8>().ok()
    });
    let drought = weather_events::drought_growth_factor(drought_near(pos), moisture);
    let def = level.state_block(event.state).and_then(core::def);
    let Some(def) = def.filter(|d| cfg.rebalance || d.id == "foundry_settlements:healing_herb") else {
        if drought < 1.0 && core::roll_at(pos, level.game_time().unwrap_or(0).max(0) as u64) >= drought {
            *event.result = TriState::False;
        }
        return;
    };

    let (temp_c, light_offset) = climate_near(pos);

    let sky_darken = level.sky_darken().unwrap_or(0);
    let raw_light = level.raw_brightness(pos, sky_darken).clamp(0, 15);
    let light = (raw_light + light_offset).clamp(0, 15) as u8;

    let fertility = moisture.map_or(core::FERTILITY_HYDRATED, core::farmland_fertility);

    let time = level.game_time().unwrap_or(0).max(0) as u64;
    let roll = core::roll_at(pos, time);
    *event.result = if roll < core::growth_chance(def, temp_c, light, fertility, cfg.growth_percent) * drought {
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

/// Jade inspection line for any crop block in [`core::CROP_DEFS`]: shows growth % and any
/// limiting condition (temperature, light, dry soil).
pub fn jade_line(host: &mut dyn ServerHost, pos: Pos) -> Option<Line> {
    let host: &dyn ServerHost = host;
    let level = host.level(super::DIMENSION)?;
    let state = level.block_state(host, pos)?;
    let block_id = state.block().id(host)?;
    let def = core::def(block_id)?;
    let meta = host.block_states().metadata()?;
    let age = state.property(&*meta, "age").ok().flatten()?.parse::<u8>().ok()?;
    let (temp_c, light_offset) = climate_near(pos);
    let below = [pos[0], pos[1] - 1, pos[2]];
    let fertility = level
        .block_state(host, below)
        .and_then(|st| st.property(&*meta, "moisture").ok().flatten()?.parse::<u8>().ok())
        .map(core::farmland_fertility)
        .unwrap_or(core::FERTILITY_HYDRATED);
    // The light the growth hook sees; enough light where it can't be read, so temperature and soil still show.
    let light = match (level.brightness(host, LightLayer::Block, pos), level.brightness(host, LightLayer::Sky, pos)) {
        (Some(block), Some(sky)) => (block.max(sky - level.get_sky_darken(host).unwrap_or(0)) + light_offset).clamp(0, 15) as u8,
        _ => def.min_light,
    };
    Some(core::jade_status(def, age, temp_c, light, fertility))
}

/// Pure helper exposed for `reentry_tests`: reads the crop config snapshot without touching `STATE`.
#[cfg(test)]
pub(crate) fn snapshot_for_test() -> (bool, i32, i32) {
    let c = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    (c.rebalance, c.growth_percent, c.yield_percent)
}
