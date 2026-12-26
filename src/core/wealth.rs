//! RM3-wiring: the market value of what stands in a room (the colony sim's room wealth). The numbers are
//! approximate (the old RM1 placeholder table, kept so no result moves) plus the sculptures, which
//! scale with their craft quality.

use super::beauty::{self, Quality};
use super::camp::Camp;
use super::rooms::{Cls, Item, classify};
use super::silver::SILVER;
use super::stock::{StockEntry, StorageKind};
use super::{World, raids, stock, traders};
use serde::{Deserialize, Serialize};

/// What a colonist is worth to raiders.
pub const COLONIST: f32 = 1_000.0;
/// A building's worth per square of its level.
const BUILDING: f32 = 400.0;
/// More of one item than a chest holds adds nothing: a network full of cobblestone is no treasure.
const COUNTED: u32 = 1_728;

/// STORY1 (#881): what a settlement owns, in silver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettlementWealth {
    pub items: f32,
    pub buildings: f32,
    pub colonists_and_animals: f32,
}

impl SettlementWealth {
    pub fn total(&self) -> f32 {
        self.items + self.buildings + self.colonists_and_animals
    }
}

/// The worth of what is stored. Placed art is left out, since its room already counts it.
fn stored(entries: &[StockEntry]) -> f32 {
    let worth = |e: &StockEntry| {
        let placed: u32 = e.locations.iter().filter(|l| l.kind == StorageKind::Placed).map(|l| l.count).sum();
        let each = if e.item == SILVER { 1 } else { traders::value(&e.item).unwrap_or(0) };
        each as f32 * e.count.saturating_sub(placed).min(COUNTED) as f32
    };
    entries.iter().map(worth).sum()
}

/// Counts everything `camp` owns: a pass over all its storage, so not for every tick.
pub fn count(camp: &Camp, w: &dyn World) -> SettlementWealth {
    let rooms: f32 = camp.rt.rooms.rooms.iter().map(|r| r.stats.wealth).sum();
    let built: f32 = raids::buildings(camp).iter().map(|s| BUILDING * (s.level * s.level) as f32).sum();
    let people = camp.colonists.iter().filter(|c| c.prisoner.is_none()).count() as f32 * COLONIST;
    let animals: f32 = camp.herd.iter().map(|a| traders::animal_value(&a.kind) as f32).sum();
    SettlementWealth { items: stored(&stock::aggregate(camp, w, false)), buildings: rooms + built, colonists_and_animals: people + animals }
}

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
