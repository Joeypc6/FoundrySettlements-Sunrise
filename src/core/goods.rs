//! #235/#229: what each item made of a material is made of (`data/<ns>/foundry_goods`). It gives the
//! item its trade price, its weight and the ingredient that repairs it.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde::Deserialize;

use super::materials::{MaterialData, valid_id};

pub const FOLDER: &str = "foundry_goods";
/// The currency metal has no material row: a unit is one silver coin.
pub const SILVER: &str = "foundry_settlements:silver";
/// Share of walking speed a kilogram of worn material takes, and the most all of it takes. [chosen]
const SLOW_PER_KG: f32 = 0.005;
const SLOW_MAX: f32 = 0.3;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Good {
    pub material: String,
    pub units: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Goods {
    rows: BTreeMap<String, Good>,
}

impl Goods {
    /// Every file is a map of item id to [`Good`]; a later file's row wins.
    pub fn load<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> (Self, Vec<String>) {
        let mut goods = Self::default();
        let mut problems = Vec::new();
        for (namespace, path, text) in files {
            let rows: BTreeMap<String, Good> = match serde_json::from_str(text) {
                Ok(rows) => rows,
                Err(e) => {
                    problems.push(format!("{namespace}:{path}: {e}"));
                    continue;
                }
            };
            for (item, good) in rows {
                let id = |id: &str| {
                    id.split_once(':')
                        .is_some_and(|(ns, path)| valid_id(ns, path))
                };
                if !id(&item) || !id(&good.material) || !good.units.is_finite() || good.units <= 0.0
                {
                    problems.push(format!("{namespace}:{path}: bad row {item}"));
                    continue;
                }
                goods.rows.insert(item, good);
            }
        }
        (goods, problems)
    }

    /// The rows the mod ships, for readers that have no reloaded data.
    pub fn shipped() -> Self {
        Self::load([(
            "foundry_settlements",
            "materials",
            include_str!("../../data/foundry_settlements/foundry_goods/materials.json"),
        )])
        .0
    }

    pub fn get(&self, item: &str) -> Option<&Good> {
        self.rows.get(item)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Good)> {
        self.rows.iter().map(|(item, good)| (item.as_str(), good))
    }

    /// The item that is `item`'s material, for anvil repair.
    pub fn ingredient<'a>(&'a self, item: &str, materials: &'a MaterialData) -> Option<&'a str> {
        let good = self.get(item)?;
        let row = materials.get(&good.material)?;
        Some(
            row.items
                .first()
                .map_or(good.material.as_str(), String::as_str),
        )
    }

    /// Silver a trader counts for `item`: its units at the material's market value, and never above
    /// what the ingredient itself trades for, so making and selling it earns nothing.
    pub fn value(&self, item: &str, materials: &MaterialData) -> Option<u32> {
        let good = self.get(item)?;
        let unit = if good.material == SILVER {
            1.0
        } else {
            let market = materials.get(&good.material)?.market_value;
            self.ingredient(item, materials)
                .and_then(super::traders::listed)
                .map_or(market, |v| market.min(v as f32))
        };
        let value = (good.units * unit + 1e-3).floor() as u32;
        (value > 0).then_some(value)
    }

    /// Kilograms of one `item`.
    pub fn mass(&self, item: &str, materials: &MaterialData) -> Option<f32> {
        let good = self.get(item)?;
        if good.material == SILVER {
            return Some(good.units * super::caravan::SILVER_WEIGHT);
        }
        let row = materials.get(&good.material)?;
        Some(good.units * row.volume * row.mass)
    }

    /// Walking speed factor of a body wearing `worn`.
    pub fn worn_speed<'a>(
        &self,
        worn: impl IntoIterator<Item = &'a str>,
        materials: &MaterialData,
    ) -> f32 {
        let kg: f32 = worn
            .into_iter()
            .filter_map(|item| self.mass(item, materials))
            .sum();
        1.0 - (kg * SLOW_PER_KG).min(SLOW_MAX)
    }
}

struct Live {
    goods: Arc<Goods>,
    materials: Arc<MaterialData>,
}

static LIVE: LazyLock<RwLock<Live>> = LazyLock::new(|| {
    RwLock::new(Live {
        goods: Arc::new(Goods::shipped()),
        materials: Arc::new(MaterialData::shipped()),
    })
});

pub fn publish_goods(goods: Goods) {
    LIVE.write().unwrap_or_else(|e| e.into_inner()).goods = Arc::new(goods);
}

pub fn publish_materials(materials: Arc<MaterialData>) {
    LIVE.write().unwrap_or_else(|e| e.into_inner()).materials = materials;
}

fn live<R>(read: impl FnOnce(&Goods, &MaterialData) -> R) -> R {
    let live = LIVE.read().unwrap_or_else(|e| e.into_inner());
    read(&live.goods, &live.materials)
}

/// [`Goods::value`] on the loaded data.
pub fn value(item: &str) -> Option<u32> {
    live(|goods, materials| goods.value(item, materials))
}

/// [`Goods::mass`] on the loaded data.
pub fn mass(item: &str) -> Option<f32> {
    live(|goods, materials| goods.mass(item, materials))
}

/// [`Goods::ingredient`] on the loaded data.
pub fn ingredient(item: &str) -> Option<String> {
    live(|goods, materials| goods.ingredient(item, materials).map(str::to_string))
}

/// [`Goods::worn_speed`] on the loaded data.
pub fn worn_speed<'a>(worn: impl IntoIterator<Item = &'a str>) -> f32 {
    live(|goods, materials| goods.worn_speed(worn, materials))
}
