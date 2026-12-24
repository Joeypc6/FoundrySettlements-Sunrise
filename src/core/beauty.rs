//! Beauty and cleanliness (MINECOLONIES-PLAN.md, row RM3), after the colony sim's Beauty page.
//!
//! A cell's beauty is the sum of what stands on it; what a colonist (or a room) perceives is the
//! average over the cells it sees, within [`RADIUS`] blocks. A colonist's "beauty around me" need
//! follows that average and gives a mood thought outside the neutral band ([`mood_for_beauty`]).
//!
//! Pure data and maths: no world access. `rooms.rs` (RM1) feeds it block ids per cell; camp mood
//! (camp.rs, where the camp-wide art bonus is added) switches over to it with RM2:
//! `c.mood = ... + beauty` there becomes `+ beauty::mood_for_need(c.beauty_need)`.

use super::filth::Kind;
use super::materials::MaterialData;
use serde::{Deserialize, Serialize};

/// Cells within this many blocks are perceived (the colony sim: 8, 241 cells).
pub const RADIUS: i32 = 8;
/// Cells in the colony sim's radius-8 disc.
pub const PERCEIVED_CELLS: usize = 241;

/// Craft quality of furniture and art.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Quality {
    Awful,
    Poor,
    #[default]
    Normal,
    Good,
    Excellent,
    Masterwork,
    Legendary,
}

impl Quality {
    /// Multiplier on positive beauty (good x2 and legendary x8 are the colony sim's cited values).
    pub fn multiplier(self) -> f32 {
        match self {
            Quality::Awful => 0.5,
            Quality::Poor => 0.75,
            Quality::Normal => 1.0,
            Quality::Good => 2.0,
            Quality::Excellent => 3.0,
            Quality::Masterwork => 5.0,
            Quality::Legendary => 8.0,
        }
    }
}

