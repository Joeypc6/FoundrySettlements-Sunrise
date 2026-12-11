//! Foundry-side replica of vanilla block-break timing (`Player.getDestroySpeed` and `BlockState.getDestroyProgress`).

use super::ores::{ToolTier, min_tool_tier, pickaxe_tier};
use super::{ToolKind, short};

/// What the world says about one colonist breaking one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigEnv {
    /// The block's destroy time (its hardness); negative when it cannot be broken.
    pub hardness: f32,
    /// Haste amplifier (from 0), when the colonist has it.
    pub haste: Option<i32>,
    /// Mining Fatigue amplifier (from 0), when the colonist has it.
    pub fatigue: Option<i32>,
    /// Efficiency level on the tool in hand.
    pub efficiency: u32,
    /// Eyes under water.
    pub submerged: bool,
    /// Aqua Affinity on the helmet.
    pub aqua_affinity: bool,
    /// Standing on solid ground.
    pub on_ground: bool,
}

impl DigEnv {
    /// A colonist on dry ground with no effects, for a block of `hardness`.
    pub fn plain(hardness: f32) -> DigEnv {
        DigEnv { hardness, haste: None, fatigue: None, efficiency: 0, submerged: false, aqua_affinity: false, on_ground: true }
    }
}

/// The tool that digs `block` fastest, and whether the block drops nothing without the right tool tier.
pub fn break_tool(block: &str) -> (Option<ToolKind>, bool) {
    let path = short(block);
    if super::jobs::dig_tool(block) == ToolKind::Shovel {
        return (Some(ToolKind::Shovel), false);
    }
    if path.ends_with("_log") || path.ends_with("_wood") || path.ends_with("_planks") || path.contains("fence") || path.contains("chest") || path.contains("crafting_table") || path.ends_with("_door") || path.contains("bookshelf") {
        return (Some(ToolKind::Axe), false);
    }
    if path.ends_with("_leaves") || path.ends_with("_wool") || path.ends_with("glass") {
        return (None, false);
    }
    (Some(ToolKind::Pickaxe), true)
}

/// The mining speed of a tool item by material (vanilla tool tiers).
pub fn tool_speed(item: &str) -> f32 {
    let path = short(item);
    if !ToolKind::Pickaxe.matches(item) && !ToolKind::Axe.matches(item) && !ToolKind::Shovel.matches(item) && !ToolKind::Hoe.matches(item) {
        return 1.0;
    }
    match path.split('_').next().unwrap_or("") {
        "wooden" => 2.0,
        "stone" => 4.0,
        "iron" => 6.0,
        "diamond" => 8.0,
        "netherite" => 9.0,
        "golden" => 12.0,
        _ => 1.0,
    }
}

/// The fewest tool tier whose drops the block needs.
fn needed_tier(block: &str) -> ToolTier {
    if let Some(t) = min_tool_tier(block) {
        return t;
    }
    match short(block) {
        "obsidian" | "crying_obsidian" | "respawn_anchor" | "ancient_debris" | "netherite_block" => ToolTier::Diamond,
        "diamond_block" | "emerald_block" | "gold_block" | "redstone_block" => ToolTier::Iron,
        "iron_block" | "lapis_block" => ToolTier::Stone,
        _ => ToolTier::Wood,
    }
}

/// Damage per tick `held` (the tool item in hand, if any) deals to `block` in `env`: 1.0 or more breaks it
/// in one tick. None when the block cannot be broken.
pub fn progress_per_tick(block: &str, held: Option<&str>, env: &DigEnv) -> Option<f32> {
    if env.hardness < 0.0 {
        return None;
    }
    let (kind, needs_tool) = break_tool(block);
    let tool = held.filter(|h| kind.is_some_and(|k| k.matches(h)));
    let mut speed = tool.map_or(1.0, tool_speed);
    let right_tier = match tool {
        Some(t) => kind != Some(ToolKind::Pickaxe) || pickaxe_tier(t).is_some_and(|tier| tier >= needed_tier(block)),
        None => false,
    };
    let correct = if needs_tool || min_tool_tier(block).is_some() { right_tier } else { true };
    if speed > 1.0 && env.efficiency > 0 {
        speed += (env.efficiency * env.efficiency + 1) as f32;
    }
    if let Some(amp) = env.haste {
        speed *= 1.0 + (amp + 1) as f32 * 0.2;
    }
    if let Some(amp) = env.fatigue {
        speed *= [0.3, 0.09, 0.0027, 0.00081][amp.clamp(0, 3) as usize];
    }
    if env.submerged && !env.aqua_affinity {
        speed /= 5.0;
    }
    if !env.on_ground {
        speed /= 5.0;
    }
    if env.hardness == 0.0 {
        return Some(1.0);
    }
    Some(speed / env.hardness / if correct { 30.0 } else { 100.0 })
}

