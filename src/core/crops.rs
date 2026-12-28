//! FOOD2 + FOOD3: crop table for retuned vanilla crops (`wheat`, `potatoes`, `carrots`, `beetroots`)
//! and new survival crops (`rice`, `corn`, `strawberry`, `soybean`) with distinct growth time, yield,
//! fertility, light and temperature profiles. Pure data and math; `engine/crops.rs` hooks
//! `crop_grow_pre`, `block_drops`, and Jade crop inspection.

use super::camp::{Camp, ZoneKind};
use super::fertility::Bed;
use super::{Line, World};
use crate::line;

/// Of each crop seed this much stays in the stores while the camp has a field.
pub const SEED_RESERVE: u32 = 4;

impl Camp {
    /// How much of `item` may be eaten, cooked or sold: all of it, except the seed a field needs.
    pub(crate) fn seed_spare(&self, w: &dyn World, item: &str) -> u32 {
        if !self.keeps_seed(item) {
            return u32::MAX;
        }
        // Every terminal shows the same network: only the first one counts.
        let mut network = false;
        let stored: u32 = self.food_supply_containers(w).into_iter()
            .filter(|p| !self.is_terminal(*p) || !std::mem::replace(&mut network, true))
            .map(|p| self.available(w, p, item)).sum();
        stored.saturating_sub(SEED_RESERVE)
    }

    /// Whether some of `item` is kept back for sowing.
    pub(crate) fn keeps_seed(&self, item: &str) -> bool {
        super::CROPS.iter().any(|(seed, _)| *seed == item) && self.zones.iter().any(|z| z.kind == ZoneKind::Farm)
    }
}

/// Expected vanilla random ticks per block per Minecraft day (24 000 ticks * 3 / 4096).
pub const RANDOM_TICKS_PER_DAY: f32 = 24_000.0 * 3.0 / 4096.0;

/// Soil fertility level for hydrated farmland.
pub const FERTILITY_HYDRATED: f32 = 1.0;
/// Soil fertility level for dry farmland.
pub const FERTILITY_DRY: f32 = 0.5;
/// Soil fertility level for enriched/composted farmland.
pub const FERTILITY_ENRICHED: f32 = 1.3;

/// Growth, yield and environmental requirements for a crop block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropDef {
    /// Crop block id (e.g. `"minecraft:wheat"`).
    pub id: &'static str,
    /// Seed item id (e.g. `"minecraft:wheat_seeds"`).
    pub seed: &'static str,
    /// Harvested produce item id (e.g. `"minecraft:wheat"`).
    pub produce: &'static str,
    /// Target days to grow from age 0 to `max_age` at optimal temp, sufficient light, fertility 1.0.
    pub growth_days: f32,
    /// Maximum `age` property value of the crop block (7 for wheat/potatoes/carrots, 3 for beetroots).
    pub max_age: u8,
    /// Retuned produce drop count range (inclusive) at 100% `crop_yield_percent`.
    pub yield_min: u32,
    pub yield_max: u32,
    /// Seed drop count range on mature harvest when seed != produce (0..=0 when produce IS seed).
    pub seed_min: u32,
    pub seed_max: u32,
    /// How strongly soil fertility alters growth speed (0.0 = insensitive, 1.0 = full scaling).
    pub fertility_sensitivity: f32,
    /// Minimum light level required to grow (0..=15).
    pub min_light: u8,
    /// Minimum temperature (C): growth stops at or below this.
    pub min_temp_c: f32,
    /// Lower bound of optimal temperature band (C).
    pub optimal_min_c: f32,
    /// Upper bound of optimal temperature band (C).
    pub optimal_max_c: f32,
    /// Maximum temperature (C): growth stops at or above this.
    pub max_temp_c: f32,
    /// Whether the produce can be eaten raw without a raw-food mood penalty.
    pub raw_safe: bool,
}

