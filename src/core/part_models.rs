use super::bionics::{self, Tier};
use super::body::{self, NS};
use super::gore::GoreMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplaySlot {
    Gui,
    Held,
    Ground,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartModelSpec {
    pub item_id: String,
    pub short_id: String,
    pub is_natural: bool,
    pub has_clean_gui: bool,
}

impl PartModelSpec {
    pub fn for_natural(item_id: &str) -> Self {
        let short_id = short(item_id);
        Self { item_id: item_id.to_owned(), short_id, is_natural: true, has_clean_gui: true }
    }

    pub fn for_prosthetic(item_id: &str, tier: Tier) -> Self {
        let short_id = short(item_id);
        Self { item_id: item_id.to_owned(), short_id, is_natural: false, has_clean_gui: tier != Tier::Wooden }
    }

    pub fn gui_model(&self, mode: GoreMode) -> String {
        if !mode.is_on() && self.has_clean_gui {
            format!("{NS}:item/{}_clean", self.short_id)
        } else {
            format!("{NS}:item/{}", self.short_id)
        }
    }

    pub fn held_model(&self, mode: GoreMode) -> String {
        if self.is_natural && !mode.is_on() {
            format!("{NS}:item/{}_3d_clean", self.short_id)
        } else {
            format!("{NS}:item/{}_3d", self.short_id)
        }
    }

    pub fn ground_model(&self, mode: GoreMode) -> String {
        if self.is_natural && mode.is_on() {
            format!("{NS}:item/{}_ground", self.short_id)
        } else {
            self.held_model(mode)
        }
    }

    pub fn resolve(&self, slot: DisplaySlot, mode: GoreMode) -> String {
        match slot {
            DisplaySlot::Gui => self.gui_model(mode),
            DisplaySlot::Held => self.held_model(mode),
            DisplaySlot::Ground => self.ground_model(mode),
        }
    }

    pub fn should_bob_on_ground(&self) -> bool {
        false
    }

    pub fn should_spread_on_ground(&self) -> bool {
        false
    }
}

fn short(item_id: &str) -> String {
    item_id.rsplit(':').next().unwrap_or(item_id).to_owned()
}

pub fn all_part_specs() -> Vec<PartModelSpec> {
    let natural = body::natural_part_items().into_iter().map(PartModelSpec::for_natural);
    let prosthetics = bionics::DEFS.iter().map(|d| PartModelSpec::for_prosthetic(d.id, d.tier));
    natural.chain(prosthetics).collect()
}

pub fn spec_for_item(item_id: &str) -> Option<PartModelSpec> {
    if body::Kind::of_item(item_id).is_some() {
        return Some(PartModelSpec::for_natural(item_id));
    }
    bionics::def(item_id).map(|d| PartModelSpec::for_prosthetic(d.id, d.tier))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gore::PROPERTY;
    use serde_json::Value;
    use std::path::PathBuf;

    fn asset(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements").join(rel)
    }

    fn json(rel: &str) -> Value {
        let text = std::fs::read_to_string(asset(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn check_textures_shipped_and_no_vanilla(model_rel: &str, model: &Value) {
        if let Some(parent) = model["parent"].as_str() {
            assert!(!parent.starts_with("minecraft:block/"), "{model_rel}: vanilla block parent {parent}");
            if let Some(p) = parent.strip_prefix("foundry_settlements:") {
                let p_rel = format!("models/{p}.json");
                let p_val = json(&p_rel);
                check_textures_shipped_and_no_vanilla(&p_rel, &p_val);
            }
        }
        if let Some(textures) = model["textures"].as_object() {
            for (k, v) in textures {
                let tex = v.as_str().unwrap_or_else(|| panic!("{model_rel}: non-string texture {k}"));
                if tex.starts_with('#') {
                    continue;
                }
                assert!(!tex.starts_with("minecraft:"), "{model_rel}: uses vanilla texture {tex}");
                let rel = tex.strip_prefix("foundry_settlements:").unwrap_or_else(|| panic!("{model_rel}: foreign texture {tex}"));
                assert!(asset(&format!("textures/{rel}.png")).is_file(), "{model_rel}: missing texture {rel}.png");
            }
        }
    }

    fn has_elements(model: &Value) -> bool {
        if model["elements"].as_array().is_some_and(|e| !e.is_empty()) {
            return true;
        }
        if let Some(parent) = model["parent"].as_str().and_then(|p| p.strip_prefix("foundry_settlements:")) {
            return has_elements(&json(&format!("models/{parent}.json")));
        }
        false
    }

    fn check_dispatch(node: &Value, expected_gore: &str, expected_clean: &str, label: &str) {
        if expected_gore == expected_clean {
            assert_eq!(node["type"], "minecraft:model", "{label}");
            assert_eq!(node["model"], expected_gore, "{label}");
        } else {
            assert_eq!(node["type"], "minecraft:range_dispatch", "{label}");
            assert_eq!(node["property"], PROPERTY, "{label}");
            assert_eq!(node["fallback"]["type"], "minecraft:model", "{label}");
            assert_eq!(node["fallback"]["model"], expected_clean, "{label}");
            let entries = node["entries"].as_array().expect("entries");
            assert_eq!(entries.len(), 1, "{label}");
            assert_eq!(entries[0]["threshold"], 0.5, "{label}");
            assert_eq!(entries[0]["model"]["type"], "minecraft:model", "{label}");
            assert_eq!(entries[0]["model"]["model"], expected_gore, "{label}");
        }
    }

    #[test]
    fn every_part_item_has_gui_and_3d_held_models_with_transforms_and_no_vanilla_textures() {
        let specs = all_part_specs();
        assert_eq!(specs.len(), 33);
        let required_displays = [
            "firstperson_righthand",
            "firstperson_lefthand",
            "thirdperson_righthand",
            "thirdperson_lefthand",
            "ground",
            "fixed",
        ];
        for spec in &specs {
            let def = json(&format!("items/{}.json", spec.short_id));
            let root = &def["model"];
            assert_eq!(root["type"], "minecraft:select", "{}", spec.short_id);
            assert_eq!(root["property"], "minecraft:display_context", "{}", spec.short_id);
            let cases = root["cases"].as_array().expect("cases");
            let gui_case = cases.iter().find(|c| c["when"] == "gui").unwrap_or_else(|| panic!("{}: missing gui case", spec.short_id));
            check_dispatch(&gui_case["model"], &spec.gui_model(GoreMode::On), &spec.gui_model(GoreMode::Off), &format!("{} gui", spec.short_id));
            if spec.is_natural {
                let ground_case = cases.iter().find(|c| c["when"] == "ground").unwrap_or_else(|| panic!("{}: missing ground case", spec.short_id));
                check_dispatch(
                    &ground_case["model"],
                    &spec.ground_model(GoreMode::On),
                    &spec.ground_model(GoreMode::Off),
                    &format!("{} ground", spec.short_id),
                );
            } else {
                assert!(cases.iter().all(|c| c["when"] != "ground"), "{}: prosthetics must not show ground gore", spec.short_id);
            }
            check_dispatch(&root["fallback"], &spec.held_model(GoreMode::On), &spec.held_model(GoreMode::Off), &format!("{} held", spec.short_id));

            for mode in [GoreMode::On, GoreMode::Off] {
                let gui_id = spec.gui_model(mode);
                let gui_path = format!("models/{}.json", gui_id.strip_prefix("foundry_settlements:").unwrap());
                let gui_json = json(&gui_path);
                assert_eq!(gui_json["parent"], "minecraft:item/generated", "{gui_path}");
                check_textures_shipped_and_no_vanilla(&gui_path, &gui_json);

                for model_id in [spec.held_model(mode), spec.ground_model(mode)] {
                    let path = format!("models/{}.json", model_id.strip_prefix("foundry_settlements:").unwrap());
                    let model_json = json(&path);
                    assert!(has_elements(&model_json), "{path}: 3D model must define cuboid elements");
                    let display = model_json["display"].as_object().unwrap_or_else(|| panic!("{path}: missing display transforms"));
                    for ctx in required_displays {
                        assert!(display.contains_key(ctx), "{path}: missing display.{ctx}");
                    }
                    check_textures_shipped_and_no_vanilla(&path, &model_json);
                }
            }
            if spec.is_natural {
                let g_id = spec.ground_model(GoreMode::On);
                let g_path = format!("models/{}.json", g_id.strip_prefix("foundry_settlements:").unwrap());
                let g_json = json(&g_path);
                assert_eq!(g_json["textures"]["pool"], "foundry_settlements:item/part_ground_pool", "{g_path}: missing blood pool texture");
            }
        }
    }

    #[test]
    fn gore_rule_switches_part_models_and_keeps_bionics_clean() {
        let heart = spec_for_item("foundry_settlements:part_heart").unwrap();
        assert_ne!(heart.gui_model(GoreMode::On), heart.gui_model(GoreMode::Off));
        assert_ne!(heart.held_model(GoreMode::On), heart.held_model(GoreMode::Off));
        assert_ne!(heart.ground_model(GoreMode::On), heart.ground_model(GoreMode::Off));
        assert!(heart.ground_model(GoreMode::On).ends_with("_ground"));
        assert!(heart.ground_model(GoreMode::Off).ends_with("_3d_clean"));
        assert!(!heart.should_bob_on_ground() && !heart.should_spread_on_ground());

        let bionic = spec_for_item("foundry_settlements:bionic_arm").unwrap();
        assert_eq!(bionic.held_model(GoreMode::On), bionic.held_model(GoreMode::Off));
        assert_eq!(bionic.ground_model(GoreMode::On), bionic.ground_model(GoreMode::Off));
        assert_eq!(bionic.ground_model(GoreMode::On), bionic.held_model(GoreMode::On));

        let custom = PartModelSpec::for_natural("foundry_settlements:part_spleen");
        assert_eq!(custom.gui_model(GoreMode::On), "foundry_settlements:item/part_spleen");
        assert_eq!(custom.gui_model(GoreMode::Off), "foundry_settlements:item/part_spleen_clean");
        assert_eq!(custom.held_model(GoreMode::On), "foundry_settlements:item/part_spleen_3d");
        assert_eq!(custom.held_model(GoreMode::Off), "foundry_settlements:item/part_spleen_3d_clean");
        assert_eq!(custom.ground_model(GoreMode::On), "foundry_settlements:item/part_spleen_ground");
        assert_eq!(custom.ground_model(GoreMode::Off), "foundry_settlements:item/part_spleen_3d_clean");
    }

    #[test]
    fn en_us_and_de_de_lang_keys_exist_for_every_part_and_gore_setting() {
        for lang in ["en_us", "de_de"] {
            let map = json(&format!("lang/{lang}.json"));
            assert!(map["setting.foundry_settlements.gore"].as_str().is_some_and(|s| !s.is_empty()), "{lang}: missing gore setting");
            assert!(map["setting.foundry_settlements.gore.tip"].as_str().is_some_and(|s| !s.is_empty()), "{lang}: missing gore tip");
            for spec in all_part_specs() {
                let key = format!("item.foundry_settlements.{}", spec.short_id);
                assert!(map[&key].as_str().is_some_and(|s| !s.is_empty()), "{lang}: missing {key}");
            }
        }
    }
}