/// Whole ticks vanilla needs for `block` with `held` in `env` at constant conditions.
pub fn ticks(block: &str, held: Option<&str>, env: &DigEnv) -> Option<u32> {
    let p = progress_per_tick(block, held, env)?;
    Some(if p >= 1.0 { 1 } else { (1.0 / p - 1e-3).ceil() as u32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(block: &str, held: Option<&str>, hardness: f32) -> u32 {
        ticks(block, held, &DigEnv::plain(hardness)).unwrap()
    }

    #[test]
    fn stone_with_each_pickaxe_matches_vanilla() {
        assert_eq!(t("minecraft:stone", Some("minecraft:wooden_pickaxe"), 1.5), 23);
        assert_eq!(t("minecraft:stone", Some("minecraft:stone_pickaxe"), 1.5), 12);
        assert_eq!(t("minecraft:stone", Some("minecraft:iron_pickaxe"), 1.5), 8);
        assert_eq!(t("minecraft:stone", Some("minecraft:diamond_pickaxe"), 1.5), 6);
        assert_eq!(t("minecraft:stone", Some("minecraft:golden_pickaxe"), 1.5), 4);
    }

    #[test]
    fn stone_by_hand_is_slow_and_wrong_for_drops() {
        assert_eq!(t("minecraft:stone", None, 1.5), 150);
    }

    #[test]
    fn dirt_by_hand_and_with_a_shovel() {
        assert_eq!(t("minecraft:dirt", None, 0.5), 15);
        assert_eq!(t("minecraft:dirt", Some("minecraft:iron_shovel"), 0.5), 3);
        assert_eq!(t("minecraft:dirt", Some("minecraft:diamond_shovel"), 0.5), 2);
    }

    #[test]
    fn obsidian_needs_a_diamond_pickaxe_to_be_fast() {
        assert_eq!(t("minecraft:obsidian", Some("minecraft:diamond_pickaxe"), 50.0), 188);
        assert_eq!(t("minecraft:obsidian", Some("minecraft:iron_pickaxe"), 50.0), 834);
    }

    #[test]
    fn logs_by_hand_and_with_an_axe() {
        assert_eq!(t("minecraft:oak_log", None, 2.0), 60);
        assert_eq!(t("minecraft:oak_log", Some("minecraft:iron_axe"), 2.0), 10);
    }

    #[test]
    fn efficiency_haste_fatigue_water_and_air_scale_the_speed() {
        let base = DigEnv::plain(1.5);
        let iron = Some("minecraft:iron_pickaxe");
        let eff = DigEnv { efficiency: 3, ..base };
        assert_eq!(ticks("minecraft:stone", iron, &eff), Some(3));
        let haste = DigEnv { haste: Some(1), ..base };
        assert_eq!(ticks("minecraft:stone", iron, &haste), Some(6));
        let fatigue = DigEnv { fatigue: Some(1), ..base };
        assert_eq!(ticks("minecraft:stone", iron, &fatigue), Some(84));
        let wet = DigEnv { submerged: true, ..base };
        assert_eq!(ticks("minecraft:stone", iron, &wet), Some(38));
        let aqua = DigEnv { submerged: true, aqua_affinity: true, ..base };
        assert_eq!(ticks("minecraft:stone", iron, &aqua), Some(8));
        let air = DigEnv { on_ground: false, ..base };
        assert_eq!(ticks("minecraft:stone", iron, &air), Some(38));
    }

    #[test]
    fn bedrock_cannot_be_broken_and_instant_blocks_take_one_tick() {
        assert_eq!(ticks("minecraft:bedrock", None, &DigEnv::plain(-1.0)), None);
        assert_eq!(ticks("minecraft:torch", None, &DigEnv::plain(0.0)), Some(1));
        assert_eq!(t("minecraft:stone", Some("minecraft:netherite_pickaxe"), 0.1), 1);
    }
}
