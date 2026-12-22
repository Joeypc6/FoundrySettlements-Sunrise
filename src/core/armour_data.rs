use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::Slot;
use super::garments::{ArmourRating, Coverage, MAX_ARMOUR_RATING};

pub const FOLDER: &str = "foundry_armour";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmourEntry {
    pub rating: ArmourRating,
    pub coverage: Coverage,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    sharp: f32,
    blunt: f32,
    heat: f32,
    coverage: Vec<String>,
}

fn slot_scale(slot: Slot) -> Option<f32> {
    match slot {
        Slot::Head | Slot::Feet => Some(3.0),
        Slot::Chest => Some(8.0),
        Slot::Legs => Some(6.0),
        Slot::MainHand | Slot::OffHand => None,
    }
}

pub fn estimate_from_points(points: f32, toughness: f32, slot: Slot) -> Option<ArmourEntry> {
    if !points.is_finite() || !toughness.is_finite() || (points <= 0.0 && toughness <= 0.0) {
        return None;
    }
    let scale = slot_scale(slot)?;
    let coverage = Coverage::for_slot(slot)?;
    let tier = (points.max(0.0) / scale).max(0.0);
    let tough = toughness.max(0.0);
    let rating = ArmourRating {
        sharp: (tier * 0.90 + tough * 0.08).clamp(0.0, MAX_ARMOUR_RATING),
        blunt: (tier * 0.40 + tough * 0.05).clamp(0.0, MAX_ARMOUR_RATING),
        heat: (tier * 0.35 + tough * 0.07).clamp(0.0, MAX_ARMOUR_RATING),
    };
    Some(ArmourEntry { rating, coverage })
}

#[derive(Default)]
pub struct FallbackLogOnce(BTreeSet<String>);

impl FallbackLogOnce {
    pub fn should_log(&mut self, item: &str) -> bool {
        self.0.insert(item.to_owned())
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Default)]
pub struct ArmourRegistry {
    entries: BTreeMap<String, ArmourEntry>,
}

impl ArmourRegistry {
    pub fn shipped() -> Self {
        let mut registry = Self::default();
        for json in [
            include_str!("../../data/foundry_settlements/foundry_armour/vanilla.json"),
            include_str!("../../data/foundry_settlements/foundry_armour/foundry.json"),
        ] {
            let rows: BTreeMap<String, serde_json::Value> =
                serde_json::from_str(json).expect("shipped armour data must be valid JSON");
            for (id, row) in rows {
                registry
                    .insert_json(&id, &row.to_string())
                    .expect("shipped armour row must be valid");
            }
        }
        registry
    }

    pub fn get(&self, item: &str) -> Option<ArmourEntry> {
        self.entries.get(item).copied()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn insert_json(&mut self, id: &str, json: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err(format!("invalid namespaced armour item id: {id}"));
        }
        let row: Row = serde_json::from_str(json).map_err(|error| error.to_string())?;
        for (name, value) in [("sharp", row.sharp), ("blunt", row.blunt), ("heat", row.heat)] {
            if !value.is_finite() || !(0.0..=MAX_ARMOUR_RATING).contains(&value) {
                return Err(format!("{name} rating must be finite and in 0..={MAX_ARMOUR_RATING}"));
            }
        }
        if row.coverage.is_empty() {
            return Err("coverage must list at least one body region".into());
        }
        let mut coverage = Coverage::EMPTY;
        for name in &row.coverage {
            let Some(part) = Coverage::from_part_name(name) else {
                return Err(format!("unknown coverage region: {name}"));
            };
            coverage = coverage.or(part);
        }
        self.entries.insert(
            id.to_owned(),
            ArmourEntry {
                rating: ArmourRating {
                    sharp: row.sharp,
                    blunt: row.blunt,
                    heat: row.heat,
                },
                coverage,
            },
        );
        Ok(())
    }

    pub fn resolve(
        &self,
        item: &str,
        points: f32,
        toughness: f32,
        slot: Option<Slot>,
    ) -> Option<(ArmourEntry, bool)> {
        if let Some(entry) = self.get(item) {
            return Some((entry, false));
        }
        let entry = estimate_from_points(points, toughness, slot?)?;
        Some((entry, true))
    }
}

fn valid_id(id: &str) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
        && path
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_./-".contains(&c))
}

#[cfg(test)]
#[path = "armour_data_tests.rs"]
mod tests;
