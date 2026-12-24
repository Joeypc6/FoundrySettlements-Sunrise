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

/// Returns active materials; existing slots depend on the order and contents of the source rows.
pub fn all() -> Vec<SculptureMaterial> {
    let rows: Vec<MaterialRow> = custom_store()
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|a| (**a).clone()))
        .unwrap_or_else(|| base_rows().clone());
    build_materials(rows, ores::registry().rows())
}

fn build_materials<'a>(rows: Vec<MaterialRow>, ores: impl Iterator<Item = &'a ores::OreRow>) -> Vec<SculptureMaterial> {
    let mut out: Vec<SculptureMaterial> = Vec::new();
    let mut seen = BTreeMap::<String, usize>::new();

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

    let mut extra = Vec::new();
    let mut ore_items = BTreeMap::new();
    for ore in ores {
        let key = short(&ore.drop_item).to_ascii_lowercase();
        let canonical = ore.drop_item.to_ascii_lowercase();
        if ore_items.insert(canonical.clone(), ()).is_some() {
            continue;
        }
        let beauty_factor = match ore.trade_value {
            Some(v) if v >= 20 => 1.4,
            Some(v) if v >= 10 => 1.25,
            _ => 1.15,
        };
        let entry = SculptureMaterial {
            id: canonical.clone(),
            label: key.replace('_', " "),
            item: ore.drop_item.clone(),
            material_key: Some(ore.drop_item.clone()),
            category: Material::Metal,
            volume: if canonical == super::silver::SILVER { super::silver::SMALL_VOLUME } else { 1 },
            beauty_factor,
            tint: ore_tint(ore),
            slot: 0,
        };
        if seen.contains_key(&key) {
            if !out.iter().any(|m| m.item.eq_ignore_ascii_case(&canonical)) {
                extra.push(entry);
            }
            continue;
        }
        let slot = out.len().min(MAX_SLOTS - 1);
        seen.insert(key.clone(), out.len());
        out.push(SculptureMaterial { slot, ..entry });
    }
    for mut entry in extra {
        entry.slot = out.len().min(MAX_SLOTS - 1);
        out.push(entry);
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
    resolve_in(&list, &key, name)
}

fn resolve_in(list: &[SculptureMaterial], key: &str, name: &str) -> Option<SculptureMaterial> {
    list.iter()
        .find(|m| m.id == key || m.item.eq_ignore_ascii_case(name))
        .or_else(|| list.iter().find(|m| m.id.contains(':') && short(&m.id) == key))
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

/// How many times its block's hardness a sculpture of `material` takes to break.
pub fn hit_point_factor(material: Option<&SculptureMaterial>, data: &super::materials::MaterialData) -> f32 {
    material.and_then(|m| m.properties(data)).map(|row| row.max_hp_factor).filter(|factor| *factor > 0.0).unwrap_or(1.0)
}

/// Resolves an optional `material_id` with fallback to the legacy `Material` category.
pub fn resolve_or_category(material_id: Option<&str>, fallback: Material) -> SculptureMaterial {
    material_id.and_then(resolve).unwrap_or_else(|| for_category(fallback))
}

/// RGB tint color (`0xRRGGBB`) for a blockstate `material` slot.
pub fn tint_for_slot(slot: usize) -> u32 {
    all().into_iter().find(|m| m.slot == slot).map(|m| m.tint).unwrap_or(NO_TINT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ore(item: &str, tint: [u8; 3]) -> ores::OreRow {
        ores::OreRow {
            id: format!("{item}_ore"), deepslate_id: None, drop_item: item.into(), hit_points: 1, base_yield: 1,
            min_tool_tier: ores::ToolTier::Stone, explosion_resistance: 1.0, trade_value: None, trader_pool: None,
            worldgen: None, texture: Some(ores::TextureSpec { pattern: String::new(), item_shape: String::new(), palette: vec![tint] }),
        }
    }

    #[test]
    fn collisions_keep_legacy_slots_and_namespaced_choices() {
        let rows = vec![ore("a:crystal", [1, 2, 3]), ore("b:crystal", [4, 5, 6]), ore("b:crystal", [7, 8, 9]), ore("c:other", [10, 11, 12])];
        let original = build_materials(base_rows().clone(), [ &rows[0], &rows[3] ].into_iter());
        let list = build_materials(base_rows().clone(), rows.iter());
        let get = |key| resolve_in(&list, key, key).unwrap();
        assert_eq!(get("crystal").id, "a:crystal");
        assert_eq!(get("a:crystal").tint, 0x010203);
        assert_eq!(get("b:crystal").tint, 0x040506);
        assert_eq!(list.iter().filter(|m| m.id == "b:crystal").count(), 1);
        for old in original {
            let current = list.iter().find(|m| m.id == old.id).unwrap();
            assert_eq!((current.slot, current.tint), (old.slot, old.tint));
        }
        let saved = serde_json::to_string(&Some("crystal")).unwrap();
        let loaded: Option<String> = serde_json::from_str(&saved).unwrap();
        assert_eq!(get(loaded.as_deref().unwrap()).id, "a:crystal");
    }

    #[test]
    fn overflow_uses_existing_last_slot_tint() {
        let rows: Vec<_> = (0..40).map(|i| ore(&format!("pack:item_{i}"), [i, 0, 0])).collect();
        let list = build_materials(Vec::new(), rows.iter());
        assert_eq!(list[39].slot, MAX_SLOTS - 1);
        assert_eq!(list.iter().find(|m| m.slot == list[39].slot).unwrap().tint, list[MAX_SLOTS - 1].tint);
        assert_ne!(list[39].tint, list[MAX_SLOTS - 1].tint);
    }

    #[test]
    fn explicit_ids_and_item_aliases_keep_priority_over_colliding_ores() {
        let explicit = MaterialRow { id: "crystal".into(), label: String::new(), item: "base:gem".into(), material_key: None,
            category: "stone".into(), volume: 1, beauty_factor: 1.0, tint: [1, 2, 3] };
        let rows = [ore("other:crystal", [4, 5, 6])];
        let list = build_materials(vec![explicit], rows.iter());
        assert_eq!(resolve_in(&list, "crystal", "crystal").unwrap().item, "base:gem");
        assert_eq!(resolve_in(&list, "base:gem", "base:gem").unwrap().id, "crystal");
        assert_eq!(resolve_in(&list, "other:crystal", "other:crystal").unwrap().item, "other:crystal");
    }
}