/// Base beauty by id. Exact ids first; the suffix and prefix rules below catch families.
const EXACT: &[(&str, f32)] = &[
    // Plants.
    ("minecraft:dandelion", 3.0),
    ("minecraft:poppy", 3.0),
    ("minecraft:blue_orchid", 4.0),
    ("minecraft:allium", 4.0),
    ("minecraft:azure_bluet", 3.0),
    ("minecraft:oxeye_daisy", 3.0),
    ("minecraft:cornflower", 3.0),
    ("minecraft:lily_of_the_valley", 4.0),
    ("minecraft:wither_rose", -2.0),
    ("minecraft:torchflower", 5.0),
    ("minecraft:pink_petals", 3.0),
    ("minecraft:sunflower", 5.0),
    ("minecraft:lilac", 5.0),
    ("minecraft:rose_bush", 5.0),
    ("minecraft:peony", 5.0),
    ("minecraft:flowering_azalea", 5.0),
    ("minecraft:azalea", 3.0),
    ("minecraft:flower_pot", 4.0),
    ("minecraft:decorated_pot", 6.0),
    ("minecraft:moss_block", 1.0),
    ("minecraft:moss_carpet", 1.0),
    ("minecraft:lantern", 2.0),
    ("minecraft:candle", 2.0),
    ("minecraft:bookshelf", 3.0),
    ("minecraft:chiseled_bookshelf", 3.0),
    ("minecraft:painting", 8.0),
    ("minecraft:item_frame", 2.0),
    ("minecraft:glow_item_frame", 3.0),
    ("minecraft:enchanting_table", 8.0),
    ("minecraft:jukebox", 3.0),
    ("minecraft:bell", 3.0),
    ("minecraft:beacon", 10.0),
    ("minecraft:gold_block", 6.0),
    ("minecraft:emerald_block", 8.0),
    ("minecraft:diamond_block", 12.0),
    ("minecraft:amethyst_block", 4.0),
    ("minecraft:amethyst_cluster", 5.0),
    ("minecraft:polished_andesite", 2.0),
    ("minecraft:polished_granite", 2.0),
    ("minecraft:polished_diorite", 2.0),
    ("minecraft:smooth_stone", 2.0),
    ("minecraft:quartz_block", 3.0),
    ("minecraft:smooth_quartz", 3.0),
    ("minecraft:chiseled_quartz_block", 4.0),
    ("minecraft:bed", 1.0),
    // Foundry furniture and art.
    ("foundry_settlements:chair", 2.0),
    // Silver has no material row: twice the wooden piece, plus six.
    ("foundry_settlements:silver_chair", 10.0),
    ("foundry_settlements:silver_dining_table", 6.0),
    ("foundry_settlements:billiards_table", 4.0),
    ("foundry_settlements:chess_table", 4.0),
    ("foundry_settlements:poker_table", 3.0),
    ("foundry_settlements:game_of_ur_board", 3.0),
    ("foundry_settlements:hoopstone_ring", 1.0),
    ("foundry_settlements:horseshoe_pin", 1.0),
    ("foundry_settlements:food_trough", -1.0),
    ("foundry_settlements:prisoner_cot", -1.0),
    ("foundry_settlements:royal_bed_left", 3.0),
    ("foundry_settlements:royal_bed_right", 3.0),
    ("foundry_settlements:stone_royal_bed_left", 3.0),
    ("foundry_settlements:stone_royal_bed_right", 3.0),
    ("foundry_settlements:metal_royal_bed_left", 3.0),
    ("foundry_settlements:metal_royal_bed_right", 3.0),
    ("foundry_settlements:sculpture_small", 50.0),
    ("foundry_settlements:sculpture_large", 100.0),
    ("foundry_settlements:sculpture_grand", 400.0),
    ("foundry_settlements:boss_remains", 20.0),
    // Filth and litter (negative; no quality multiplier).
    ("minecraft:dirt", -1.0),
    ("minecraft:coarse_dirt", -2.0),
    ("minecraft:cobweb", -4.0),
    ("minecraft:snow", -2.0),
    ("minecraft:rooted_dirt", -2.0),
    ("minecraft:mud", -3.0),
    ("minecraft:gravel", -1.0),
    ("minecraft:cauldron", -1.0),
    ("minecraft:dead_bush", -3.0),
    ("minecraft:sculk", -4.0),
    ("minecraft:fire", -4.0),
    ("foundry_settlements:corpse", -50.0),
    ("foundry_settlements:trash", -10.0),
    ("foundry_settlements:rubble", -8.0),
    // TS4: a rotten placed body part (the engine reads the block as this pseudo id).
    ("foundry_settlements:placed_part_rotten", -10.0),
];

fn dye_free(id: &str) -> &str {
    // "minecraft:red_carpet" -> "carpet", "minecraft:white_wool" -> "wool".
    const COLOURS: [&str; 16] = [
        "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown",
        "green", "red", "black",
    ];
    let name = id.rsplit(':').next().unwrap_or(id);
    for c in COLOURS {
        if let Some(rest) = name.strip_prefix(c).and_then(|r| r.strip_prefix('_')) {
            return rest;
        }
    }
    name
}

/// Beauty of one block or item by id, before quality. Neutral ids are 0.
pub fn base_beauty(id: &str) -> f32 {
    // FILTH-FL1: the indoor value, once per cell whatever the thickness.
    if let Some(kind) = Kind::of_block(id) {
        return kind.def().beauty;
    }
    if let Some(&(_, b)) = EXACT.iter().find(|(k, _)| *k == id) {
        return b;
    }
    // A material's chair starts from the wooden one; its row scales it ([`beauty_with`]).
    if id.starts_with("foundry_settlements:") && id.ends_with("_chair") {
        return 2.0;
    }
    let short = dye_free(id);
    match short {
        "carpet" => return 2.0,
        "wool" | "bed" => return 1.0,
        "stained_glass" | "stained_glass_pane" => return 2.0,
        "glazed_terracotta" => return 3.0,
        "banner" | "wall_banner" => return 3.0,
        "candle" => return 2.0,
        "concrete_powder" => return -1.0,
        _ => {}
    }
    let name = id.rsplit(':').next().unwrap_or(id);
    if name.ends_with("_sapling") || name.ends_with("_tulip") || name.starts_with("potted_") {
        return 3.0;
    }
    if name.ends_with("_leaves") || name == "short_grass" || name == "grass" || name == "fern" {
        return 1.0;
    }
    if name.starts_with("polished_") || name.ends_with("_bookshelf") {
        return 2.0;
    }
    if name.ends_with("_head") || name.ends_with("_skull") {
        return -3.0;
    }
    if name.ends_with("_rubble") {
        return -8.0;
    }
    0.0
}

