//! Foundry ore blocks, raw materials, mining yield scaling, tool tiers, and worldgen metadata.

pub const BASE_YIELD: u32 = 40;

pub const COMPACTED_PLASTEEL: &str = "foundry_settlements:compacted_plasteel";
pub const SILVER_ORE: &str = "foundry_settlements:silver_ore";
pub const COMPACTED_STEEL: &str = "foundry_settlements:compacted_steel";
pub const URANIUM_ORE: &str = "foundry_settlements:uranium_ore";
pub const JADE_ORE: &str = "foundry_settlements:jade_ore";

pub const DEEPSLATE_COMPACTED_PLASTEEL: &str = "foundry_settlements:deepslate_compacted_plasteel";
pub const DEEPSLATE_SILVER_ORE: &str = "foundry_settlements:deepslate_silver_ore";
pub const DEEPSLATE_COMPACTED_STEEL: &str = "foundry_settlements:deepslate_compacted_steel";
pub const DEEPSLATE_URANIUM_ORE: &str = "foundry_settlements:deepslate_uranium_ore";
pub const DEEPSLATE_JADE_ORE: &str = "foundry_settlements:deepslate_jade_ore";

pub const PLASTEEL: &str = "foundry_settlements:plasteel";
pub const SILVER: &str = "foundry_settlements:silver";
pub const STEEL: &str = "foundry_settlements:steel";
pub const URANIUM: &str = "foundry_settlements:uranium";
pub const JADE: &str = "foundry_settlements:jade";

pub const ALL_MATERIALS: [&str; 5] = [PLASTEEL, SILVER, STEEL, URANIUM, JADE];

/// Minimum pickaxe tier required to harvest an ore block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    Wood = 0,
    Stone = 1,
    Iron = 2,
    Diamond = 3,
    Netherite = 4,
}

impl ToolTier {
    pub fn vanilla_tag(self) -> Option<&'static str> {
        match self {
            ToolTier::Wood => None,
            ToolTier::Stone => Some("minecraft:needs_stone_tool"),
            ToolTier::Iron => Some("minecraft:needs_iron_tool"),
            ToolTier::Diamond => Some("minecraft:needs_diamond_tool"),
            ToolTier::Netherite => Some("minecraft:needs_diamond_tool"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ToolTier::Wood => "wooden_pickaxe",
            ToolTier::Stone => "stone_pickaxe",
            ToolTier::Iron => "iron_pickaxe",
            ToolTier::Diamond => "diamond_pickaxe",
            ToolTier::Netherite => "netherite_pickaxe",
        }
    }
}

/// One Foundry ore block definition (stone or deepslate variant).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OreDef {
    pub block_id: &'static str,
    pub material_id: &'static str,
    pub hp: u32,
    pub hardness: f32,
    pub explosion_resistance: f32,
    pub min_tier: ToolTier,
    pub base_yield: u32,
    pub dig_ticks: u32,
    pub is_deepslate: bool,
}

