//! FOOD2: crop growth-rate (`crop_grow_pre`) and harvest yield (`block_drops`) hooks for retuned
//! vanilla crops (`wheat`, `potatoes`, `carrots`, `beetroots`).
//!
//! Touches no camp `STATE` lock inside hooks: reads only its own short-lived snapshot published
//! from `level_tick`.

use crate::core::Pos;
use crate::core::camp::Camp;
use crate::core::crops as core;
use crate::core::rules::Rules;
use crate::core::temperature::outdoor_c;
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
static CAMP_TEMPS: Mutex<Vec<(Pos, f32)>> = Mutex::new(Vec::new());

/// Publishes the current crop rules snapshot (and camp outdoor temperatures when a level is given).
pub fn publish(rules: &Rules) {
    let mut c = CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    c.rebalance = rules.food_rebalance;
    c.growth_percent = rules.crop_growth_percent;
    c.yield_percent = rules.crop_yield_percent;
}

/// Refreshes cached outdoor temperatures for active camps from `level_tick`.
pub fn publish_climates(host: &dyn Host, level: LevelRef, camps: &[Camp]) {
    let mut temps = Vec::with_capacity(camps.len());
    for camp in camps {
        if let Some(climate) = super::climate::read(host, level, camp.center) {
            temps.push((camp.center, outdoor_c(&climate)));
        }
    }
    *CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner()) = temps;
}

/// Resets the snapshots on server stop.
pub fn reset() {
    *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner()) = CropCfg::default();
    CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn temp_near(pos: Pos) -> f32 {
    let temps = CAMP_TEMPS.lock().unwrap_or_else(|e| e.into_inner());
    temps
        .iter()
        .filter_map(|&(center, t)| {
            let dx = (pos[0] - center[0]).abs();
            let dz = (pos[2] - center[2]).abs();
            (dx <= 128 && dz <= 128).then_some((dx + dz, t))
        })
        .min_by_key(|&(d, _)| d)
        .map_or(20.0, |(_, t)| t)
}

/// `crop_grow_pre` hook: gates retuned crop random-tick growth by local temperature, light,
/// farmland moisture/fertility, and `crop_growth_percent`.
pub fn crop_grow_pre(level: &mut dyn LevelRandomHost, event: &mut CropGrowPreEvent<'_>) {
    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.rebalance {
        return;
    }
    let Some(block_id) = level.state_block(event.state) else { return };
    let Some(def) = core::def(block_id) else { return };
    let pos = [event.pos.x, event.pos.y, event.pos.z];

    let temp_c = temp_near(pos);

    let sky_darken = level.sky_darken().unwrap_or(0);
    let light = level.raw_brightness(pos, sky_darken).clamp(0, 15) as u8;

    let below = [pos[0], pos[1] - 1, pos[2]];
    let fertility = level
        .block_state(below)
        .and_then(|st| {
            let meta = level.block_states().metadata()?;
            let m = st.property(&*meta, "moisture").ok().flatten()?.parse::<u8>().ok()?;
            Some(core::farmland_fertility(m))
        })
        .unwrap_or(core::FERTILITY_HYDRATED);

    let time = level.game_time().unwrap_or(0).max(0) as u64;
    let roll = core::roll_at(pos, time);
    *event.result = if core::allow_growth_step(def, temp_c, light, fertility, cfg.growth_percent, roll) {
        TriState::True
    } else {
        TriState::False
    };
}

/// `block_drops` hook: retunes mature crop harvest drops to match `CropDef` yields before colony
/// research bonuses are added.
pub fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let cfg = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.rebalance {
        return Flow::Continue;
    }
    let Some(block_id) = level.state_block(event.state) else { return Flow::Continue };
    let Some(def) = core::def(block_id) else { return Flow::Continue };

    // Only retune mature crops; immature breaks keep their single vanilla seed drop.
    let age = level
        .block_states()
        .metadata()
        .and_then(|meta| event.state.property(&*meta, "age").ok().flatten()?.parse::<u8>().ok());
    if age != Some(def.max_age) {
        return Flow::Continue;
    }

    let pos = [event.pos.x, event.pos.y, event.pos.z];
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

/// Pure helper exposed for `reentry_tests`: reads the crop config snapshot without touching `STATE`.
#[cfg(test)]
pub(crate) fn snapshot_for_test() -> (bool, i32, i32) {
    let c = *CROP_CFG.lock().unwrap_or_else(|e| e.into_inner());
    (c.rebalance, c.growth_percent, c.yield_percent)
}
