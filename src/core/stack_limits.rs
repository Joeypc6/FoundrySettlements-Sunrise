//! Max stack size overrides from the `foundry_stacks` tables (`specs/STACK-LIMITS.md`).

use std::collections::BTreeMap;

/// The engine reads a saved count above 99 back as 1, so larger table values are held here (`specs/STACK-LIMITS.md`).
pub const ENGINE_CAP: u32 = 99;

/// The toggle's setting key; default on.
pub const SETTING: &str = "stack_overrides";

/// The data folder a pack adds rows under: `data/<ns>/foundry_stacks/<name>.json`.
pub const FOLDER: &str = "foundry_stacks";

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
        limits.read(text, &mut problems);
        (limits, problems)
    }

    /// Adds one file's rows over those already read; a bad row is reported and skipped.
    fn read(&mut self, text: &str, problems: &mut Vec<String>) {
        match serde_json::from_str::<BTreeMap<String, serde_json::Value>>(text) {
            Ok(rows) => {
                for (id, value) in rows {
                    let size = value.as_u64().filter(|n| *n > 0);
                    if id.starts_with('#') {
                        problems.push(format!("{id}: item tags cannot be read for stack sizes"));
                    } else if let Some(size) = size.filter(|_| id.contains(':')) {
                        self.rows.insert(id, u32::try_from(size).unwrap_or(u32::MAX));
                    } else {
                        problems.push(format!("{id}: needs a namespaced item id and a size of at least 1"));
                    }
                }
            }
            Err(e) => problems.push(e.to_string()),
        }
    }

    /// Every data file as `(namespace, name, text)`: the mod's own `default` first, so a pack's file wins over it.
    pub fn from_files<'a>(files: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> (Self, Vec<String>) {
        let mut files: Vec<_> = files.into_iter().collect();
        files.sort_by_key(|&(ns, name, _)| (!(ns == "foundry_settlements" && name == "default"), ns, name));
        let mut limits = Self::default();
        let mut problems = Vec::new();
        for (ns, name, text) in files {
            let mut bad = Vec::new();
            limits.read(text, &mut bad);
            problems.extend(bad.into_iter().map(|p| format!("{ns}:{name}: {p}")));
        }
        (limits, problems)
    }

    /// A line for each row above what the engine keeps.
    pub fn clamped(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|(_, size)| **size > ENGINE_CAP)
            .map(|(id, size)| format!("{id}: {size} is held to {ENGINE_CAP}, the most the engine saves"))
            .collect()
    }

    /// The item's own stack limit, lowered by its row: a row read after startup can never raise it.
    pub fn cap(&self, item: &str, own: u32) -> u32 {
        self.rows.get(item).map_or(own, |&size| own.min(size.min(ENGINE_CAP)))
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
    fn a_data_packs_rows_win_over_the_bundled_table_and_only_lower_the_item() {
        let pack = r#"{"minecraft:oak_planks": 16, "minecraft:stone": 500, "minecraft:dirt": 32, "a:bad": -1}"#;
        let (limits, problems) = StackLimits::from_files([("zz_pack", "mine", pack), ("foundry_settlements", "default", BUNDLED)]);
        assert_eq!(problems, ["zz_pack:mine: a:bad: needs a namespaced item id and a size of at least 1"]);
        assert_eq!(limits.cap("minecraft:oak_planks", 75), 16);
        assert_eq!(limits.cap("minecraft:dirt", 64), 32);
        assert_eq!(limits.cap("minecraft:stone", 75), 75, "a pack cannot raise a stack after startup");
        assert_eq!(limits.cap("minecraft:sand", 64), 64);
        assert!(limits.clamped().iter().any(|l| l.starts_with("minecraft:stone: 500 is held to 99")));
    }

    #[test]
    fn the_mods_own_default_file_is_read_before_a_pack_that_sorts_ahead_of_it() {
        let (limits, _) = StackLimits::from_files([("a_pack", "default", r#"{"a:b": 3}"#), ("foundry_settlements", "default", r#"{"a:b": 9}"#)]);
        assert_eq!(limits.cap("a:b", 64), 3);
    }

    #[test]
    fn one_bad_value_does_not_drop_the_other_rows() {
        let (limits, problems) = StackLimits::load(r#"{"a:b": "ten", "a:c": 4}"#);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(limits.cap("a:c", 64), 4);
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
