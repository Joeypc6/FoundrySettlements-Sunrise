//! Prosthetics and bionics (BN1): items that stand in for a body part, crafted at a fabrication bench
//! and fitted by surgery (`body::surgery::install`). How good each is comes from its `foundry_body_parts`
//! row. The bench's orders and the smith's job are `fabrication.rs`.

use super::body::Kind;
use super::unarmed;

/// How good a replacement is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// A plain wooden rod.
    Wooden,
    Simple,
    Bionic,
    Advanced,
    /// The colony sim's relic parts: nobody can make them, only traders sell them (BN1-relic).
    Relic,
}

/// One prosthetic, bionic or relic part.
#[derive(Clone, Copy, Debug)]
pub struct Def {
    /// Registry id.
    pub id: &'static str,
    pub slot: Kind,
    pub tier: Tier,
    /// Fabrication bench recipe: item and count (empty: not craftable).
    pub ingredients: &'static [(&'static str, u32)],
    /// Seconds of work at the bench.
    pub work_secs: u32,
    /// Smith skill to craft it (0 to 10); of a part that is not craftable, unused.
    pub skill: u32,
    /// The research node that unlocks the recipe; empty: none needed (the wooden ones).
    pub research: &'static str,
}

/// The bench the recipes belong to.
pub const BENCH: &str = "foundry_settlements:fabrication_bench";

const NONE: &str = "";
pub const PROSTHETICS: &str = "foundry/prosthetics";
pub const BIONICS: &str = "foundry/bionics";
pub const ADVANCED: &str = "foundry/advanced_bionics";
/// Gates fitting a relic part (not making one: nobody can).
pub const RELIC: &str = "foundry/relic";

/// Every prosthetic, bionic and relic part, cheapest first. The Advanced tier is Foundry's own (135%),
/// below the colony sim's 150% relic parts.
pub const DEFS: [Def; 18] = [
    Def { id: "foundry_settlements:peg_leg", slot: Kind::Leg, tier: Tier::Wooden, ingredients: &[("minecraft:stick", 6), ("minecraft:leather", 1)], work_secs: 40, skill: 0, research: NONE },
    Def { id: "foundry_settlements:wooden_hand", slot: Kind::Hand, tier: Tier::Wooden, ingredients: &[("minecraft:stick", 4), ("minecraft:leather", 1)], work_secs: 30, skill: 0, research: NONE },
    Def { id: "foundry_settlements:simple_prosthetic_arm", slot: Kind::Arm, tier: Tier::Simple, ingredients: &[("minecraft:iron_ingot", 4), ("minecraft:leather", 2)], work_secs: 90, skill: 3, research: PROSTHETICS },
    Def { id: "foundry_settlements:simple_prosthetic_leg", slot: Kind::Leg, tier: Tier::Simple, ingredients: &[("minecraft:iron_ingot", 5), ("minecraft:leather", 2)], work_secs: 90, skill: 3, research: PROSTHETICS },
    Def { id: "foundry_settlements:cochlear_implant", slot: Kind::Ear, tier: Tier::Simple, ingredients: &[("minecraft:copper_ingot", 4), ("minecraft:iron_ingot", 2), ("minecraft:redstone", 2)], work_secs: 120, skill: 4, research: PROSTHETICS },
    Def { id: "foundry_settlements:bionic_arm", slot: Kind::Arm, tier: Tier::Bionic, ingredients: &[("minecraft:iron_ingot", 8), ("minecraft:gold_ingot", 4), ("minecraft:redstone", 8)], work_secs: 240, skill: 6, research: BIONICS },
    Def { id: "foundry_settlements:bionic_leg", slot: Kind::Leg, tier: Tier::Bionic, ingredients: &[("minecraft:iron_ingot", 10), ("minecraft:gold_ingot", 4), ("minecraft:redstone", 8)], work_secs: 240, skill: 6, research: BIONICS },
    Def { id: "foundry_settlements:bionic_eye", slot: Kind::Eye, tier: Tier::Bionic, ingredients: &[("minecraft:gold_ingot", 2), ("minecraft:redstone", 4), ("minecraft:diamond", 1)], work_secs: 200, skill: 6, research: BIONICS },
    Def { id: "foundry_settlements:bionic_ear", slot: Kind::Ear, tier: Tier::Bionic, ingredients: &[("minecraft:gold_ingot", 2), ("minecraft:copper_ingot", 4), ("minecraft:redstone", 4)], work_secs: 180, skill: 6, research: BIONICS },
    Def { id: "foundry_settlements:bionic_spine", slot: Kind::Spine, tier: Tier::Bionic, ingredients: &[("minecraft:iron_ingot", 8), ("minecraft:gold_ingot", 6), ("minecraft:redstone", 12), ("minecraft:diamond", 1)], work_secs: 300, skill: 7, research: BIONICS },
    Def { id: "foundry_settlements:bionic_heart", slot: Kind::Heart, tier: Tier::Bionic, ingredients: &[("minecraft:iron_ingot", 6), ("minecraft:gold_ingot", 6), ("minecraft:redstone", 12), ("minecraft:diamond", 2)], work_secs: 300, skill: 7, research: BIONICS },
    Def { id: "foundry_settlements:bionic_stomach", slot: Kind::Stomach, tier: Tier::Bionic, ingredients: &[("minecraft:iron_ingot", 6), ("minecraft:gold_ingot", 3), ("minecraft:redstone", 8)], work_secs: 240, skill: 6, research: BIONICS },
    Def { id: "foundry_settlements:advanced_bionic_arm", slot: Kind::Arm, tier: Tier::Advanced, ingredients: &[("minecraft:iron_ingot", 8), ("minecraft:gold_ingot", 6), ("minecraft:diamond", 3), ("minecraft:redstone", 12), ("minecraft:netherite_ingot", 1)], work_secs: 480, skill: 9, research: ADVANCED },
    Def { id: "foundry_settlements:advanced_bionic_leg", slot: Kind::Leg, tier: Tier::Advanced, ingredients: &[("minecraft:iron_ingot", 10), ("minecraft:gold_ingot", 6), ("minecraft:diamond", 3), ("minecraft:redstone", 12), ("minecraft:netherite_ingot", 1)], work_secs: 480, skill: 9, research: ADVANCED },
    Def { id: "foundry_settlements:advanced_bionic_eye", slot: Kind::Eye, tier: Tier::Advanced, ingredients: &[("minecraft:gold_ingot", 4), ("minecraft:redstone", 8), ("minecraft:diamond", 3), ("minecraft:netherite_scrap", 2)], work_secs: 420, skill: 9, research: ADVANCED },
    Def { id: "foundry_settlements:relic_arm", slot: Kind::Arm, tier: Tier::Relic, ingredients: &[], work_secs: 0, skill: 0, research: NONE },
    Def { id: "foundry_settlements:relic_leg", slot: Kind::Leg, tier: Tier::Relic, ingredients: &[], work_secs: 0, skill: 0, research: NONE },
    Def { id: "foundry_settlements:relic_eye", slot: Kind::Eye, tier: Tier::Relic, ingredients: &[], work_secs: 0, skill: 0, research: NONE },
];