pub const ORE_DEFS: [OreDef; 10] = [
    OreDef {
        block_id: COMPACTED_PLASTEEL,
        material_id: PLASTEEL,
        hp: 8000,
        hardness: 16.0,
        explosion_resistance: 9.0,
        min_tier: ToolTier::Diamond,
        base_yield: BASE_YIELD,
        dig_ticks: 210,
        is_deepslate: false,
    },
    OreDef {
        block_id: DEEPSLATE_COMPACTED_PLASTEEL,
        material_id: PLASTEEL,
        hp: 8000,
        hardness: 24.0,
        explosion_resistance: 9.0,
        min_tier: ToolTier::Diamond,
        base_yield: BASE_YIELD,
        dig_ticks: 270,
        is_deepslate: true,
    },
    OreDef {
        block_id: SILVER_ORE,
        material_id: SILVER,
        hp: 1500,
        hardness: 3.0,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Stone,
        base_yield: BASE_YIELD,
        dig_ticks: 40,
        is_deepslate: false,
    },
    OreDef {
        block_id: DEEPSLATE_SILVER_ORE,
        material_id: SILVER,
        hp: 1500,
        hardness: 4.5,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Stone,
        base_yield: BASE_YIELD,
        dig_ticks: 50,
        is_deepslate: true,
    },
    OreDef {
        block_id: COMPACTED_STEEL,
        material_id: STEEL,
        hp: 1500,
        hardness: 3.0,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Stone,
        base_yield: BASE_YIELD,
        dig_ticks: 40,
        is_deepslate: false,
    },
    OreDef {
        block_id: DEEPSLATE_COMPACTED_STEEL,
        material_id: STEEL,
        hp: 1500,
        hardness: 4.5,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Stone,
        base_yield: BASE_YIELD,
        dig_ticks: 50,
        is_deepslate: true,
    },
    OreDef {
        block_id: URANIUM_ORE,
        material_id: URANIUM,
        hp: 4000,
        hardness: 8.0,
        explosion_resistance: 6.0,
        min_tier: ToolTier::Iron,
        base_yield: BASE_YIELD,
        dig_ticks: 105,
        is_deepslate: false,
    },
    OreDef {
        block_id: DEEPSLATE_URANIUM_ORE,
        material_id: URANIUM,
        hp: 4000,
        hardness: 12.0,
        explosion_resistance: 6.0,
        min_tier: ToolTier::Iron,
        base_yield: BASE_YIELD,
        dig_ticks: 135,
        is_deepslate: true,
    },
    OreDef {
        block_id: JADE_ORE,
        material_id: JADE,
        hp: 1500,
        hardness: 3.0,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Iron,
        base_yield: BASE_YIELD,
        dig_ticks: 40,
        is_deepslate: false,
    },
    OreDef {
        block_id: DEEPSLATE_JADE_ORE,
        material_id: JADE,
        hp: 1500,
        hardness: 4.5,
        explosion_resistance: 3.0,
        min_tier: ToolTier::Iron,
        base_yield: BASE_YIELD,
        dig_ticks: 50,
        is_deepslate: true,
    },
];

/// Data-driven worldgen vein descriptor (veins of 4-12 blocks in rarity order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldgenDef {
    pub feature_id: &'static str,
    pub placed_id: &'static str,
    pub stone_block: &'static str,
    pub deepslate_block: &'static str,
    pub vein_size: u32,
    pub veins_per_chunk: u32,
    pub min_y: i32,
    pub max_y: i32,
}

/// Ordered from rarest to most common: plasteel & uranium, then jade, then silver & steel (vanilla gold ore is used for gold).
pub const WORLDGEN_DEFS: [WorldgenDef; 5] = [
    WorldgenDef {
        feature_id: "foundry_settlements:ore_compacted_plasteel",
        placed_id: "foundry_settlements:ore_compacted_plasteel",
        stone_block: COMPACTED_PLASTEEL,
        deepslate_block: DEEPSLATE_COMPACTED_PLASTEEL,
        vein_size: 4,
        veins_per_chunk: 1,
        min_y: -64,
        max_y: 0,
    },
    WorldgenDef {
        feature_id: "foundry_settlements:ore_uranium",
        placed_id: "foundry_settlements:ore_uranium",
        stone_block: URANIUM_ORE,
        deepslate_block: DEEPSLATE_URANIUM_ORE,
        vein_size: 5,
        veins_per_chunk: 2,
        min_y: -64,
        max_y: 16,
    },
    WorldgenDef {
        feature_id: "foundry_settlements:ore_jade",
        placed_id: "foundry_settlements:ore_jade",
        stone_block: JADE_ORE,
        deepslate_block: DEEPSLATE_JADE_ORE,
        vein_size: 6,
        veins_per_chunk: 4,
        min_y: -48,
        max_y: 32,
    },
    WorldgenDef {
        feature_id: "foundry_settlements:ore_silver",
        placed_id: "foundry_settlements:ore_silver",
        stone_block: SILVER_ORE,
        deepslate_block: DEEPSLATE_SILVER_ORE,
        vein_size: 9,
        veins_per_chunk: 7,
        min_y: -48,
        max_y: 48,
    },
    WorldgenDef {
        feature_id: "foundry_settlements:ore_compacted_steel",
        placed_id: "foundry_settlements:ore_compacted_steel",
        stone_block: COMPACTED_STEEL,
        deepslate_block: DEEPSLATE_COMPACTED_STEEL,
        vein_size: 12,
        veins_per_chunk: 10,
        min_y: -32,
        max_y: 96,
    },
];

