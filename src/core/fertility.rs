//! Soil: how good the bed under a crop is, and which seed suits it.

use super::camp::Camp;
use super::crops::{self, CropDef};
use super::event_scope::Sky;
use super::hydroponics;
use super::temperature::{DAY_SWING_C, swing};
use super::{Line, Pos, World};
use crate::line;

pub const RICH_LOAM: &str = "foundry_settlements:rich_loam";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Soil {
    Poor,
    #[default]
    Standard,
    Rich,
}

impl Soil {
    /// Tilling turns every soil into the same farmland, so the block beneath the farmland tells.
    pub fn beneath(id: &str) -> Soil {
        match id {
            RICH_LOAM | "minecraft:podzol" | "minecraft:rooted_dirt" | "minecraft:mud" | "minecraft:moss_block" | "minecraft:mycelium" => Soil::Rich,
            "minecraft:coarse_dirt" | "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel" => Soil::Poor,
            _ => Soil::Standard,
        }
    }

    pub fn fertility(self) -> f32 {
        match self {
            Soil::Poor => 0.7,
            Soil::Standard => crops::FERTILITY_HYDRATED,
            Soil::Rich => 1.4,
        }
    }
}

/// What a crop stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedKind {
    Loam,
    Basin,
    /// Farmland, or whatever else holds a crop.
    Ground,
}

impl BedKind {
    pub fn of(id: &str) -> BedKind {
        match id {
            RICH_LOAM => BedKind::Loam,
            super::power_machines::HYDROPONIC_BASIN => BedKind::Basin,
            _ => BedKind::Ground,
        }
    }
}

/// How well a crop's bed feeds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bed {
    Soil { fertility: f32, dry: bool },
    /// The growth speed of a basin, the same for every crop; 0 without power.
    Basin { speed: f32 },
}

impl Bed {
    /// `moisture` is None for a bed that is not farmland; `basin_speed` counts for basins only.
    pub fn new(kind: BedKind, beneath: Soil, moisture: Option<u8>, basin_speed: f32) -> Bed {
        match kind {
            BedKind::Basin => Bed::Basin { speed: basin_speed },
            BedKind::Loam => Bed::Soil { fertility: Soil::Rich.fertility(), dry: false },
            BedKind::Ground => match moisture {
                Some(m) => Bed::Soil { fertility: beneath.fertility() * crops::farmland_fertility(m), dry: m == 0 },
                None => Bed::Soil { fertility: crops::FERTILITY_HYDRATED, dry: false },
            },
        }
    }

    /// The chance that one random tick grows the crop a stage.
    pub fn growth_chance(&self, def: &CropDef, temp_c: f32, light: u8, growth_percent: i32) -> f32 {
        match *self {
            Bed::Soil { fertility, .. } => crops::growth_chance(def, temp_c, light, fertility, growth_percent),
            Bed::Basin { speed } => (crops::growth_chance(def, temp_c, light, crops::FERTILITY_HYDRATED, growth_percent) * speed).min(1.0),
        }
    }

    pub fn line(&self) -> Line {
        let share = match *self {
            Bed::Soil { fertility, .. } => fertility,
            Bed::Basin { speed } => speed,
        };
        line!("message.foundry_settlements.jade_fertility", "Fertility %s%%", (share * 100.0).round() as u32)
    }
}

/// The seed of `stock` (in the farmers' order) that suits the soil: hardy ones on poor soil, demanding ones on rich.
pub fn seed_for<'a>(stock: &[&'a str], soil: Soil) -> Option<&'a str> {
    let needs = |seed: &str| crops::by_seed(seed).map_or(1.0, |d| d.fertility_sensitivity);
    let seeds = stock.iter().copied();
    match soil {
        Soil::Standard => stock.first().copied(),
        Soil::Poor => seeds.min_by(|a, b| needs(a).total_cmp(&needs(b))),
        Soil::Rich => seeds.min_by(|a, b| needs(b).total_cmp(&needs(a))),
    }
}

/// Whether a crop can grow somewhere between the coolest and the warmest hour of the day.
pub fn grows_between(def: &CropDef, coolest: f32, warmest: f32) -> bool {
    warmest > def.min_temp_c && coolest < def.max_temp_c
}

impl Camp {
    /// The coolest and the warmest a crop at `pos` gets in a day; `sky` comes with the time of day it was read at.
    fn crop_day(&self, w: &dyn World, pos: Pos, (sky, day_time): &(Sky, u64)) -> Option<(f32, f32)> {
        let under_sky = w.sky_over([pos[0], pos[1] - 1, pos[2]]).unwrap_or(true);
        let t = sky.crop_c(pos, under_sky, self.rt.rules.winter_crop_freeze)?;
        let (low, high) = if sky.room_c(pos).is_some() {
            (t, t)
        } else {
            let mean = t - swing(*day_time);
            (mean - DAY_SWING_C, mean + DAY_SWING_C)
        };
        // Planned at night too: what counts is that the lamp runs by day.
        Some((low, if self.rt.greenhouse.reaches(pos) { high.max(hydroponics::LAMP_C) } else { high }))
    }

    /// What to sow at `pos` (the free cell over a bed) out of `stock`, if any of it can grow there now.
    pub(super) fn seed_at(&self, w: &dyn World, pos: Pos, bed: BedKind, stock: &[&'static str], sky: Option<&(Sky, u64)>) -> Option<&'static str> {
        let soil = match bed {
            BedKind::Loam | BedKind::Basin => Soil::Rich,
            BedKind::Ground => w.block_id([pos[0], pos[1] - 2, pos[2]]).map_or(Soil::Standard, |id| Soil::beneath(&id)),
        };
        let day = sky.and_then(|s| self.crop_day(w, pos, s));
        let sown: Vec<&'static str> = stock
            .iter()
            .copied()
            .filter(|s| match (crops::by_seed(s), day) {
                (Some(def), Some((low, high))) if crops::is_tuned(def, self.rt.rules.food_rebalance) => grows_between(def, low, high),
                _ => true,
            })
            .collect();
        seed_for(&sown, soil)
    }
}