/// Beauty of `id` at an optional craft quality. Quality multiplies only positive beauty: a crooked
/// bad thing is not prettier for being well made.
pub fn beauty_of(id: &str, quality: Option<Quality>) -> f32 {
    let b = base_beauty(id);
    if b > 0.0 { rounded(b * quality.unwrap_or_default().multiplier()) } else { b }
}

/// As [`beauty_of`]; a block built from a material takes that material's factor and offset.
pub fn beauty_with(id: &str, quality: Option<Quality>, materials: &MaterialData) -> f32 {
    let Some(m) = materials.of_block(id) else { return beauty_of(id, quality) };
    let b = base_beauty(id) * m.beauty_factor + m.beauty_offset;
    if b > 0.0 { rounded(b * quality.unwrap_or_default().multiplier()) } else { b }
}

/// The colony sim rounds beauty above 100 to a multiple of 5.
fn rounded(v: f32) -> f32 {
    if v > 100.0 { (v / 5.0).floor() * 5.0 } else { v }
}

/// What a viewer perceives: the average beauty of the cells it sees. An empty view is neutral.
pub fn area_beauty<'a>(cells: impl Iterator<Item = &'a str>) -> f32 {
    average(cells.map(|id| beauty_of(id, None)))
}

/// As [`area_beauty`] for cells whose things carry a quality.
pub fn area_beauty_q<'a>(cells: impl Iterator<Item = (&'a str, Option<Quality>)>) -> f32 {
    average(cells.map(|(id, q)| beauty_of(id, q)))
}

