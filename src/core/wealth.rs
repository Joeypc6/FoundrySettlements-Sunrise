//! RM3-wiring: the market value of what stands in a room (the colony sim's room wealth). The numbers are
//! approximate (the old RM1 placeholder table, kept so no result moves) plus the sculptures, which
//! scale with their craft quality.

use super::beauty::{self, Quality};
use super::rooms::{Cls, Item, classify};

/// Base wealth of a small / large / grand sculpture.
pub const SCULPTURES: [(&str, f32); 3] = [
    ("foundry_settlements:sculpture_small", 150.0),
    ("foundry_settlements:sculpture_large", 600.0),
    ("foundry_settlements:sculpture_grand", 2400.0),
];

/// Litter and filth is worth nothing.
fn is_mess(id: &str) -> bool {
    beauty::is_filth_block(id) || matches!(id, "foundry_settlements:corpse" | "foundry_settlements:trash" | "foundry_settlements:rubble")
}

/// Market value of block `id` at an optional craft quality.
pub fn value(id: &str, quality: Option<Quality>) -> f32 {
    if let Some((_, w)) = SCULPTURES.iter().find(|(k, _)| *k == id) {
        return w * quality.unwrap_or_default().multiplier();
    }
    if is_mess(id) {
        return 0.0;
    }
    let s = id.rsplit(':').next().unwrap_or(id);
    let kind = match classify(id) {
        Cls::Furn(Item::Bed) => 60.0,
        Cls::Furn(Item::Cot) => 20.0,
        Cls::Furn(Item::Table) => 40.0,
        Cls::Furn(Item::Chair) => 15.0,
        Cls::Furn(Item::Rec) => 150.0,
        Cls::Furn(Item::Cooking | Item::Work) => 60.0,
        Cls::Furn(Item::Shelf) => 30.0,
        Cls::Furn(Item::Decor) => 4.0,
        Cls::Door => 10.0,
        _ if s.contains("gold_block") || s.contains("diamond_block") || s.contains("emerald_block") => 400.0,
        _ if s.contains("iron_block") || s.contains("quartz") || s.contains("polished") || s.contains("brick") => 8.0,
        _ if s.contains("planks") || s.contains("log") || s.contains("wool") || s.contains("glass") => 4.0,
        _ => 2.0,
    };
    // A piece made of a material is worth at least its metal.
    super::goods::value(id).map_or(kind, |v| kind.max(v as f32))
}

#[cfg(test)]
#[path = "tests/wiring_tests.rs"]
mod tests;