pub fn def(block_id: &str) -> Option<&'static OreDef> {
    ORE_DEFS.iter().find(|d| d.block_id == block_id)
}

pub fn is_ore_block(block_id: &str) -> bool {
    def(block_id).is_some()
}

pub fn is_ore_path(path: &str) -> bool {
    ORE_DEFS.iter().any(|d| super::short(d.block_id) == path)
}

pub fn dig_ticks(block_id: &str) -> Option<u32> {
    def(block_id).map(|d| d.dig_ticks)
}

pub fn min_tool_tier(block_id: &str) -> Option<ToolTier> {
    def(block_id).map(|d| d.min_tier)
}

/// Harvest tier of a pickaxe item id; non-pickaxes return `None`.
pub fn pickaxe_tier(item_id: &str) -> Option<ToolTier> {
    let path = super::short(item_id);
    if !path.ends_with("_pickaxe") {
        return None;
    }
    Some(if path.starts_with("netherite_") {
        ToolTier::Netherite
    } else if path.starts_with("diamond_") {
        ToolTier::Diamond
    } else if path.starts_with("iron_") {
        ToolTier::Iron
    } else if path.starts_with("stone_") {
        ToolTier::Stone
    } else {
        ToolTier::Wood
    })
}

/// Whether `tool_id` meets the minimum pickaxe tier for `block_id`. Non-Foundry blocks return `true`.
pub fn can_mine_with(block_id: &str, tool_id: &str) -> bool {
    let Some(req) = min_tool_tier(block_id) else { return true };
    pickaxe_tier(tool_id).is_some_and(|t| t >= req)
}

/// Colonist mining yield multiplier from Mining skill (1..=10): 50% at skill 1, 100% at skill 6, 140% at skill 10.
pub fn mining_yield_mult(skill: u32) -> f32 {
    0.50 + 0.10 * (skill.clamp(1, 10) - 1) as f32
}

/// Difficulty yield multiplier (vanilla difficulty id: 0 peaceful, 1 easy, 2 normal, 3 hard).
pub fn difficulty_yield_mult(difficulty: u8) -> f32 {
    match difficulty {
        0 => 1.25,
        1 => 1.10,
        2 => 1.00,
        _ => 0.85,
    }
}

/// Final drop count for a Foundry ore block. Players mining by hand (`colonist_skill == None`) always get 40;
/// colonists scale 40 by their Mining skill yield and world difficulty. Fortune never applies.
pub fn ore_drop_count(block_id: &str, colonist_skill: Option<u32>, difficulty: u8) -> Option<u32> {
    let d = def(block_id)?;
    let count = match colonist_skill {
        Some(skill) => (d.base_yield as f32 * mining_yield_mult(skill) * difficulty_yield_mult(difficulty)).round().max(1.0) as u32,
        None => d.base_yield,
    };
    Some(count)
}

/// Parses `ore_worldgen = true|false` from a simple `foundry_settlements.toml` config text (default `true`).
pub fn parse_ore_worldgen_toml(text: &str) -> bool {
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() == "ore_worldgen" {
            return match v.trim().to_ascii_lowercase().as_str() {
                "false" | "0" | "no" | "off" => false,
                _ => true,
            };
        }
    }
    true
}