/// Retuned existing vanilla crops.
pub const CROP_DEFS: &[CropDef] = &[
    // Wheat: moderate-long growth (~5.5 days), modest grain yield, very long shelf life, moderate fertility sensitivity.
    CropDef {
        id: "minecraft:wheat",
        seed: "minecraft:wheat_seeds",
        produce: "minecraft:wheat",
        growth_days: 5.5,
        max_age: 7,
        yield_min: 1,
        yield_max: 2,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.5,
        min_light: 9,
        min_temp_c: 2.0,
        optimal_min_c: 12.0,
        optimal_max_c: 28.0,
        max_temp_c: 40.0,
        raw_safe: false,
    },
    // Potato: hardy, low fertility sensitivity, cool-tolerant, ~5 days, nerfed yield (1-2 vs vanilla 1-5).
    CropDef {
        id: "minecraft:potatoes",
        seed: "minecraft:potato",
        produce: "minecraft:potato",
        growth_days: 5.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 2,
        seed_min: 0,
        seed_max: 0,
        fertility_sensitivity: 0.25,
        min_light: 8,
        min_temp_c: -2.0,
        optimal_min_c: 8.0,
        optimal_max_c: 24.0,
        max_temp_c: 36.0,
        raw_safe: false,
    },
    // Carrot: fast-medium growth (~4 days), moderate yield (1-2), moderate fertility sensitivity.
    CropDef {
        id: "minecraft:carrots",
        seed: "minecraft:carrot",
        produce: "minecraft:carrot",
        growth_days: 4.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 2,
        seed_min: 0,
        seed_max: 0,
        fertility_sensitivity: 0.5,
        min_light: 9,
        min_temp_c: 0.0,
        optimal_min_c: 10.0,
        optimal_max_c: 26.0,
        max_temp_c: 38.0,
        raw_safe: false,
    },
    // Beetroot: cold-hardy root crop, low fertility sensitivity, reliable in harsh biomes.
    CropDef {
        id: "minecraft:beetroots",
        seed: "minecraft:beetroot_seeds",
        produce: "minecraft:beetroot",
        growth_days: 4.5,
        max_age: 3,
        yield_min: 1,
        yield_max: 1,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.2,
        min_light: 7,
        min_temp_c: -5.0,
        optimal_min_c: 5.0,
        optimal_max_c: 22.0,
        max_temp_c: 34.0,
        raw_safe: false,
    },
    CropDef {
        id: "foundry_settlements:healing_herb",
        seed: "foundry_settlements:healing_herb_seeds",
        produce: "foundry_settlements:herbal_medicine",
        growth_days: 5.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 2,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.5,
        min_light: 9,
        min_temp_c: 0.0,
        optimal_min_c: 12.0,
        optimal_max_c: 26.0,
        max_temp_c: 38.0,
        raw_safe: false,
    },
    // DRUGS1: brimleaf likes warmth and good soil, the calming herb grows nearly anywhere.
    CropDef {
        id: "foundry_settlements:brimleaf",
        seed: "foundry_settlements:brimleaf_seeds",
        produce: "foundry_settlements:brimleaf",
        growth_days: 5.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 3,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 1.0,
        min_light: 9,
        min_temp_c: 8.0,
        optimal_min_c: 18.0,
        optimal_max_c: 32.0,
        max_temp_c: 42.0,
        raw_safe: false,
    },
    CropDef {
        id: "foundry_settlements:calming_herb",
        seed: "foundry_settlements:calming_herb_seeds",
        produce: "foundry_settlements:calming_herb",
        growth_days: 4.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 3,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.4,
        min_light: 9,
        min_temp_c: 0.0,
        optimal_min_c: 10.0,
        optimal_max_c: 28.0,
        max_temp_c: 40.0,
        raw_safe: false,
    },
    // FOOD3: New survival crops.
    // Rice: fast ~3-day growth, high fertility sensitivity, low per-harvest yield (early survival).
    CropDef {
        id: "foundry_settlements:rice",
        seed: "foundry_settlements:rice_seeds",
        produce: "foundry_settlements:rice",
        growth_days: 3.0,
        max_age: 7,
        yield_min: 1,
        yield_max: 2,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.85,
        min_light: 9,
        min_temp_c: 8.0,
        optimal_min_c: 18.0,
        optimal_max_c: 32.0,
        max_temp_c: 44.0,
        raw_safe: false,
    },
    // Corn: slow ~9.5-day growth, high yield per harvest, high fertility sensitivity, long shelf life.
    CropDef {
        id: "foundry_settlements:corn",
        seed: "foundry_settlements:corn_seeds",
        produce: "foundry_settlements:corn",
        growth_days: 9.5,
        max_age: 7,
        yield_min: 3,
        yield_max: 5,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.8,
        min_light: 10,
        min_temp_c: 5.0,
        optimal_min_c: 15.0,
        optimal_max_c: 30.0,
        max_temp_c: 42.0,
        raw_safe: false,
    },
    // Strawberry: medium ~4.5-day growth, raw-safe (no raw-food mood penalty), short shelf life.
    CropDef {
        id: "foundry_settlements:strawberry",
        seed: "foundry_settlements:strawberry_seeds",
        produce: "foundry_settlements:strawberry",
        growth_days: 4.5,
        max_age: 7,
        yield_min: 2,
        yield_max: 3,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.5,
        min_light: 8,
        min_temp_c: 0.0,
        optimal_min_c: 10.0,
        optimal_max_c: 26.0,
        max_temp_c: 36.0,
        raw_safe: true,
    },
    // Soybean: medium-long ~6-day growth, protein-rich crop for Cook stews/meals, long shelf life.
    CropDef {
        id: "foundry_settlements:soybean",
        seed: "foundry_settlements:soybean_seeds",
        produce: "foundry_settlements:soybean",
        growth_days: 6.0,
        max_age: 7,
        yield_min: 2,
        yield_max: 3,
        seed_min: 1,
        seed_max: 2,
        fertility_sensitivity: 0.6,
        min_light: 9,
        min_temp_c: 4.0,
        optimal_min_c: 14.0,
        optimal_max_c: 28.0,
        max_temp_c: 40.0,
        raw_safe: false,
    },
];

