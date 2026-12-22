//! Data-driven ore registry: every ore family is one JSON row under `data/<ns>/foundry_ores/*.json`.
//! No hardcoded ore lists, no `match` on ore ids, and no enum of ores; other namespaces and datapacks
//! can add or override entries without Rust changes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

const SHIPPED_BUNDLE: &str = include_str!("../../data/foundry_settlements/foundry_ores_bundle.json");

/// Minimum pickaxe tier required to harvest an ore block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
            ToolTier::Diamond | ToolTier::Netherite => Some("minecraft:needs_diamond_tool"),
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraderPoolSpec {
    pub kind: String,
    pub lot: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldgenSpec {
    pub feature: String,
    pub vein_size: u32,
    pub veins_per_chunk: u32,
    pub min_y: i32,
    pub max_y: i32,
    #[serde(default = "default_distribution")]
    pub distribution: String,
}

fn default_distribution() -> String {
    "trapezoid".to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureSpec {
    pub pattern: String,
    #[serde(default)]
    pub item_shape: String,
    pub palette: Vec<[u8; 3]>,
}

/// One ore family row loaded from `data/<ns>/foundry_ores/<name>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OreRow {
    pub id: String,
    #[serde(default)]
    pub deepslate_id: Option<String>,
    pub drop_item: String,
    pub hit_points: u32,
    #[serde(rename = "yield")]
    pub base_yield: u32,
    pub min_tool_tier: ToolTier,
    #[serde(default = "default_resistance")]
    pub explosion_resistance: f32,
    #[serde(default)]
    pub trade_value: Option<u32>,
    #[serde(default)]
    pub trader_pool: Option<TraderPoolSpec>,
    #[serde(default)]
    pub worldgen: Option<WorldgenSpec>,
    #[serde(default)]
    pub texture: Option<TextureSpec>,
}

fn default_resistance() -> f32 {
    3.0
}

impl OreRow {
    /// Hardness scaled from HP (1,500 HP = 3.0 stone, 4.5 deepslate).
    pub fn hardness(&self, is_deepslate: bool) -> f32 {
        let base = (self.hit_points as f32 / 1500.0) * 3.0;
        let scaled = if is_deepslate { base * 1.5 } else { base };
        (scaled * 10.0).round() / 10.0
    }

    /// Miner dig ticks scaled from HP (1,500 HP = 40 ticks stone, 50 ticks deepslate).
    pub fn dig_ticks(&self, is_deepslate: bool) -> u32 {
        let base = (self.hit_points as f32 / 1500.0) * 40.0;
        let scaled = if is_deepslate { base * 1.25 } else { base };
        scaled.round().max(1.0) as u32
    }
}

/// Resolved per-block entry (stone or deepslate variant of an [`OreRow`]).
#[derive(Clone, Debug, PartialEq)]
pub struct OreBlock {
    pub block_id: String,
    pub material_id: String,
    pub hp: u32,
    pub hardness: f32,
    pub explosion_resistance: f32,
    pub min_tier: ToolTier,
    pub base_yield: u32,
    pub dig_ticks: u32,
    pub is_deepslate: bool,
}

/// Live registry of all loaded ore rows across all namespaces and datapacks.
#[derive(Clone, Debug, Default)]
pub struct OreRegistry {
    rows: BTreeMap<String, OreRow>,
    blocks: BTreeMap<String, OreBlock>,
    short_paths: BTreeMap<String, String>,
    trade_values: BTreeMap<String, u32>,
    trader_pools: BTreeMap<String, Vec<(String, u32)>>,
}

impl OreRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads all shipped `data/foundry_settlements/foundry_ores/*.json` rows (bundled by `tools/make_ores.py`).
    pub fn shipped() -> Self {
        let rows: Vec<OreRow> = serde_json::from_str(SHIPPED_BUNDLE).expect("shipped ore bundle is valid json");
        let mut reg = Self::new();
        for row in rows {
            reg.insert(row);
        }
        reg
    }

    /// Loads every `*.json` file from `dir` into this registry (for datapacks and tests).
    pub fn load_dir(&mut self, dir: &Path) -> Result<usize, String> {
        let mut paths = Vec::new();
        let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                paths.push(p);
            }
        }
        paths.sort();
        let mut loaded = 0;
        for p in paths {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            self.load_json(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            loaded += 1;
        }
        Ok(loaded)
    }

    /// Parses and inserts (or overrides by `id`) one ore JSON row.
    pub fn load_json(&mut self, raw: &str) -> Result<(), String> {
        let row: OreRow = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        self.insert(row);
        Ok(())
    }

    pub fn insert(&mut self, row: OreRow) {
        self.rows.insert(row.id.clone(), row);
        self.rebuild_indexes();
    }

    fn rebuild_indexes(&mut self) {
        self.blocks.clear();
        self.short_paths.clear();
        self.trade_values.clear();
        self.trader_pools.clear();

        for row in self.rows.values() {
            let stone = OreBlock {
                block_id: row.id.clone(),
                material_id: row.drop_item.clone(),
                hp: row.hit_points,
                hardness: row.hardness(false),
                explosion_resistance: row.explosion_resistance,
                min_tier: row.min_tool_tier,
                base_yield: row.base_yield,
                dig_ticks: row.dig_ticks(false),
                is_deepslate: false,
            };
            self.short_paths.insert(super::short(&stone.block_id).to_owned(), stone.block_id.clone());
            self.blocks.insert(stone.block_id.clone(), stone);

            if let Some(deep_id) = &row.deepslate_id {
                let deep = OreBlock {
                    block_id: deep_id.clone(),
                    material_id: row.drop_item.clone(),
                    hp: row.hit_points,
                    hardness: row.hardness(true),
                    explosion_resistance: row.explosion_resistance,
                    min_tier: row.min_tool_tier,
                    base_yield: row.base_yield,
                    dig_ticks: row.dig_ticks(true),
                    is_deepslate: true,
                };
                self.short_paths.insert(super::short(&deep.block_id).to_owned(), deep.block_id.clone());
                self.blocks.insert(deep.block_id.clone(), deep);
            }

            if let Some(val) = row.trade_value {
                self.trade_values.insert(row.drop_item.clone(), val);
            }
            if let Some(pool) = &row.trader_pool {
                self.trader_pools.entry(pool.kind.clone()).or_default().push((row.drop_item.clone(), pool.lot));
            }
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = &OreRow> {
        self.rows.values()
    }

    pub fn blocks(&self) -> impl Iterator<Item = &OreBlock> {
        self.blocks.values()
    }

    pub fn block(&self, block_id: &str) -> Option<&OreBlock> {
        self.blocks.get(block_id)
    }

    pub fn is_ore_block(&self, block_id: &str) -> bool {
        self.blocks.contains_key(block_id)
    }

    pub fn is_ore_path(&self, path: &str) -> bool {
        self.short_paths.contains_key(path)
    }

    pub fn dig_ticks(&self, block_id: &str) -> Option<u32> {
        self.block(block_id).map(|b| b.dig_ticks)
    }

    pub fn min_tool_tier(&self, block_id: &str) -> Option<ToolTier> {
        self.block(block_id).map(|b| b.min_tier)
    }

    pub fn trade_value(&self, item_id: &str) -> Option<u32> {
        self.trade_values.get(item_id).copied()
    }

    pub fn trader_pool(&self, kind_key: &str) -> Vec<(String, u32)> {
        self.trader_pools.get(kind_key).cloned().unwrap_or_default()
    }

    pub fn placed_features(&self) -> Vec<String> {
        self.rows.values().filter_map(|r| r.worldgen.as_ref().map(|w| w.feature.clone())).collect()
    }

    /// Final drop count for an ore block in this registry. Players mining by hand (`colonist_skill == None`)
    /// get exact `base_yield` (no Fortune); colonists scale `base_yield` by Mining skill and difficulty.
    pub fn ore_drop_count(&self, block_id: &str, colonist_skill: Option<u32>, difficulty: u8) -> Option<u32> {
        let b = self.block(block_id)?;
        let count = match colonist_skill {
            Some(skill) => (b.base_yield as f32 * mining_yield_mult(skill) * difficulty_yield_mult(difficulty)).round().max(1.0) as u32,
            None => b.base_yield,
        };
        Some(count)
    }

    pub fn can_mine_with(&self, block_id: &str, tool_id: &str) -> bool {
        let Some(req) = self.min_tool_tier(block_id) else { return true };
        pickaxe_tier(tool_id).is_some_and(|t| t >= req)
    }
}

static LIVE_REGISTRY: OnceLock<RwLock<Arc<OreRegistry>>> = OnceLock::new();

fn live_lock() -> &'static RwLock<Arc<OreRegistry>> {
    LIVE_REGISTRY.get_or_init(|| RwLock::new(Arc::new(OreRegistry::shipped())))
}

