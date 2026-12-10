//! Data-driven sculpture material registry: wood types, stone types, metals, and every ore from
//! `core::ores`. Each material gets a stable blockstate slot (`0..MAX_SLOTS`) and RGB tint so
//! sculptures render with a per-material visual variant without generating new textures.

use super::ores;
use super::sculpture::Material;
use super::short;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, RwLock};

const SHIPPED_BUNDLE: &str = include_str!("../../data/foundry_settlements/foundry_sculpture_materials_bundle.json");

/// Number of `material` blockstate enum slots (`"0"`..`"31"`).
pub const MAX_SLOTS: usize = 32;
/// Neutral white tint (no color shift).
pub const NO_TINT: u32 = 0xFF_FFFF;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialRow {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub item: String,
    #[serde(default)]
    pub material_key: Option<String>,
    pub category: String,
    #[serde(default = "default_volume")]
    pub volume: u32,
    #[serde(default = "default_beauty")]
    pub beauty_factor: f32,
    pub tint: [u8; 3],
}

fn default_volume() -> u32 {
    1
}

fn default_beauty() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct SculptureMaterial {
    pub id: String,
    pub label: String,
    pub item: String,
    pub material_key: Option<String>,
    pub category: Material,
    pub volume: u32,
    pub beauty_factor: f32,
    pub tint: u32,
    pub slot: usize,
}

fn rgb(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

fn parse_category(s: &str) -> Material {
    Material::parse(s).unwrap_or(Material::Stone)
}

fn hash_tint(key: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in key.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16777619);
    }
    let r = 96 + ((h >> 16) & 0x7F);
    let g = 96 + ((h >> 8) & 0x7F);
    let b = 96 + (h & 0x7F);
    (r << 16) | (g << 8) | b
}

fn ore_tint(ore: &ores::OreRow) -> u32 {
    if let Some(tex) = &ore.texture {
        if !tex.palette.is_empty() {
            // Pick an upper-mid palette stop so the tinted stone sculpture stays bright and readable.
            let idx = (tex.palette.len() * 2 / 3).min(tex.palette.len() - 1);
            return rgb(tex.palette[idx]);
        }
    }
    hash_tint(&ore.drop_item)
}

fn base_rows() -> &'static Vec<MaterialRow> {
    static BASE: OnceLock<Vec<MaterialRow>> = OnceLock::new();
    BASE.get_or_init(|| serde_json::from_str(SHIPPED_BUNDLE).expect("shipped sculpture materials bundle must parse"))
}

fn custom_store() -> &'static RwLock<Option<Arc<Vec<MaterialRow>>>> {
    static STORE: OnceLock<RwLock<Option<Arc<Vec<MaterialRow>>>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(None))
}

/// Overrides the base material rows (used by datapack reload or tests); `None` restores the shipped bundle.
pub fn set_custom_rows(rows: Option<Vec<MaterialRow>>) {
    if let Ok(mut guard) = custom_store().write() {
        *guard = rows.map(Arc::new);
    }
}

/// Returns all active sculpture materials: base rows plus every ore currently in `core::ores`.
pub fn all() -> Vec<SculptureMaterial> {
    let mut out: Vec<SculptureMaterial> = Vec::new();
    let mut seen = BTreeMap::<String, usize>::new();
    let rows: Vec<MaterialRow> = custom_store()
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|a| (**a).clone()))
        .unwrap_or_else(|| base_rows().clone());

    for row in rows {
        let key = row.id.to_ascii_lowercase();
        let slot = out.len().min(MAX_SLOTS - 1);
        let label = if row.label.is_empty() { key.replace('_', " ") } else { row.label };
        let entry = SculptureMaterial {
            id: key.clone(),
            label,
            item: row.item,
            material_key: row.material_key,
            category: parse_category(&row.category),
            volume: row.volume.max(1),
            beauty_factor: row.beauty_factor,
            tint: rgb(row.tint),
            slot,
        };
        if let Some(&idx) = seen.get(&key) {
            let prev_slot = out[idx].slot;
            out[idx] = SculptureMaterial { slot: prev_slot, ..entry };
        } else {
            seen.insert(key, out.len());
            out.push(entry);
        }
    }

    for ore in ores::registry().rows() {
        let key = short(&ore.drop_item).to_ascii_lowercase();
        if seen.contains_key(&key) {
            continue;
        }
        let slot = out.len().min(MAX_SLOTS - 1);
        let beauty_factor = match ore.trade_value {
            Some(v) if v >= 20 => 1.4,
            Some(v) if v >= 10 => 1.25,
            _ => 1.15,
        };
        seen.insert(key.clone(), out.len());
        out.push(SculptureMaterial {
            id: key.clone(),
            label: key.replace('_', " "),
            item: ore.drop_item.clone(),
            material_key: Some(ore.drop_item.clone()),
            category: Material::Metal,
            volume: 1,
            beauty_factor,
            tint: ore_tint(&ore),
            slot,
        });
    }

    out
}

/// Resolves a material by id, legacy category alias (`wood`/`stone`/`metal`), or full item id.
pub fn resolve(name: &str) -> Option<SculptureMaterial> {
    let key = match name.to_ascii_lowercase().as_str() {
        "wood" => "oak".to_owned(),
        "metal" => "iron".to_owned(),
        other => other.to_owned(),
    };
    let list = all();
    list.iter()
        .find(|m| m.id == key || m.item.eq_ignore_ascii_case(name))
        .cloned()
}

/// Default sculpture material for a legacy `Material` category.
pub fn for_category(material: Material) -> SculptureMaterial {
    let key = match material {
        Material::Wood => "oak",
        Material::Stone => "stone",
        Material::Metal => "iron",
    };
    resolve(key).unwrap_or(SculptureMaterial {
        id: material.name().to_owned(),
        label: material.name().to_owned(),
        item: material.item().to_owned(),
        material_key: None,
        category: material,
        volume: material.volume(),
        beauty_factor: material.beauty_factor(),
        tint: NO_TINT,
        slot: 0,
    })
}

impl SculptureMaterial {
    pub fn properties<'a>(&self, data: &'a super::materials::MaterialData) -> Option<&'a super::materials::Material> {
        data.get(self.material_key.as_deref().unwrap_or(&self.item))
    }

    pub fn beauty(&self, size: super::sculpture::Size, quality: super::sculpture::Quality, data: &super::materials::MaterialData) -> i32 {
        let (factor, offset) = self.properties(data).map(|p| (p.beauty_factor, p.beauty_offset)).unwrap_or((self.beauty_factor, 0.0));
        ((size.base_beauty() * factor + offset) * quality.beauty_factor()).round() as i32
    }

    pub fn work_ticks(&self, size: super::sculpture::Size, data: &super::materials::MaterialData) -> u32 {
        let factor = self.properties(data).map_or(1.0, |p| p.work_to_make_factor);
        (size.work_ticks() as f32 * factor).round().max(1.0) as u32
    }
}

/// Resolves an optional `material_id` with fallback to the legacy `Material` category.
pub fn resolve_or_category(material_id: Option<&str>, fallback: Material) -> SculptureMaterial {
    material_id.and_then(resolve).unwrap_or_else(|| for_category(fallback))
}

/// RGB tint color (`0xRRGGBB`) for a blockstate `material` slot.
pub fn tint_for_slot(slot: usize) -> u32 {
    all().into_iter().find(|m| m.slot == slot).map(|m| m.tint).unwrap_or(NO_TINT)
}