/// Survival crop seed item ids dropped rarely by wild grass and sold by bulk traders.
pub const SURVIVAL_SEEDS: &[&str] = &[
    "foundry_settlements:rice_seeds",
    "foundry_settlements:corn_seeds",
    "foundry_settlements:strawberry_seeds",
    "foundry_settlements:soybean_seeds",
    "foundry_settlements:healing_herb_seeds",
    "foundry_settlements:brimleaf_seeds",
    "foundry_settlements:calming_herb_seeds",
];

/// Wild grass chance (8%) to drop one of the survival crop seeds when broken.
pub const GRASS_SEED_CHANCE: f32 = 0.08;

/// Rolls whether breaking `block_id` (`short_grass` / `tall_grass`) drops a survival crop seed.
pub fn grass_seed_drop(block_id: &str, roll: f32, kind_roll: f32) -> Option<&'static str> {
    if !matches!(block_id, "minecraft:short_grass" | "minecraft:tall_grass") {
        return None;
    }
    if roll < 0.0 || roll >= GRASS_SEED_CHANCE {
        return None;
    }
    let idx = ((kind_roll.clamp(0.0, 0.9999) * SURVIVAL_SEEDS.len() as f32).floor() as usize)
        .min(SURVIVAL_SEEDS.len() - 1);
    Some(SURVIVAL_SEEDS[idx])
}

/// Jade inspection line for a crop block: growth percentage and limiting condition (if any).
pub fn jade_status(def: &CropDef, age: u8, temp_c: f32, light: u8, bed: &Bed) -> Line {
    if age >= def.max_age {
        return line!("message.foundry_settlements.jade_crop_mature", "Mature (100%)");
    }
    let pct = u32::from(age) * 100 / u32::from(def.max_age.max(1));
    if matches!(bed, Bed::Basin { speed } if *speed <= 0.0) {
        line!("message.foundry_settlements.jade_crop_unpowered", "Growth %s%% - Basin has no power", pct)
    } else if temp_c <= def.min_temp_c {
        line!("message.foundry_settlements.jade_crop_cold", "Growth %s%% - Too cold", pct)
    } else if temp_c >= def.max_temp_c {
        line!("message.foundry_settlements.jade_crop_hot", "Growth %s%% - Too hot", pct)
    } else if light < def.min_light {
        line!("message.foundry_settlements.jade_crop_dark", "Growth %s%% - Low light", pct)
    } else if matches!(bed, Bed::Soil { dry: true, .. }) {
        line!("message.foundry_settlements.jade_crop_dry", "Growth %s%% - Dry soil", pct)
    } else {
        line!("message.foundry_settlements.jade_crop_growing", "Growth %s%%", pct)
    }
}

/// Jade's lines on a crop; it shows the plain growth of vanilla crops itself, so ours only adds what holds them back.
pub fn jade_card(def: &CropDef, age: u8, temp_c: f32, light: u8, bed: &Bed) -> Vec<Line> {
    let status = jade_status(def, age, temp_c, light, bed);
    let plain = matches!(status.key, "message.foundry_settlements.jade_crop_mature" | "message.foundry_settlements.jade_crop_growing");
    let shown = plain && def.id.starts_with("minecraft:");
    (!shown).then_some(status).into_iter().chain([bed.line()]).collect()
}

/// Look up a crop definition by block id (e.g. `"minecraft:wheat"`).
pub fn def(block_id: &str) -> Option<&'static CropDef> {
    CROP_DEFS.iter().find(|c| c.id == block_id)
}

/// Whether the mod decides this crop's growth: all of them with `food_rebalance`, else only its own herbs.
pub fn is_tuned(def: &CropDef, food_rebalance: bool) -> bool {
    food_rebalance || matches!(def.id, "foundry_settlements:healing_herb" | "foundry_settlements:brimleaf" | "foundry_settlements:calming_herb")
}

/// Look up a crop definition by seed item id (e.g. `"minecraft:wheat_seeds"`).
pub fn by_seed(seed_id: &str) -> Option<&'static CropDef> {
    CROP_DEFS.iter().find(|c| c.seed == seed_id)
}