/// Returns the current live ore registry (shipped defaults + any datapack overrides/additions).
pub fn registry() -> Arc<OreRegistry> {
    Arc::clone(&live_lock().read().unwrap_or_else(|e| e.into_inner()))
}

/// Replaces the live ore registry (called by engine data load or tests).
pub fn publish_registry(reg: OreRegistry) {
    *live_lock().write().unwrap_or_else(|e| e.into_inner()) = Arc::new(reg);
}

pub fn reset_registry() {
    publish_registry(OreRegistry::shipped());
}

pub fn def(block_id: &str) -> Option<OreBlock> {
    registry().block(block_id).cloned()
}

pub fn is_ore_block(block_id: &str) -> bool {
    registry().is_ore_block(block_id)
}

pub fn is_ore_path(path: &str) -> bool {
    registry().is_ore_path(path)
}

pub fn dig_ticks(block_id: &str) -> Option<u32> {
    registry().dig_ticks(block_id)
}

pub fn min_tool_tier(block_id: &str) -> Option<ToolTier> {
    registry().min_tool_tier(block_id)
}

pub fn trade_value(item_id: &str) -> Option<u32> {
    registry().trade_value(item_id)
}

pub fn trader_pool(kind_key: &str) -> Vec<(String, u32)> {
    registry().trader_pool(kind_key)
}

pub fn ore_drop_count(block_id: &str, colonist_skill: Option<u32>, difficulty: u8) -> Option<u32> {
    registry().ore_drop_count(block_id, colonist_skill, difficulty)
}

pub fn can_mine_with(block_id: &str, tool_id: &str) -> bool {
    registry().can_mine_with(block_id, tool_id)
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
    } else if path.starts_with("stone_") || path.starts_with("copper_") {
        ToolTier::Stone
    } else {
        ToolTier::Wood
    })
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

/// Parses `ore_worldgen = true|false` from a simple `foundry_settlements.toml` config text (default `true`).
pub fn parse_ore_worldgen_toml(text: &str) -> bool {
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() == "ore_worldgen" {
            return !matches!(v.trim().to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off");
        }
    }
    true
}
