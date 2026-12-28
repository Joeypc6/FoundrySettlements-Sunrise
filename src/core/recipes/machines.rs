//! #706: the machines colonists load, one row a block, read from `data/<namespace>/foundry_machines`.

use std::sync::{Arc, LazyLock};

use serde::Deserialize;

pub const CAMPFIRE_COOKING: &str = "minecraft:campfire_cooking";
/// Recipe types colonists work by hand or at the brewing stand; a row may not take them over.
const BY_HAND: [&str; 4] = ["minecraft:crafting", "minecraft:stonecutting", "minecraft:smithing", "minecraft:brewing"];

/// One block and how its slots are used. A campfire row names no slot: food is laid on it by use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineRow {
    pub block: String,
    /// The recipe type it runs.
    pub recipe: String,
    #[serde(default)]
    pub input: Vec<u32>,
    #[serde(default)]
    pub output: Vec<u32>,
    /// The fuel slot, for a machine that burns fuel.
    #[serde(default)]
    pub fuel: Option<u32>,
    /// Burn ticks spent per recipe tick.
    #[serde(default = "one")]
    pub burn: u64,
    #[serde(default)]
    pub power: bool,
    /// Each load is one craft.
    #[serde(default)]
    pub one_craft: bool,
    /// Each input slot takes one item.
    #[serde(default)]
    pub one_per_slot: bool,
    #[serde(default)]
    pub max_items: Option<u64>,
}

fn one() -> u64 {
    1
}

impl MachineRow {
    pub fn campfire(&self) -> bool {
        self.recipe == CAMPFIRE_COOKING
    }

    /// Every slot a batch can lie in.
    pub fn slots(&self) -> Vec<u32> {
        let mut all: Vec<u32> = self
            .input
            .iter()
            .chain(&self.output)
            .chain(&self.fuel)
            .copied()
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

#[derive(Clone, Debug, Default)]
pub struct Machines {
    rows: Vec<MachineRow>,
}

impl Machines {
    /// Adds one file's rows; a later row for a block replaces the earlier one. A bad file adds nothing.
    pub fn insert_json(&mut self, json: &str) -> Result<(), String> {
        let rows: Vec<MachineRow> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for row in &rows {
            if BY_HAND.contains(&row.recipe.as_str()) {
                return Err(format!("{} takes {}, which colonists do not run in a machine", row.block, row.recipe));
            }
            if !row.campfire() && (row.input.is_empty() || row.output.is_empty()) {
                return Err(format!("{} names no input or no output slot", row.block));
            }
        }
        for row in rows {
            match self.rows.iter_mut().find(|r| r.block == row.block) {
                Some(old) => *old = row,
                None => self.rows.push(row),
            }
        }
        Ok(())
    }

    pub fn row(&self, block: &str) -> Option<&MachineRow> {
        self.rows.iter().find(|r| r.block == block)
    }

    /// The block orders of a recipe type name: its first row.
    pub fn station(&self, recipe: &str) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| r.recipe == recipe)
            .map(|r| r.block.as_str())
    }

    /// Whether `block` runs what `station` runs.
    pub fn runs(&self, station: &str, block: &str) -> bool {
        self.row(station)
            .zip(self.row(block))
            .is_some_and(|(a, b)| a.recipe == b.recipe)
    }

    /// The rows this mod ships.
    pub fn builtin() -> &'static Arc<Machines> {
        static BUILTIN: LazyLock<Arc<Machines>> = LazyLock::new(|| {
            let mut machines = Machines::default();
            for json in [
                include_str!("../../../data/foundry_settlements/foundry_machines/vanilla.json"),
                include_str!("../../../data/foundry_settlements/foundry_machines/ae2.json"),
                include_str!("../../../data/foundry_settlements/foundry_machines/powah.json"),
                include_str!(
                    "../../../data/foundry_settlements/foundry_machines/ironfurnaces.json"
                ),
            ] {
                machines.insert_json(json).expect("shipped machine rows");
            }
            Arc::new(machines)
        });
        &BUILTIN
    }
}

#[cfg(test)]
#[path = "machines_tests.rs"]
mod tests;