/// Temperature multiplier in `0.0..=1.0`:
/// - `0.0` at or below `min_temp_c` or at or above `max_temp_c`;
/// - `1.0` inside `optimal_min_c..=optimal_max_c`;
/// - linear ramp between min..optimal_min and optimal_max..max.
pub fn temp_factor(def: &CropDef, temp_c: f32) -> f32 {
    if temp_c <= def.min_temp_c || temp_c >= def.max_temp_c {
        0.0
    } else if temp_c < def.optimal_min_c {
        let span = (def.optimal_min_c - def.min_temp_c).max(0.01);
        ((temp_c - def.min_temp_c) / span).clamp(0.0, 1.0)
    } else if temp_c > def.optimal_max_c {
        let span = (def.max_temp_c - def.optimal_max_c).max(0.01);
        ((def.max_temp_c - temp_c) / span).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Light multiplier: `0.0` below `min_light`, `1.0` at or above.
pub fn light_factor(def: &CropDef, light: u8) -> f32 {
    if light < def.min_light { 0.0 } else { 1.0 }
}

/// Fertility multiplier scaled by `fertility_sensitivity`:
/// `1.0 + (soil_fertility - 1.0) * sensitivity`, floored at `0.1`.
pub fn fertility_factor(def: &CropDef, soil_fertility: f32) -> f32 {
    (1.0 + (soil_fertility - 1.0) * def.fertility_sensitivity).max(0.1)
}

/// Combined growth-rate multiplier (0.0 when blocked by temp or light).
pub fn growth_rate(def: &CropDef, temp_c: f32, light: u8, soil_fertility: f32, growth_percent: i32) -> f32 {
    let tf = temp_factor(def, temp_c);
    let lf = light_factor(def, light);
    if tf <= 0.0 || lf <= 0.0 {
        return 0.0;
    }
    let ff = fertility_factor(def, soil_fertility);
    let pct = growth_percent.clamp(25, 300) as f32 / 100.0;
    tf * lf * ff * pct
}

/// Per-random-tick probability of advancing one growth stage (`0.0..=1.0`).
pub fn growth_chance(def: &CropDef, temp_c: f32, light: u8, soil_fertility: f32, growth_percent: i32) -> f32 {
    let rate = growth_rate(def, temp_c, light, soil_fertility, growth_percent);
    if rate <= 0.0 || def.growth_days <= 0.0 {
        return 0.0;
    }
    let base_per_tick = f32::from(def.max_age) / (def.growth_days * RANDOM_TICKS_PER_DAY);
    (base_per_tick * rate).clamp(0.0, 1.0)
}

/// Whether a crop random tick with uniform `roll` in `[0.0, 1.0)` advances a stage.
pub fn allow_growth_step(def: &CropDef, temp_c: f32, light: u8, soil_fertility: f32, growth_percent: i32, roll: f32) -> bool {
    let p = growth_chance(def, temp_c, light, soil_fertility, growth_percent);
    p > 0.0 && roll < p
}

/// Retuned produce yield for a mature crop harvest, scaled by `crop_yield_percent` (25..=300).
pub fn roll_yield(def: &CropDef, yield_percent: i32, roll: f32) -> u32 {
    let span = def.yield_max.saturating_sub(def.yield_min);
    let base = if span == 0 {
        def.yield_min
    } else {
        let idx = ((roll.clamp(0.0, 0.9999) * (span + 1) as f32).floor() as u32).min(span);
        def.yield_min + idx
    };
    let scaled = (base as f32 * yield_percent.clamp(25, 300) as f32 / 100.0).round() as u32;
    scaled.max(1)
}

/// Retuned seed drop count for a mature crop harvest whose seed differs from its produce.
/// Returns `0` for crops where `seed == produce` (e.g. potato, carrot).
pub fn roll_seeds(def: &CropDef, roll: f32) -> u32 {
    if def.seed_max == 0 {
        return 0;
    }
    let span = def.seed_max.saturating_sub(def.seed_min);
    if span == 0 {
        return def.seed_min;
    }
    let idx = ((roll.clamp(0.0, 0.9999) * (span + 1) as f32).floor() as u32).min(span);
    def.seed_min + idx
}

/// Soil fertility from farmland moisture (`moisture > 0` => hydrated, `0` => dry).
pub fn farmland_fertility(moisture: u8) -> f32 {
    if moisture > 0 { FERTILITY_HYDRATED } else { FERTILITY_DRY }
}

/// Deterministic roll in `[0.0, 1.0)` from block position and game time (or salt).
pub fn roll_at(pos: [i32; 3], salt: u64) -> f32 {
    let mut z = (pos[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (pos[1] as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (pos[2] as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ salt.wrapping_mul(0x517C_C1B7_2722_0A95);
    z ^= z >> 30;
    z = z.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z ^= z >> 27;
    z = z.wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}