/// A cell holding several things sums them (the colony sim); average over the cells given as lists.
pub fn area_beauty_stacked<'a, I, J>(cells: I) -> f32
where
    I: Iterator<Item = J>,
    J: Iterator<Item = (&'a str, Option<Quality>)>,
{
    average(cells.map(|c| c.map(|(id, q)| beauty_of(id, q)).sum::<f32>()))
}

fn average(values: impl Iterator<Item = f32>) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0u32);
    for v in values {
        sum += v;
        n += 1;
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

// --- the colonist's "beauty around me" need -------------------------------------------------------

/// Need bands, the colony sim's table: (minimum beauty, need % at the band's floor, mood).
const BANDS: [(f32, f32, i32); 7] = [
    (6.0, 100.0, 15),
    (4.5, 85.0, 10),
    (2.5, 65.0, 5),
    (-0.5, 35.0, 0),
    (-3.5, 15.0, -5),
    (-3.9, 0.0, -10),
    (f32::NEG_INFINITY, 0.0, -15),
];

/// The need level (0..=100) a perceived beauty pulls towards.
pub fn need_target(beauty: f32) -> f32 {
    if beauty >= 6.0 {
        return 100.0;
    }
    // Piecewise linear between band floors (beauty, need).
    const PTS: [(f32, f32); 6] = [(-4.0, 0.0), (-3.9, 0.0), (-3.5, 15.0), (-0.5, 35.0), (2.5, 65.0), (4.5, 85.0)];
    if beauty <= PTS[0].0 {
        return 0.0;
    }
    for w in PTS.windows(2) {
        let ((b0, n0), (b1, n1)) = (w[0], w[1]);
        if beauty <= b1 {
            return n0 + (n1 - n0) * (beauty - b0) / (b1 - b0);
        }
    }
    let (b0, n0) = PTS[5];
    n0 + (100.0 - n0) * (beauty - b0) / (6.0 - b0)
}

/// The colony sim's mood thought for a perceived beauty (+15 .. -15).
pub fn mood_for_beauty(beauty: f32) -> i32 {
    BANDS.iter().find(|(min, _, _)| beauty >= *min).map_or(-15, |b| b.2)
}

/// Neutral band of the need: 35..65 gives no thought.
pub const NEUTRAL: (f32, f32) = (35.0, 65.0);

/// Mood thought for a need level 0..=100 (the colonist's stored meter).
pub fn mood_for_need(need: f32) -> i32 {
    match need {
        n if n >= 100.0 => 15,
        n if n >= 85.0 => 10,
        n if n >= 65.0 => 5,
        n if n >= 35.0 => 0,
        n if n >= 15.0 => -5,
        n if n > 0.0 => -10,
        _ => -15,
    }
}

/// Per-tick gain and loss of the meter: it rises faster than it falls (a day: +120 / -60).
pub const RISE_PER_TICK: f32 = 120.0 / 24000.0;
pub const FALL_PER_TICK: f32 = 60.0 / 24000.0;

/// Move the meter `ticks` towards the target for what the colonist sees. Only while awake; asleep it
/// holds.
pub fn tick_need(need: f32, perceived: f32, ticks: u32, awake: bool) -> f32 {
    if !awake {
        return need;
    }
    let target = need_target(perceived);
    if target > need {
        (need + RISE_PER_TICK * ticks as f32).min(target)
    } else {
        (need - FALL_PER_TICK * ticks as f32).max(target)
    }
}

/// English label of the thought (lang keys come with the wiring).
pub fn thought_label(mood: i32) -> &'static str {
    match mood {
        m if m >= 15 => "Sublime environment",
        m if m >= 10 => "Beautiful environment",
        m if m >= 5 => "Pretty environment",
        0 => "",
        m if m > -10 => "Unsightly environment",
        m if m > -15 => "Ugly environment",
        _ => "Hideous environment",
    }
}

// --- cleanliness -----------------------------------------------------------------------------------

/// What kinds of filth there are and how dirty each makes a cell (the colony sim's "cleanliness" stat;
/// negative, per piece).
pub fn cleanliness_of(id: &str) -> f32 {
    // FILTH-FL1: the colony sim's values.
    if let Some(kind) = Kind::of_block(id) {
        return kind.def().clean;
    }
    let name = id.rsplit(':').next().unwrap_or(id);
    match name {
        "corpse" => -3.0,
        "trash" => -1.0,
        "rubble" => -0.75,
        // FILTH-FL3: a cobweb is filth.
        "cobweb" => -5.0,
        "mud" | "snow" => -0.4,
        "dirt" | "coarse_dirt" | "rooted_dirt" => -0.25,
        "sculk" => -1.0,
        "placed_part_rotten" => super::part_spoil::ROTTEN_CLEANLINESS,
        _ => 0.0,
    }
}

/// Cleanliness of the floor block under a tile (the colony sim's surface table, mapped to blocks). Moved
/// here from `rooms.rs` unchanged (RM3-wiring); the dirt on top of a floor is [`cleanliness_of`].
pub fn floor_cleanliness(id: &str) -> f32 {
    let s = id.rsplit(':').next().unwrap_or(id);
    if s == "sterile_tile" {
        0.6
    } else if matches!(s, "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mycelium" | "grass_block" | "farmland" | "dirt_path" | "sand" | "red_sand" | "gravel" | "moss_block") {
        -1.0
    } else if s == "mud" {
        -2.0
    } else if s.contains("quartz") || s.contains("smooth") || is_metal_floor(s) {
        0.2
    } else {
        0.0
    }
}

