use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FOLDER: &str = "foundry_materials";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// The material's word in item names, by locale.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    pub beauty_factor: f32,
    pub beauty_offset: f32,
    pub max_hp_factor: f32,
    pub flammability: f32,
    pub work_to_make_factor: f32,
    pub market_value: f32,
    pub mass: f32,
    /// Units of mass in one item of the material: small-volume materials take ten.
    #[serde(default = "one")]
    pub volume: f32,
    pub armor_sharp: f32,
    pub armor_blunt: f32,
    pub armor_heat: f32,
    pub melee_sharp_damage: f32,
    pub melee_blunt_damage: f32,
    pub melee_cooldown: f32,
    /// Ingredient items that are this material, beside the row's own id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// Blocks built from this material: they take its beauty and flammability.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<String>,
}

fn one() -> f32 {
    1.0
}

impl Material {
    pub fn validate(&self) -> Result<(), String> {
        if !self.beauty_offset.is_finite() {
            return Err("beauty_offset must be finite".into());
        }
        for (name, value) in [
            ("beauty_factor", self.beauty_factor),
            ("max_hp_factor", self.max_hp_factor),
            ("flammability", self.flammability),
            ("work_to_make_factor", self.work_to_make_factor),
            ("market_value", self.market_value),
            ("mass", self.mass),
            ("volume", self.volume),
            ("armor_sharp", self.armor_sharp),
            ("armor_blunt", self.armor_blunt),
            ("armor_heat", self.armor_heat),
            ("melee_sharp_damage", self.melee_sharp_damage),
            ("melee_blunt_damage", self.melee_blunt_damage),
            ("melee_cooldown", self.melee_cooldown),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{name} must be finite and non-negative"));
            }
        }
        if let Some(id) = self.items.iter().chain(&self.blocks).find(|id| !id.split_once(':').is_some_and(|(ns, path)| valid_id(ns, path))) {
            return Err(format!("invalid namespaced id: {id}"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct MaterialData {
    rows: BTreeMap<String, Material>,
}

impl MaterialData {
    pub fn load<'a>(files: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> (Self, Vec<String>) {
        let mut data = Self::default();
        let mut problems = Vec::new();
        for (namespace, path, text) in files {
            let id = format!("{namespace}:{path}");
            if !valid_id(namespace, path) {
                problems.push(format!("{id}: invalid resource id"));
                continue;
            }
            match serde_json::from_str::<Material>(text).map_err(|e| e.to_string()).and_then(|row| row.validate().map(|()| row)) {
                Ok(row) => {
                    if data.rows.insert(id.clone(), row).is_some() {
                        problems.push(format!("{id}: duplicate resource id; later row wins"));
                    }
                }
                Err(e) => problems.push(format!("{id}: {e}")),
            }
        }
        (data, problems)
    }

    pub fn get(&self, id: &str) -> Option<&Material> {
        self.rows.get(id)
    }

    /// The material an ingredient item is.
    pub fn of_ingredient(&self, item: &str) -> Option<&Material> {
        self.get(item).or_else(|| self.rows.values().find(|m| m.items.iter().any(|i| i == item)))
    }

    /// The material a block is built from.
    pub fn of_block(&self, block: &str) -> Option<&Material> {
        self.rows.values().find(|m| m.blocks.iter().any(|b| b == block))
    }

    /// `base` crafting ticks for a recipe: every ingredient weighs by its count, a material by its work factor.
    pub fn work_ticks(&self, inputs: &[(String, u32)], base: u32) -> u32 {
        let (mut sum, mut units) = (0.0f32, 0u32);
        for (item, n) in inputs {
            sum += self.of_ingredient(item).map_or(1.0, |m| m.work_to_make_factor) * *n as f32;
            units += n;
        }
        if units == 0 { base } else { (base as f32 * sum / units as f32).round().max(1.0) as u32 }
    }

    /// The rows the mod ships, for readers that have no reloaded data.
    pub fn shipped() -> Self {
        macro_rules! row {
            ($name:literal) => {
                ("foundry_settlements", $name, include_str!(concat!("../../data/foundry_settlements/foundry_materials/", $name, ".json")))
            };
        }
        Self::load([row!("steel"), row!("plasteel"), row!("uranium"), row!("jade"), row!("gold")]).0
    }
}

pub(crate) fn valid_id(namespace: &str, path: &str) -> bool {
    !namespace.is_empty()
        && namespace.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        && !path.is_empty()
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        && path.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JADE: &str = include_str!("../../data/foundry_settlements/foundry_materials/jade.json");

    #[test]
    fn shipped_rows_load_and_silver_is_absent() {
        let files = [
            ("foundry_settlements", "steel", include_str!("../../data/foundry_settlements/foundry_materials/steel.json")),
            ("foundry_settlements", "plasteel", include_str!("../../data/foundry_settlements/foundry_materials/plasteel.json")),
            ("foundry_settlements", "uranium", include_str!("../../data/foundry_settlements/foundry_materials/uranium.json")),
            ("foundry_settlements", "jade", JADE),
            ("foundry_settlements", "gold", include_str!("../../data/foundry_settlements/foundry_materials/gold.json")),
        ];
        let (data, problems) = MaterialData::load(files);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(data.rows.len(), 5);
        assert!(data.get("foundry_settlements:silver").is_none());
        let jade = data.get("foundry_settlements:jade").unwrap();
        assert_eq!(50.0 * jade.beauty_factor + jade.beauty_offset, 135.0);
        assert_eq!(100.0 * jade.max_hp_factor, 50.0);
    }

    #[test]
    fn arbitrary_namespaced_rows_and_overrides_need_no_registration() {
        let replacement = JADE.replace("2.5", "3.0");
        let (data, problems) = MaterialData::load([
            ("test_pack", "nested/mythril", JADE),
            ("test_pack", "nested/mythril", replacement.as_str()),
            ("other_pack", "nested/mythril", JADE),
        ]);
        assert_eq!(problems.len(), 1);
        assert_eq!(data.get("test_pack:nested/mythril").unwrap().beauty_factor, 3.0);
        assert_eq!(data.get("other_pack:nested/mythril").unwrap().beauty_factor, 2.5);
    }

    #[test]
    fn invalid_rows_and_ids_are_reported_without_replacing_valid_data() {
        let invalid = JADE.replace("2.5", "-2.5");
        let (data, problems) = MaterialData::load([
            ("test", "jade", JADE),
            ("test", "jade", invalid.as_str()),
            ("test", "bad", "{}"),
            ("Bad Namespace", "jade", JADE),
            ("test", "../jade", JADE),
        ]);
        assert_eq!(problems.len(), 4);
        assert_eq!(data.get("test:jade").unwrap().beauty_factor, 2.5);
        assert_eq!(data.rows.len(), 1);
    }
}
