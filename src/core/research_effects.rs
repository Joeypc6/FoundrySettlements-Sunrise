//! H2-research-tree: what finished research does. `level` reads the highest finished level of an effect;
//! one small function per wave-1 effect gives callers the number they need (they add one line each).
//! Wave 2 effects (combat, plantations, rails, ...) are stored in the tree and shown "not available
//! yet": moving one to wave 1 means adding its key to `research_tree::EFFECT_KEYS` and a function here.

use super::camp::Camp;
use super::research_tree::{EFFECT_KEYS, Effect, effect_key, tree};
use super::{Line, building, research_text};
use crate::line;

/// The highest finished level (1-based) of a wave-1 effect.
pub fn level_index(camp: &Camp, key: &str) -> Option<u32> {
    let t = tree();
    camp.research
        .done
        .iter()
        .filter_map(|id| t.node(id))
        .flat_map(|n| n.effects.iter())
        .filter(|e| effect_key(&e.id) == Some(key))
        .map(|e| e.level)
        .max()
}

/// A wave-1 effect's strength: the highest finished level's value (`HAPPINESS {0.05, 0.1, ...}`).
pub fn level(camp: &Camp, key: &str) -> Option<f64> {
    let idx = level_index(camp, key)?;
    let (id, _) = EFFECT_KEYS.iter().find(|(_, k)| *k == key)?;
    let e = tree().effect(id)?;
    e.levels.get(idx.checked_sub(1)? as usize).copied().or_else(|| e.levels.last().copied())
}

fn strength(camp: &Camp, key: &str) -> f32 {
    level(camp, key).unwrap_or(0.0) as f32
}

/// The colonists the camp may have: MineColonies' `CITIZEN_CAP` level values (25, 50, 100, 150, 500;
/// `CitizenConstants`), never below the starting cap.
pub fn cap(camp: &Camp) -> usize {
    level(camp, "CITIZEN_CAP").map_or(0, |v| v as usize).max(super::camp::MAX_COLONISTS)
}

/// `HAPPINESS`: mood points added to every colonist's baseline (level x 10; the scale is flagged).
pub fn mood_bonus(camp: &Camp) -> i32 {
    (strength(camp, "HAPPINESS") * 10.0).round() as i32
}

/// `WALKING`: the walk speed multiplier.
pub fn walk_mult(camp: &Camp) -> f32 {
    1.0 + strength(camp, "WALKING")
}

/// `LEVELING`: the profession XP multiplier.
pub fn xp_mult(camp: &Camp) -> f32 {
    1.0 + strength(camp, "LEVELING")
}

/// `SATURATION`: the multiplier on what a meal feeds.
pub fn saturation_mult(camp: &Camp) -> f32 {
    1.0 + strength(camp, "SATURATION")
}

/// `REGENERATION`: the multiplier on how fast bodies heal.
pub fn regeneration_mult(camp: &Camp) -> f32 {
    1.0 + strength(camp, "REGENERATION")
}

/// `HEALTH_BOOST`: hit points added to a colonist's maximum.
pub fn health_bonus(camp: &Camp) -> f32 {
    strength(camp, "HEALTH_BOOST")
}

/// `FARMING`: the farmers' extra yield chance.
pub fn farming_bonus(camp: &Camp) -> f32 {
    strength(camp, "FARMING")
}

/// `MORE_ORES`: the miners' extra drop chance.
pub fn ore_bonus(camp: &Camp) -> f32 {
    strength(camp, "MORE_ORES")
}

/// What a broken block gives the FARMING and MORE_ORES research a hold on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropKind {
    Crop,
    Ore,
}

/// Crops a farmer harvests (FARMING applies to them) and ore blocks a miner digs (MORE_ORES).
pub fn drop_kind(block_id: &str) -> Option<DropKind> {
    const CROPS: [&str; 15] = [
        "minecraft:wheat",
        "minecraft:carrots",
        "minecraft:potatoes",
        "minecraft:beetroots",
        "minecraft:nether_wart",
        "minecraft:melon",
        "minecraft:pumpkin",
        "minecraft:sweet_berry_bush",
        "minecraft:cocoa",
        "foundry_settlements:rice",
        "foundry_settlements:corn",
        "foundry_settlements:strawberry",
        "foundry_settlements:soybean",
        "foundry_settlements:brimleaf",
        "foundry_settlements:calming_herb",
    ];
    if CROPS.contains(&block_id) {
        Some(DropKind::Crop)
    } else if block_id.ends_with("_ore") || block_id == "minecraft:ancient_debris" || super::ores::is_ore_block(block_id) {
        Some(DropKind::Ore)
    } else {
        None
    }
}

