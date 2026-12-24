//! Foundry-side replica of vanilla block-break timing (`Player.getDestroySpeed` and `BlockState.getDestroyProgress`).

use super::ores::{ToolTier, min_tool_tier};
use super::{ToolKind, World, short};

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
    /// The `block_break_speed` attribute.
    pub break_speed: f32,
    /// What the held stack's `minecraft:tool` rules say; None where the host can't ask.
    pub harvests: Option<bool>,
    /// Percent of mining speed the tool in hand loses for being tainted.
    pub tainted_slow: i32,
    /// The held stack's own mining speed on the block (`minecraft:tool` rules or default); None where the host can't ask.
    pub tool_speed: Option<f32>,
}

impl DigEnv {
    /// A colonist on dry ground with no effects, for a block of `hardness`.
    pub fn plain(hardness: f32) -> DigEnv {
        DigEnv { hardness, haste: None, fatigue: None, efficiency: 0, submerged: false, aqua_affinity: false, on_ground: true, break_speed: 1.0, harvests: None, tainted_slow: 0, tool_speed: None }
    }
}

/// How a block is broken: the one answer ordering, fetching, acting and timing share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakRule {
    /// The tool that digs it fastest (None: bare hands are as good).
    pub tool: Option<ToolKind>,
    /// The fewest tier of that tool the block drops with (None: it drops whatever breaks it).
    pub drop_tier: Option<ToolTier>,
}

const MINEABLE: [(ToolKind, &str); 4] = [
    (ToolKind::Pickaxe, "minecraft:mineable/pickaxe"),
    (ToolKind::Axe, "minecraft:mineable/axe"),
    (ToolKind::Shovel, "minecraft:mineable/shovel"),
    (ToolKind::Hoe, "minecraft:mineable/hoe"),
];

/// Reads the block's `mineable/*` and `needs_*_tool` tags; Foundry's ore rows name their own tier.
pub fn break_rule(w: &dyn World, block: &str) -> BreakRule {
    let ore = min_tool_tier(block);
    let needs_tool = ore.is_some() || w.requires_correct_tool(block);
    let mineable = MINEABLE.iter().find(|(_, tag)| w.block_tagged(block, tag)).map(|(kind, _)| *kind);
    // Cobweb and wool carry no mineable tag; shears are their tool.
    let shears = short(block) == "cobweb" || w.block_tagged(block, "minecraft:wool");
    let tool = mineable.or_else(|| ore.map(|_| ToolKind::Pickaxe)).or(shears.then_some(ToolKind::Shears));
    let tagged_tier = || {
        [ToolTier::Diamond, ToolTier::Iron, ToolTier::Stone]
            .into_iter()
            .find(|t| t.vanilla_tag().is_some_and(|tag| w.block_tagged(block, tag)))
            .unwrap_or(ToolTier::Wood)
    };
    BreakRule { tool, drop_tier: needs_tool.then(|| ore.unwrap_or_else(tagged_tier)) }
}

/// The mining speed of a tool item by material, for hosts that can't ask the stack.
pub fn tool_speed(item: &str) -> f32 {
    let path = short(item);
    if !ToolKind::Pickaxe.matches(item) && !ToolKind::Axe.matches(item) && !ToolKind::Shovel.matches(item) && !ToolKind::Hoe.matches(item) {
        return 1.0;
    }
    match path.split('_').next().unwrap_or("") {
        "wooden" => 2.0,
        "stone" => 4.0,
        "copper" => 5.0,
        "iron" => 6.0,
        "diamond" => 8.0,
        "netherite" => 9.0,
        "golden" => 12.0,
        _ => 1.0,
    }
}

/// The material tier of a tool item, by its name prefix (modded blocks ask it of axes and shovels too).
pub fn tool_tier(item: &str) -> ToolTier {
    match short(item).split('_').next().unwrap_or("") {
        "netherite" => ToolTier::Netherite,
        "diamond" => ToolTier::Diamond,
        "iron" => ToolTier::Iron,
        "stone" | "copper" => ToolTier::Stone,
        _ => ToolTier::Wood,
    }
}

/// Whether `item` gets drops from `block`: the game's own tool rules where it answers, else the material by name.
pub fn harvests(w: &dyn World, item: &str, block: &str, min_tier: ToolTier) -> bool {
    // Foundry ores name their own tier, finer than the game's tags (netherite).
    let game = if min_tool_tier(block).is_some() { None } else { w.tool_harvests(item, block) };
    game.unwrap_or_else(|| tool_tier(item) >= min_tier)
}

