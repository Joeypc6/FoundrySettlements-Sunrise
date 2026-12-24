//! FOOD1: rebalanced food nutrition/saturation table for colonists and players, plus hunger-drain
//! tuning and raw-food mood penalties. Pure data and math; `engine/food.rs` applies the player
//! rebalance and tooltip lines.

use super::rules::Rules;
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::Line;
use crate::line;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Colonist hunger drain per tick when `food_rebalance` is enabled (60 hunger/day -> ~2-3 meals/day).
pub const HUNGER_PER_TICK_REBALANCED: f32 = 60.0 / 24_000.0;

/// Legacy colonist hunger drain per tick when `food_rebalance` is off (40 hunger/day).
pub const HUNGER_PER_TICK_VANILLA: f32 = 40.0 / 24_000.0;

/// Mood thought applied when a colonist eats raw non-raw-safe food under `food_rebalance`.
pub const ATE_RAW_FOOD: ThoughtDef = ThoughtDef {
    key: "ate_raw_food",
    lang: "thought.foundry_settlements.ate_raw_food",
    en: "Ate raw food",
    raw: -5,
    span: DAY / 2,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// Broad preparation tier of a food item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MealTier {
    Raw,
    Simple,
    Fine,
    Hearty,
}

/// Per-item nutrition, saturation, rawness and spoilage profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodDef {
    pub id: &'static str,
    /// Vanilla food points (e.g. bread = 5.0, cooked_beef = 8.0).
    pub vanilla_nutrition: f32,
    /// Vanilla saturation restored (`nutrition * saturation_modifier * 2`).
    pub vanilla_saturation: f32,
    /// Rebalanced food points (used for colonists and, when enabled, players).
    pub nutrition: f32,
    /// Rebalanced saturation restored when eaten by a player.
    pub saturation: f32,
    /// True for uncooked produce, raw meats, berries, fruits.
    pub raw: bool,
    /// True if eating raw does not incur the "Ate raw food" colonist mood penalty.
    pub raw_safe: bool,
    pub meal_tier: MealTier,
    /// Shelf life in days at rate 1 (>= 10 C); `None` = never rots.
    pub shelf_days: Option<f32>,
    /// Whether colonists will eat this item from stockpiles.
    pub colonist_edible: bool,
}

impl FoodDef {
    /// Whole food points restored to a player (0..=20 scale), rounded to at least 1 if positive.
    pub fn player_nutrition(&self) -> i32 {
        if self.nutrition <= 0.0 {
            0
        } else {
            self.nutrition.round().max(1.0) as i32
        }
    }
}