/// The definition behind an item id.
pub fn def(id: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.id == id)
}

/// The limb `item` can be fitted as: Foundry's own parts, or a data row with a slot.
pub fn slot_of(item: &str) -> Option<Kind> {
    def(item).map(|d| d.slot).or_else(|| unarmed::live().slot(item))
}

/// A part only data knows is fitted like a simple prosthetic.
pub fn tier_of(item: &str) -> Option<Tier> {
    def(item).map(|d| d.tier).or_else(|| unarmed::live().slot(item).map(|_| Tier::Simple))
}

/// The share of a natural part `item` does while fitted.
pub fn efficiency_of(item: &str) -> Option<f32> {
    unarmed::live().efficiency(item)
}

/// The ids of all prosthetic and bionic items, for registration.
pub fn items() -> Vec<&'static str> {
    DEFS.iter().map(|d| d.id).collect()
}

impl Def {
    /// Whether the fabrication bench can make it at all (relic parts can only be bought).
    pub fn is_craftable(&self) -> bool {
        self.tier != Tier::Relic
    }

    /// The research node needed to fit it (making it is `research`).
    pub fn install_research(&self) -> Option<&'static str> {
        (self.tier == Tier::Relic).then_some(RELIC)
    }

    /// Whether the recipe's research (if any) is done.
    pub fn researched(&self, has: &dyn Fn(&str) -> bool) -> bool {
        self.research.is_empty() || has(self.research)
    }
}

/// A definition by its id or its short name (`bionic_arm`).
pub fn find(name: &str) -> Option<&'static Def> {
    let name = name.to_ascii_lowercase();
    DEFS.iter().find(|d| d.id == name || super::short(d.id) == name)
}

/// Recipes a bench of a given research can make.
pub fn craftable(researched: &dyn Fn(&str) -> bool, skill: u32) -> Vec<&'static Def> {
    DEFS.iter().filter(|d| d.is_craftable() && d.researched(researched) && skill >= d.skill).collect()
}
