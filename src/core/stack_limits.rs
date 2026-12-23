//! Max stack size overrides from the bundled `foundry_stacks` table (`specs/STACK-LIMITS.md`).

use std::collections::BTreeMap;

/// The engine reads a saved count above 99 back as 1, so larger table values are held here (`specs/STACK-LIMITS.md`).
pub const ENGINE_CAP: u32 = 99;

/// The toggle's setting key; default on.
pub const SETTING: &str = "stack_overrides";

pub const BUNDLED: &str =
    include_str!("../../data/foundry_settlements/foundry_stacks/default.json");

#[derive(Clone, Debug, Default)]
pub struct StackLimits {
    rows: BTreeMap<String, u32>,
}

impl StackLimits {
    pub fn load(text: &str) -> (Self, Vec<String>) {
        let mut limits = Self::default();
        let mut problems = Vec::new();
        match serde_json::from_str::<BTreeMap<String, u32>>(text) {
            Ok(rows) => {
                for (id, size) in rows {
                    if id.starts_with('#') {
                        problems.push(format!("{id}: item tags cannot be read at startup"));
                    } else if !id.contains(':') || size == 0 {
                        problems.push(format!(
                            "{id}: needs a namespaced item id and a size of at least 1"
                        ));
                    } else {
                        limits.rows.insert(id, size);
                    }
                }
            }
            Err(e) => problems.push(e.to_string()),
        }
        (limits, problems)
    }

    /// The new default for `item`; `setting` is the captured toggle, `damageable` items must stay at 1.
    pub fn limit(&self, item: &str, setting: Option<&str>, damageable: bool) -> Option<u32> {
        if damageable || setting == Some("false") {
            return None;
        }
        self.rows.get(item).map(|&size| size.min(ENGINE_CAP))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> StackLimits {
        let (limits, problems) = StackLimits::load(BUNDLED);
        assert!(problems.is_empty(), "{problems:?}");
        limits
    }

    #[test]
    fn vanilla_and_foundry_items_get_the_new_limit_up_to_the_cap() {
        let limits = bundled();
        assert_eq!(limits.limit("minecraft:oak_planks", None, false), Some(75));
        assert_eq!(
            limits.limit("foundry_settlements:steel", Some("true"), false),
            Some(75)
        );
        assert_eq!(limits.rows["foundry_settlements:silver"], 500);
        assert_eq!(
            limits.limit("foundry_settlements:silver", None, false),
            Some(ENGINE_CAP)
        );
    }

    #[test]
    fn the_toggle_damageable_items_and_unlisted_items_change_nothing() {
        let limits = bundled();
        assert_eq!(
            limits.limit("minecraft:oak_planks", Some("false"), false),
            None
        );
        assert_eq!(limits.limit("minecraft:oak_planks", None, true), None);
        assert_eq!(limits.limit("minecraft:dirt", None, false), None);
    }

    #[test]
    fn every_foundry_row_names_a_shipped_item() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/foundry_settlements/sunrise/item");
        for id in bundled().rows.keys() {
            if let Some(path) = id.strip_prefix("foundry_settlements:") {
                assert!(dir.join(format!("{path}.json")).is_file(), "{id}");
            }
        }
    }

    #[test]
    fn bad_rows_are_reported_and_skipped() {
        let (limits, problems) =
            StackLimits::load(r##"{"#minecraft:logs": 75, "stone": 75, "a:b": 0, "a:c": 80}"##);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(limits.rows.len(), 1);
        assert!(!StackLimits::load("[]").1.is_empty());
    }
}