/// Damage per tick `held` (the tool item in hand, if any) deals to a block of `rule` in `env`: 1.0 or more
/// breaks it in one tick. None when the block cannot be broken.
pub fn progress_per_tick(rule: BreakRule, held: Option<&str>, env: &DigEnv) -> Option<f32> {
    if env.hardness < 0.0 {
        return None;
    }
    let tool = held.filter(|h| rule.tool.is_some_and(|k| k.matches(h)));
    // Shears are fast only on cobweb (the one that needs them for drops) and wool.
    let by_name = || tool.map_or(1.0, |t| match rule.tool {
        Some(ToolKind::Shears) if rule.drop_tier.is_some() => 15.0,
        Some(ToolKind::Shears) => 5.0,
        _ => tool_speed(t),
    });
    let mut speed = held.and(env.tool_speed).unwrap_or_else(by_name);
    let correct = rule.drop_tier.is_none_or(|need| {
        env.harvests.unwrap_or_else(|| tool.is_some_and(|t| tool_tier(t) >= need))
    });
    if speed > 1.0 && env.efficiency > 0 {
        speed += (env.efficiency * env.efficiency + 1) as f32;
    }
    if held.is_some() {
        speed *= 1.0 - env.tainted_slow.clamp(0, 100) as f32 / 100.0;
    }
    if let Some(amp) = env.haste {
        speed *= 1.0 + (amp + 1) as f32 * 0.2;
    }
    if let Some(amp) = env.fatigue {
        speed *= [0.3, 0.09, 0.0027, 0.00081][amp.clamp(0, 3) as usize];
    }
    speed *= env.break_speed;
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

/// Whole ticks vanilla needs for a block of `rule` with `held` in `env` at constant conditions.
pub fn ticks(rule: BreakRule, held: Option<&str>, env: &DigEnv) -> Option<u32> {
    let p = progress_per_tick(rule, held, env)?;
    Some(if p >= 1.0 { 1 } else { (1.0 / p - 1e-3).ceil() as u32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_needing_iron_is_slow_for_a_stone_axe() {
        let rule = BreakRule { tool: Some(ToolKind::Axe), drop_tier: Some(ToolTier::Iron) };
        let env = DigEnv::plain(2.0);
        assert_eq!(ticks(rule, Some("minecraft:stone_axe"), &env), Some(50));
        assert_eq!(ticks(rule, Some("minecraft:iron_axe"), &env), Some(10));
    }

    #[test]
    fn a_tainted_tool_digs_slower() {
        let env = DigEnv::plain(1.5);
        let slow = DigEnv { tainted_slow: 20, ..env };
        let pick = Some("minecraft:iron_pickaxe");
        let (clean, tainted) = (progress_per_tick(STONE, pick, &env).unwrap(), progress_per_tick(STONE, pick, &slow).unwrap());
        assert!((tainted / clean - 0.8).abs() < 1e-5);
    }

    const STONE: BreakRule = BreakRule { tool: Some(ToolKind::Pickaxe), drop_tier: Some(ToolTier::Wood) };
    const OBSIDIAN: BreakRule = BreakRule { tool: Some(ToolKind::Pickaxe), drop_tier: Some(ToolTier::Diamond) };
    const DIRT: BreakRule = BreakRule { tool: Some(ToolKind::Shovel), drop_tier: None };
    const LOG: BreakRule = BreakRule { tool: Some(ToolKind::Axe), drop_tier: None };
    const BARE: BreakRule = BreakRule { tool: None, drop_tier: None };

    fn t(block: BreakRule, held: Option<&str>, hardness: f32) -> u32 {
        ticks(block, held, &DigEnv::plain(hardness)).unwrap()
    }

    #[test]
    fn stone_with_each_pickaxe_matches_vanilla() {
        assert_eq!(t(STONE, Some("minecraft:wooden_pickaxe"), 1.5), 23);
        assert_eq!(t(STONE, Some("minecraft:stone_pickaxe"), 1.5), 12);
        assert_eq!(t(STONE, Some("minecraft:iron_pickaxe"), 1.5), 8);
        assert_eq!(t(STONE, Some("minecraft:diamond_pickaxe"), 1.5), 6);
        assert_eq!(t(STONE, Some("minecraft:golden_pickaxe"), 1.5), 4);
    }

    #[test]
    fn stone_by_hand_is_slow_and_wrong_for_drops() {
        assert_eq!(t(STONE, None, 1.5), 150);
    }

    #[test]
    fn copper_pickaxe_and_shears_match_vanilla() {
        assert_eq!(t(STONE, Some("minecraft:copper_pickaxe"), 1.5), 9);
        let web = BreakRule { tool: Some(ToolKind::Shears), drop_tier: Some(ToolTier::Wood) };
        assert_eq!(t(web, Some("minecraft:shears"), 4.0), 8);
        let wool = BreakRule { tool: Some(ToolKind::Shears), drop_tier: None };
        assert_eq!(t(wool, Some("minecraft:shears"), 0.8), 5);
        assert_eq!(t(wool, None, 0.8), 24);
    }

    #[test]
    fn a_modded_tool_digs_at_the_speed_its_stack_states() {
        let base = DigEnv::plain(1.5);
        let drill = Some("mod:mythril_pickaxe");
        assert_eq!(ticks(STONE, drill, &base), Some(45), "the name alone says hand speed");
        let asked = DigEnv { tool_speed: Some(14.0), ..base };
        assert_eq!(ticks(STONE, drill, &asked), Some(4));
        assert_eq!(ticks(STONE, drill, &DigEnv { efficiency: 1, ..asked }), Some(3));
        assert_eq!(ticks(STONE, None, &asked), Some(150), "a bare hand takes no tool's speed");
    }

    #[test]
    fn tool_rules_and_break_speed_override_the_name_table() {
        let base = DigEnv::plain(1.5);
        let wooden = Some("minecraft:wooden_pickaxe");
        assert_eq!(ticks(STONE, wooden, &DigEnv { harvests: Some(false), ..base }), Some(75));
        assert_eq!(ticks(STONE, None, &DigEnv { harvests: Some(true), ..base }), Some(45));
        assert_eq!(ticks(STONE, wooden, &DigEnv { break_speed: 0.5, ..base }), Some(45));
    }

    #[test]
    fn dirt_by_hand_and_with_a_shovel() {
        assert_eq!(t(DIRT, None, 0.5), 15);
        assert_eq!(t(DIRT, Some("minecraft:iron_shovel"), 0.5), 3);
        assert_eq!(t(DIRT, Some("minecraft:diamond_shovel"), 0.5), 2);
    }

    #[test]
    fn obsidian_needs_a_diamond_pickaxe_to_be_fast() {
        assert_eq!(t(OBSIDIAN, Some("minecraft:diamond_pickaxe"), 50.0), 188);
        assert_eq!(t(OBSIDIAN, Some("minecraft:iron_pickaxe"), 50.0), 834);
    }

    #[test]
    fn logs_by_hand_and_with_an_axe() {
        assert_eq!(t(LOG, None, 2.0), 60);
        assert_eq!(t(LOG, Some("minecraft:iron_axe"), 2.0), 10);
    }

    #[test]
    fn efficiency_haste_fatigue_water_and_air_scale_the_speed() {
        let base = DigEnv::plain(1.5);
        let iron = Some("minecraft:iron_pickaxe");
        let eff = DigEnv { efficiency: 3, ..base };
        assert_eq!(ticks(STONE, iron, &eff), Some(3));
        let haste = DigEnv { haste: Some(1), ..base };
        assert_eq!(ticks(STONE, iron, &haste), Some(6));
        let fatigue = DigEnv { fatigue: Some(1), ..base };
        assert_eq!(ticks(STONE, iron, &fatigue), Some(84));
        let wet = DigEnv { submerged: true, ..base };
        assert_eq!(ticks(STONE, iron, &wet), Some(38));
        let aqua = DigEnv { submerged: true, aqua_affinity: true, ..base };
        assert_eq!(ticks(STONE, iron, &aqua), Some(8));
        let air = DigEnv { on_ground: false, ..base };
        assert_eq!(ticks(STONE, iron, &air), Some(38));
    }

    #[test]
    fn bedrock_cannot_be_broken_and_instant_blocks_take_one_tick() {
        assert_eq!(ticks(STONE, None, &DigEnv::plain(-1.0)), None);
        assert_eq!(ticks(BARE, None, &DigEnv::plain(0.0)), Some(1));
        assert_eq!(t(STONE, Some("minecraft:netherite_pickaxe"), 0.1), 1);
    }
}