/// The bonus the claim snapshot keeps for `kind`, in thousandths (a `Claim` must stay `Eq`).
pub fn drop_permille(camp: &Camp, kind: DropKind) -> u32 {
    let x = match kind {
        DropKind::Crop => farming_bonus(camp),
        DropKind::Ore => ore_bonus(camp),
    };
    (x.max(0.0) * 1000.0).round() as u32
}

/// A roll in `[0, 1)` that is the same for the same block and salt (so tests need no RNG).
pub fn roll_at(pos: [i32; 3], salt: u64) -> f32 {
    let h = (pos[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (pos[1] as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (pos[2] as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9) ^ salt.wrapping_mul(0x27D4_EB2F_1656_67C5);
    let h = (h ^ (h >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((h >> 40) & 0xFFFF) as f32 / 65536.0
}

/// The extra items a drop of `count` gets from a bonus of `permille` thousandths: the whole part, and
/// the fraction as a chance decided by `roll` (`0.5` on one item gives one more half the time).
pub fn extra_items(count: u32, permille: u32, roll: f32) -> u32 {
    let want = u64::from(count) * u64::from(permille);
    let whole = (want / 1000) as u32;
    let frac = (want % 1000) as f32 / 1000.0;
    whole + u32::from(roll < frac)
}

/// `WORK_LONGER`: game ticks colonists keep working after dusk (1 or 2 hours).
pub fn work_longer_ticks(camp: &Camp) -> u64 {
    (strength(camp, "WORK_LONGER") as u64) * 1000
}

/// `TOOL_DURABILITY`: the wear a tool takes for `amount` uses, `amount x (1 - x)` rounded by a roll
/// seeded with `seed` (so a 0.5 effect wears every other use).
pub fn tool_wear(camp: &Camp, amount: i32, seed: u64) -> i32 {
    let x = strength(camp, "TOOL_DURABILITY").clamp(0.0, 1.0);
    let want = amount as f32 * (1.0 - x);
    let roll = ((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) & 0xFFFF) as f32 / 65536.0;
    want.floor() as i32 + i32::from(roll < want.fract())
}

/// `RECIPE_MODE`: the hut setting `recipes` can pick recipes by stock.
pub fn recipe_mode(camp: &Camp) -> bool {
    level_index(camp, "RECIPE_MODE").is_some()
}

/// `BUILDER_MODE`: the builder hut's `builder_mode` setting is available (B3-construction).
pub fn builder_mode(camp: &Camp) -> bool {
    level_index(camp, "BUILDER_MODE").is_some()
}

/// A building-unlock effect: the hut cannot be ordered or upgraded until a node that unlocks it is done.
/// Huts no node unlocks are open from the start (MineColonies' rule).
pub fn hut_gate(camp: &Camp, building_id: &str) -> Result<(), Line> {
    let Some(id) = building::canonical(building_id) else { return Ok(()) };
    if id == super::net_hub::HUB {
        return super::net_hub::hub_gate(camp);
    }
    let t = tree();
    let nodes = t.unlockers(&id);
    if nodes.is_empty() || nodes.iter().any(|n| camp.research.done.contains(&n.id)) {
        return Ok(());
    }
    Err(line!("error.foundry_settlements.needs_research", "the %s needs the %s research", building::title(&id), research_text::node(nodes[0])))
}

/// The research colonists need before they build an RF converter.
pub const RF_CONVERTER_RESEARCH: &str = "foundry/metallurgy";

pub fn converter_gate(camp: &Camp) -> Result<(), Line> {
    if camp.research.has(RF_CONVERTER_RESEARCH) {
        return Ok(());
    }
    let name = line!("block.foundry_settlements.rf_converter", "RF-to-LV Converter");
    Err(line!("error.foundry_settlements.needs_research", "the %s needs the %s research", name, research_text::node_by_id(RF_CONVERTER_RESEARCH)))
}

/// The effect's state for a page: does it do anything yet.
pub fn works(e: &Effect) -> bool {
    super::research_tree::effect_works(e)
}