/// Rebalanced vanilla food table.
///
/// Raw crops/berries restore very little hunger; bread and baked potatoes are scaled down ~50%;
/// cooked meats and hearty stews remain the best meals without filling an entire day in one bite.
pub const FOODS: &[FoodDef] = &[
    // Raw produce (incurs raw-food mood penalty for colonists)
    FoodDef { id: "minecraft:potato", vanilla_nutrition: 1.0, vanilla_saturation: 0.6, nutrition: 0.5, saturation: 0.3, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(30.0), colonist_edible: false },
    FoodDef { id: "minecraft:carrot", vanilla_nutrition: 3.0, vanilla_saturation: 3.6, nutrition: 1.5, saturation: 1.2, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(30.0), colonist_edible: true },
    FoodDef { id: "minecraft:beetroot", vanilla_nutrition: 1.0, vanilla_saturation: 1.2, nutrition: 0.5, saturation: 0.4, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(30.0), colonist_edible: true },
    FoodDef { id: "minecraft:beef", vanilla_nutrition: 3.0, vanilla_saturation: 1.8, nutrition: 1.0, saturation: 0.6, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:porkchop", vanilla_nutrition: 3.0, vanilla_saturation: 1.8, nutrition: 1.0, saturation: 0.6, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:chicken", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 0.75, saturation: 0.4, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:mutton", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 0.75, saturation: 0.4, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:rabbit", vanilla_nutrition: 3.0, vanilla_saturation: 1.8, nutrition: 1.0, saturation: 0.6, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:cod", vanilla_nutrition: 2.0, vanilla_saturation: 0.4, nutrition: 0.75, saturation: 0.2, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    FoodDef { id: "minecraft:salmon", vanilla_nutrition: 2.0, vanilla_saturation: 0.4, nutrition: 0.75, saturation: 0.2, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(2.0), colonist_edible: false },
    // Raw-safe fruits and berries (no raw-food mood penalty)
    FoodDef { id: "minecraft:apple", vanilla_nutrition: 4.0, vanilla_saturation: 2.4, nutrition: 1.5, saturation: 1.0, raw: true, raw_safe: true, meal_tier: MealTier::Raw, shelf_days: Some(14.0), colonist_edible: true },
    FoodDef { id: "minecraft:sweet_berries", vanilla_nutrition: 2.0, vanilla_saturation: 0.4, nutrition: 1.0, saturation: 0.4, raw: true, raw_safe: true, meal_tier: MealTier::Raw, shelf_days: Some(14.0), colonist_edible: true },
    FoodDef { id: "minecraft:glow_berries", vanilla_nutrition: 2.0, vanilla_saturation: 0.4, nutrition: 1.0, saturation: 0.4, raw: true, raw_safe: true, meal_tier: MealTier::Raw, shelf_days: Some(14.0), colonist_edible: true },
    FoodDef { id: "minecraft:melon_slice", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 1.0, saturation: 0.5, raw: true, raw_safe: true, meal_tier: MealTier::Raw, shelf_days: Some(14.0), colonist_edible: true },
    // Simple baked / cooked staples (~50% of vanilla)
    FoodDef { id: "minecraft:bread", vanilla_nutrition: 5.0, vanilla_saturation: 6.0, nutrition: 2.5, saturation: 2.5, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:baked_potato", vanilla_nutrition: 5.0, vanilla_saturation: 6.0, nutrition: 2.5, saturation: 2.5, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_cod", vanilla_nutrition: 5.0, vanilla_saturation: 6.0, nutrition: 3.0, saturation: 3.0, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_rabbit", vanilla_nutrition: 5.0, vanilla_saturation: 6.0, nutrition: 3.0, saturation: 3.0, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:dried_kelp", vanilla_nutrition: 1.0, vanilla_saturation: 0.6, nutrition: 0.5, saturation: 0.3, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(70.0), colonist_edible: false },
    FoodDef { id: "minecraft:cookie", vanilla_nutrition: 2.0, vanilla_saturation: 0.4, nutrition: 1.0, saturation: 0.4, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(70.0), colonist_edible: false },
    // Fine cooked meats and pies
    FoodDef { id: "minecraft:cooked_chicken", vanilla_nutrition: 6.0, vanilla_saturation: 7.2, nutrition: 3.5, saturation: 3.6, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_mutton", vanilla_nutrition: 6.0, vanilla_saturation: 9.6, nutrition: 3.5, saturation: 4.2, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_salmon", vanilla_nutrition: 6.0, vanilla_saturation: 9.6, nutrition: 3.5, saturation: 4.2, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:pumpkin_pie", vanilla_nutrition: 8.0, vanilla_saturation: 4.8, nutrition: 4.0, saturation: 2.4, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_beef", vanilla_nutrition: 8.0, vanilla_saturation: 12.8, nutrition: 4.5, saturation: 5.4, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:cooked_porkchop", vanilla_nutrition: 8.0, vanilla_saturation: 12.8, nutrition: 4.5, saturation: 5.4, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(4.0), colonist_edible: true },
    // Hearty stews and enriched foods
    FoodDef { id: "minecraft:beetroot_soup", vanilla_nutrition: 6.0, vanilla_saturation: 7.2, nutrition: 4.0, saturation: 4.5, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:mushroom_stew", vanilla_nutrition: 6.0, vanilla_saturation: 7.2, nutrition: 4.0, saturation: 4.5, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:rabbit_stew", vanilla_nutrition: 10.0, vanilla_saturation: 12.0, nutrition: 6.0, saturation: 7.2, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "minecraft:golden_carrot", vanilla_nutrition: 6.0, vanilla_saturation: 14.4, nutrition: 4.0, saturation: 7.2, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: None, colonist_edible: false },
    FoodDef { id: "minecraft:golden_apple", vanilla_nutrition: 4.0, vanilla_saturation: 9.6, nutrition: 3.0, saturation: 5.4, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: None, colonist_edible: false },
    // FOOD3: New survival crops (produce and cooked meals)
    FoodDef { id: "foundry_settlements:rice", vanilla_nutrition: 1.0, vanilla_saturation: 0.6, nutrition: 0.75, saturation: 0.4, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(40.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:corn", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 1.0, saturation: 0.8, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(60.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:strawberry", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 1.5, saturation: 0.8, raw: true, raw_safe: true, meal_tier: MealTier::Raw, shelf_days: Some(10.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:soybean", vanilla_nutrition: 2.0, vanilla_saturation: 1.2, nutrition: 1.0, saturation: 0.8, raw: true, raw_safe: false, meal_tier: MealTier::Raw, shelf_days: Some(50.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:rice_bowl", vanilla_nutrition: 5.0, vanilla_saturation: 6.0, nutrition: 3.0, saturation: 3.2, raw: false, raw_safe: true, meal_tier: MealTier::Simple, shelf_days: Some(4.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:roasted_corn", vanilla_nutrition: 6.0, vanilla_saturation: 7.2, nutrition: 3.5, saturation: 4.0, raw: false, raw_safe: true, meal_tier: MealTier::Fine, shelf_days: Some(5.0), colonist_edible: true },
    FoodDef { id: "foundry_settlements:soybean_stew", vanilla_nutrition: 8.0, vanilla_saturation: 9.6, nutrition: 5.0, saturation: 6.0, raw: false, raw_safe: true, meal_tier: MealTier::Hearty, shelf_days: Some(4.0), colonist_edible: true },
];

/// Look up a food definition by item id.
pub fn def(item: &str) -> Option<&'static FoodDef> {
    FOODS.iter().find(|f| f.id == item)
}

/// Colonist hunger drain per tick under `rules`.
pub fn hunger_per_tick(rules: &Rules) -> f32 {
    if rules.food_rebalance {
        HUNGER_PER_TICK_REBALANCED
    } else {
        HUNGER_PER_TICK_VANILLA
    }
}

/// Effective food points for a colonist eating `item`.
///
/// Returns `None` for non-colonist-edible items. When `rebalance` is false, returns the vanilla
/// food points so disabling `food_rebalance` restores legacy behaviour.
pub fn colonist_nutrition(item: &str, rebalance: bool) -> Option<f32> {
    if let Some(n) = super::infest::jelly::nutrition(item) {
        return Some(n as f32);
    }
    let Some(f) = def(item) else { return other_food(item).map(|(n, _)| n) };
    if !f.colonist_edible {
        return None;
    }
    Some(if rebalance { f.nutrition } else { f.vanilla_nutrition })
}

/// Colonist hunger restored (on the 0..=100 camp scale) by eating one `item`.
pub fn colonist_hunger_gain(item: &str, rebalance: bool, saturation_mult: f32) -> f32 {
    colonist_nutrition(item, rebalance).unwrap_or(0.0) * 5.0 * saturation_mult
}

/// Whether eating `item` applies the "Ate raw food" mood penalty to a colonist.
pub fn gives_raw_mood_penalty(item: &str) -> bool {
    def(item).is_some_and(|f| f.raw && !f.raw_safe)
}

/// Whether `item` is a prepared meal (cooked, baked or stew) rather than raw produce.
pub fn is_prepared(item: &str) -> bool {
    if super::infest::jelly::nutrition(item).is_some() {
        return true;
    }
    def(item).map_or_else(|| other_food(item).is_some(), |f| f.colonist_edible && !f.raw)
}

/// Items with a food component and no row here: (food points, saturation). A plain meal each.
static OTHER_FOOD: RwLock<BTreeMap<String, (f32, f32)>> = RwLock::new(BTreeMap::new());

fn other_food(item: &str) -> Option<(f32, f32)> {
    OTHER_FOOD.read().unwrap_or_else(|e| e.into_inner()).get(item).copied()
}

/// Records the food components of the registered items; an item with a row here keeps it.
pub fn learn_foods(foods: impl IntoIterator<Item = (String, f32, f32)>) {
    let mut known = OTHER_FOOD.write().unwrap_or_else(|e| e.into_inner());
    for (item, nutrition, saturation) in foods {
        let own = def(&item).is_some() || super::infest::jelly::nutrition(&item).is_some() || OTHER_FOODS.iter().any(|(id, ..)| *id == item);
        if !own && nutrition > 0.0 {
            known.insert(item, (nutrition, saturation));
        }
    }
}

/// Meals or snacks a colonist keeps in its pack.
pub const PACK_MEALS: u32 = 3;

/// A status effect eating an item may give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodEffect {
    pub id: &'static str,
    pub ticks: i32,
    pub amplifier: i32,
    pub chance: f32,
}

const fn effect(id: &'static str, ticks: i32, amplifier: i32, chance: f32) -> FoodEffect {
    FoodEffect { id, ticks, amplifier, chance }
}

/// Vanilla foods missing from [`FOODS`]: (id, food points, saturation).
const OTHER_FOODS: [(&str, f32, f32); 6] = [
    ("minecraft:enchanted_golden_apple", 4.0, 9.6),
    ("minecraft:suspicious_stew", 6.0, 7.2),
    ("minecraft:rotten_flesh", 4.0, 0.8),
    ("minecraft:spider_eye", 2.0, 3.2),
    ("minecraft:poisonous_potato", 2.0, 1.2),
    ("minecraft:pufferfish", 1.0, 0.2),
];

/// Food points and saturation one `item` gives whoever eats it, colonist stock food or not.
pub fn portion(item: &str, rebalance: bool) -> Option<(f32, f32)> {
    if let Some(n) = super::infest::jelly::nutrition(item) {
        return Some((n as f32, 0.0));
    }
    if let Some(f) = def(item) {
        return Some(if rebalance { (f.nutrition, f.saturation) } else { (f.vanilla_nutrition, f.vanilla_saturation) });
    }
    OTHER_FOODS.iter().find(|(id, ..)| *id == item).map(|(_, n, s)| (*n, *s)).or_else(|| other_food(item))
}

/// How readily a colonist eats a carried `item`: 0 stock food, 1 treats, 2 only when starving.
pub fn pack_rank(item: &str) -> Option<u8> {
    if colonist_nutrition(item, false).is_some() {
        return Some(0);
    }
    portion(item, false)?;
    Some(match item {
        "minecraft:golden_apple" | "minecraft:enchanted_golden_apple" | "minecraft:golden_carrot" | "minecraft:suspicious_stew" | "minecraft:cookie" | "minecraft:dried_kelp" => 1,
        _ => 2,
    })
}

/// Whether `item` is a meal or snack worth keeping in the pack.
pub fn is_pack_meal(item: &str) -> bool {
    pack_rank(item).is_some_and(|r| r < 2) && !gives_raw_mood_penalty(item)
}

/// The effects vanilla gives for eating `item` (a suspicious stew's come from its stack).
pub fn effects(item: &str) -> &'static [FoodEffect] {
    const GOLDEN: &[FoodEffect] = &[effect("minecraft:regeneration", 100, 1, 1.0), effect("minecraft:absorption", 2400, 0, 1.0)];
    const ENCHANTED: &[FoodEffect] = &[
        effect("minecraft:regeneration", 400, 1, 1.0),
        effect("minecraft:absorption", 2400, 3, 1.0),
        effect("minecraft:resistance", 6000, 0, 1.0),
        effect("minecraft:fire_resistance", 6000, 0, 1.0),
    ];
    const PUFFER: &[FoodEffect] = &[effect("minecraft:poison", 1200, 1, 1.0), effect("minecraft:hunger", 300, 2, 1.0), effect("minecraft:nausea", 300, 0, 1.0)];
    match item {
        "minecraft:golden_apple" => GOLDEN,
        "minecraft:enchanted_golden_apple" => ENCHANTED,
        "minecraft:pufferfish" => PUFFER,
        "minecraft:rotten_flesh" => const { &[effect("minecraft:hunger", 600, 0, 0.8)] },
        "minecraft:chicken" => const { &[effect("minecraft:hunger", 600, 0, 0.3)] },
        "minecraft:spider_eye" => const { &[effect("minecraft:poison", 100, 0, 1.0)] },
        "minecraft:poisonous_potato" => const { &[effect("minecraft:poison", 100, 0, 0.6)] },
        _ => &[],
    }
}

/// Whether player food rebalance is active under `rules`.
pub fn player_rebalance_active(rules: &Rules) -> bool {
    rules.food_rebalance && rules.food_rebalance_affects_player
}

/// Computes the adjusted `(food_level, saturation)` for a player right after vanilla's
/// `finish_consuming` has applied `def`'s vanilla values.
///
/// - When `before` is `Some((before_food, before_sat))` (captured at use start), computes directly
///   from the pre-eat state so clamping at 20 during vanilla's eat does not lose accuracy.
/// - When `before` is `None`, subtracts the `(vanilla - rebalanced)` delta from `after`.
/// - Returns `None` when player rebalance is disabled or `item` is not in [`FOODS`].
pub fn adjust_player_eat(
    item: &str,
    before: Option<(i32, f32)>,
    after: (i32, f32),
    rebalance: bool,
    affects_player: bool,
) -> Option<(i32, f32)> {
    if !rebalance || !affects_player {
        return None;
    }
    let f = def(item)?;
    let (new_food, new_sat) = match before {
        Some((bf, bs)) => {
            let nf = (bf + f.player_nutrition()).clamp(0, 20);
            let ns = (bs + f.saturation).clamp(0.0, nf as f32);
            (nf, ns)
        }
        None => {
            let food_delta = (f.vanilla_nutrition.round() as i32) - f.player_nutrition();
            let sat_delta = f.vanilla_saturation - f.saturation;
            let nf = (after.0 - food_delta).clamp(0, 20);
            let ns = (after.1 - sat_delta).clamp(0.0, nf as f32);
            (nf, ns)
        }
    };
    Some((new_food, new_sat))
}

/// Client tooltip lines for a food item when player rebalance is active.
pub fn tooltip_lines(item: &str, rebalance: bool, affects_player: bool) -> Vec<Line> {
    if !rebalance || !affects_player {
        return Vec::new();
    }
    let Some(f) = def(item) else {
        return Vec::new();
    };
    let mut out = vec![line!(
        "tooltip.foundry_settlements.food_rebalance",
        "Food: %s | Saturation: %s",
        format!("{:.1}", f.nutrition),
        format!("{:.1}", f.saturation)
    )];
    if f.raw && !f.raw_safe {
        out.push(line!(
            "tooltip.foundry_settlements.food_raw_penalty",
            "Raw food (mood penalty for colonists)"
        ));
    }
    out
}
