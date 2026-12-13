//! Display names of research data: a lang key derived from the stable id, else the data's English.

use std::collections::HashSet;
use std::sync::LazyLock;

use super::Line;
use super::research_tree::{Branch, Effect, TreeNode, tree};

const EN: &str = include_str!("../../assets/foundry_settlements/lang/en_us.json");
const PREFIX: &str = "research.foundry_settlements.";

static KEYS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let en: serde_json::Map<String, serde_json::Value> = serde_json::from_str(EN).expect("en_us.json parses");
    en.into_iter().map(|(k, _)| k).filter(|k| k.starts_with(PREFIX)).collect()
});

// Data with no shipped key (custom or modded) must stay literal, never a raw key.
fn keyed(suffix: &str, en: &str) -> Line {
    match KEYS.get(&format!("{PREFIX}{suffix}")) {
        Some(key) => Line::new(key.as_str(), en),
        None => Line::lit(en),
    }
}

fn dotted(id: &str) -> String {
    id.replace(['/', ':'], ".")
}

pub fn branch(b: &Branch) -> Line {
    keyed(&format!("branch.{}", b.id), &b.name)
}

pub fn node(n: &TreeNode) -> Line {
    keyed(&dotted(&n.id), &n.name)
}

/// The topic `id` names; the id itself for one the tree doesn't have.
pub fn node_by_id(id: &str) -> Line {
    tree().node(id).map_or_else(|| Line::lit(id), node)
}

pub fn subtitle(n: &TreeNode) -> Line {
    keyed(&format!("{}.desc", dotted(&n.id)), &n.subtitle)
}

/// An effect's name, its `%s` value holes still open.
pub fn effect(e: &Effect) -> Line {
    keyed(&format!("effect.{}", dotted(e.id.trim_start_matches("minecolonies:effects/"))), &e.name)
}