/// Iron, gold and copper floors (not their ores or raw blocks).
pub(crate) fn is_metal_floor(s: &str) -> bool {
    matches!(s, "iron_block" | "gold_block") || (s.contains("copper") && !s.ends_with("_ore") && !s.starts_with("raw_"))
}

/// FILTH-FL3: beauty seen outside every room: filth is far less ugly under the sky.
pub fn outdoor_beauty_of(id: &str) -> f32 {
    Kind::of_block(id).map_or_else(|| beauty_of(id, None), |k| k.def().beauty_out)
}

/// The registered decal blocks: the filth block, and the two of older saves (never placed again).
pub const FILTH_BLOCKS: [&str; 3] = [super::filth::OLD_BLOOD, super::filth::OLD_VOMIT, super::filth::BLOCK];

/// Whether `id` is filth on the floor: one of the [`FILTH_BLOCKS`] or a `filth_<kind>` pseudo id.
pub fn is_filth_block(id: &str) -> bool {
    Kind::of_block(id).is_some()
}

/// What RM4's decor request can ask for, as (id, beauty, material cost to rank "most cheaply").
const FIXES: [(&str, f32, f32); 6] = [
    ("minecraft:white_carpet", 2.0, 2.0),
    ("minecraft:flower_pot", 4.0, 3.0),
    ("minecraft:oak_sapling", 3.0, 3.0),
    ("minecraft:painting", 8.0, 9.0),
    ("minecraft:lantern", 2.0, 8.0),
    ("foundry_settlements:sculpture_small", 50.0, 4.0),
];

fn fix_matches(candidate: &str, stock_id: &str) -> bool {
    match candidate {
        "minecraft:white_carpet" => stock_id.ends_with("_carpet") && !stock_id.contains("moss"),
        "minecraft:oak_sapling" => stock_id.ends_with("_sapling"),
        "minecraft:lantern" => stock_id.ends_with("lantern"),
        c => c == stock_id,
    }
}

/// The decor item with the best beauty per material cost among those the stock holds enough of to lift
/// `current` to `want`; `None` when nothing in stock can (RM4's decor-request generator).
pub fn cheapest_fix(current: f32, want: f32, stock: &crate::core::Counts) -> Option<(&'static str, f32)> {
    let need = want - current;
    if need <= 0.0 {
        return None;
    }
    FIXES
        .iter()
        .filter(|(id, b, _)| {
            let held: u32 = stock.iter().filter(|(k, _)| fix_matches(id, k)).map(|(_, n)| *n).sum();
            held > 0 && *b * held as f32 >= need
        })
        .max_by(|a, b| (a.1 / a.2).total_cmp(&(b.1 / b.2)))
        .map(|(id, b, _)| (*id, *b))
}

/// Room cleanliness: the average over its cells, 0 clean, more negative dirtier.
pub fn area_cleanliness<'a>(cells: impl Iterator<Item = &'a str>) -> f32 {
    average(cells.map(cleanliness_of))
}

/// Dirt the cleaning work removes from a cell: all of it (it is what the Tidy job clears).
pub fn is_filth(id: &str) -> bool {
    cleanliness_of(id) < 0.0
}

/// The colony sim's room cleanliness labels (wiki "Cleanliness").
pub fn cleanliness_label(c: f32) -> &'static str {
    match c {
        c if c >= 0.4 => "Sterile",
        c if c >= -0.05 => "Clean",
        c if c >= -0.4 => "Slightly dirty",
        c if c >= -1.1 => "Dirty",
        _ => "Very dirty",
    }
}

/// How much a clean (or dirty) room shifts a room's impressiveness input, as the colony sim's cleanliness
/// factor: +0.15 spotless .. -0.5 filthy of the room's other stats (for RM1's formula).
pub fn cleanliness_factor(c: f32) -> f32 {
    (1.0 + c * 0.5).clamp(0.5, 1.0)
}

#[cfg(test)]
#[path = "beauty_tests.rs"]
mod tests;
