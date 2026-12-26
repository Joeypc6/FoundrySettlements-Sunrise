//! FIRE-F1: what burns (FIRE.md section 2). `flam` is the colony sim's flammability factor (it scales growth,
//! ignition chance and catching), `hp` the block's fuel. Values without a mark are Foundry's choice;
//! [wiki] was read on the colony-sim wiki on 2026-12-07.
//!
//! Pure: block tags and vanilla fire odds are handed in.

use super::{Pos, World, short};

/// What a burning block is made of, as the fire sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub flam: f32,
    pub hp: f32,
}

const fn m(flam: f32, hp: f32) -> Option<Material> {
    Some(Material { flam, hp })
}

pub const HAY: Option<Material> = m(1.5, 60.0);
pub const WOOL: Option<Material> = m(1.7, 45.0); // flam [wiki]
pub const CARPET: Option<Material> = m(1.5, 20.0);
pub const BED: Option<Material> = m(1.2, 60.0); // flam [wiki cloth]
pub const PLANKS: Option<Material> = m(1.0, 90.0); // flam [wiki/game wood]
pub const LOG: Option<Material> = m(0.7, 180.0);
pub const FITTING: Option<Material> = m(1.0, 50.0);
pub const FURNITURE: Option<Material> = m(1.0, 60.0);
pub const CONTAINER: Option<Material> = m(0.8, 90.0);
pub const LEAVES: Option<Material> = m(1.2, 15.0);
pub const PLANT: Option<Material> = m(1.0, 6.0);
pub const COAL: Option<Material> = m(0.6, 300.0);
/// Not in the spec's table: vanilla's odds put TNT with the fastest burners, and lighting it primes it.
pub const TNT: Option<Material> = m(1.5, 40.0);
const NEVER: Option<Material> = None;

pub const TNT_ID: &str = "minecraft:tnt";

/// The classes a data pack may name with `#foundry_settlements:fire/<class>`.
const CLASSES: [(&str, Option<Material>); 12] = [
    ("hay", HAY),
    ("wool", WOOL),
    ("carpet", CARPET),
    ("bed", BED),
    ("planks", PLANKS),
    ("log", LOG),
    ("fitting", FITTING),
    ("furniture", FURNITURE),
    ("container", CONTAINER),
    ("leaves", LEAVES),
    ("plant", PLANT),
    ("coal", COAL),
];

/// Foundry's own blocks: `None` when the block has no decided class (a test fails on that), else the
/// class (`Some(None)`: never burns). Sculptures burn by their material ([`sculpture`]); here they are
/// the stone default.
pub fn foundry(path: &str) -> Option<Option<Material>> {
    Some(match path {
        "shingles" => m(1.0, 60.0),
        "timber_frame" => m(0.8, 120.0),
        "chair" | "dining_table" | "chess_table" | "billiards_table" | "poker_table" | "game_of_ur_board" | "horseshoe_pin" | "sculptors_table" | "food_trough" | "prisoner_cot" | "butcher_table" | "feed_trough" => FURNITURE,
        "animal_bed" | "medium_animal_bed" | "large_animal_bed" | "sleeping_spot" | "single_bed" | "hospital_bed" | "bedroll" | "double_bed_left" | "double_bed_right" | "double_bedroll_left" | "double_bedroll_right" | "royal_bed_left" | "royal_bed_right" => BED,
        "stone_single_bed" | "stone_double_bed_left" | "stone_double_bed_right" | "stone_royal_bed_left" | "stone_royal_bed_right" | "metal_single_bed" | "metal_double_bed_left" | "metal_double_bed_right" | "metal_royal_bed_left" | "metal_royal_bed_right" => BED,
        "feeding_spot" | "animal_sleeping_spot" => HAY,
        "wedding_spot" => CARPET,
        "rice" | "corn" | "strawberry" | "soybean" | "healing_herb" | "brimleaf" | "calming_herb" => PLANT,
        "hive" => m(1.0, 90.0),
        "corpse" => m(0.7, 40.0), // flam [wiki pawn]
        p if p.starts_with("placed_part_") => m(0.7, 40.0),
        "ice_box" => m(0.3, 90.0),
        p if p.starts_with("sculpture_") => NEVER,
        // A burnt hut block would delete the colony's building.
        p if p.starts_with("hut_") => NEVER,
        "town_hall" | "fireplace" | "fabrication_bench" | "grave" | "named_grave" | "hoopstone_ring" | "blood" | "vomit" | "filth" | "sterile_tile" | "silver_tile" | "boss_remains" | "burnt_cable" | "rf_converter" | "infrastructure_cable" | "building_terminal"
        | "steam_turbine_lv" | "combustion_generator_lv" | "combustion_generator_mv" | "solar_panel_ulv"
        | "electric_light" | "electric_freezer" | "electric_furnace" | "electric_workshop" | "radio_telegraph" | "hydroponic_basin" | "sun_lamp" | "rich_loam" | "trade_beacon" | "launch_tube"
        | "structural_keel" | "aether_reactor" | "helm_console" | "sky_thruster" | "stasis_berth" | "victory_plaque" => NEVER,
        // PWR1: metal cables, wires and transformers are non-combustible.
        p if p.starts_with("tin_cable_")
            || p.starts_with("tin_wire_")
            || p.starts_with("copper_cable_")
            || p.starts_with("copper_wire_")
            || p.starts_with("gold_cable_")
            || p.starts_with("gold_wire_")
            || p.starts_with("transformer_")
            || p.starts_with("battery_buffer_") =>
        {
            NEVER
        }
        // LIGHT2: metal/glass lamps and raid alarm lights do not burn.
        "colored_lamp" | "raid_alarm_light" => NEVER,
        // DEF (#851)
        "timber_barricade" | "wood_spike_trap" => FURNITURE,
        "sandbag_barricade" | "siege_mortar" | "sentry_turret" | "longshot_turret" | "heavy_autocannon" | "quench_popper" => NEVER,
        p if p.ends_with("_spike_trap") || p.ends_with("_mine_trap") => NEVER,
        // The events' own fluids.
        "flood_water" | "event_lava" => NEVER,
        // Metal and jade walls, floors, fences and furniture; a data pack's material row decides first ([`built`]).
        p if ["steel_", "plasteel_", "uranium_", "jade_", "gold_", "silver_"]
            .iter()
            .any(|m| matches!(p.strip_prefix(m), Some("wall" | "floor" | "fence" | "chair" | "dining_table"))) =>
        {
            NEVER
        }
        p if super::ores::is_ore_path(p) => NEVER,
        // FILTH-FL1: the world reads the filth block as `filth_<kind>`; only a fuel puddle burns.
        "filth_fuel" => m(2.0, 30.0),
        p if p.starts_with("filth_") => NEVER,
        _ => return None,
    })
}

/// A sculpture burns by what it was carved from: wood 1.0, cloth 1.2, else not at all. HP as furniture.
pub fn sculpture(material: super::sculpture::Material) -> Option<Material> {
    match material {
        super::sculpture::Material::Wood => FURNITURE,
        super::sculpture::Material::Stone | super::sculpture::Material::Metal => NEVER,
    }
}

pub fn sculpture_with_data(material: &super::sculpture_materials::SculptureMaterial, data: &super::materials::MaterialData) -> Option<Material> {
    match material.properties(data) {
        Some(row) if row.flammability > 0.0 => m(row.flammability, 60.0 * row.max_hp_factor),
        Some(_) => None,
        None => sculpture(material.category),
    }
}

/// A block built from a material burns by that material's flammability; `None` for every other block.
pub fn built(id: &str, data: &super::materials::MaterialData) -> Option<Option<Material>> {
    let row = data.of_block(id)?;
    Some(if row.flammability > 0.0 { m(row.flammability, 90.0 * row.max_hp_factor) } else { NEVER })
}

/// Vanilla's odds as a class (`(ignite, burn)`), for blocks the table doesn't know.
pub fn by_odds(odds: Option<(i32, i32)>) -> Option<Material> {
    match odds {
        None | Some((0, 0)) => NEVER,
        Some((_, burn)) if burn >= 60 => m(1.5, 40.0),
        Some((_, burn)) if burn >= 20 => m(1.0, 90.0),
        Some(_) => m(0.7, 180.0),
    }
}

/// The class of the block `id` (a crop `mature` at its last age): `foundry_settlements` override tags
/// first, then the table by id and vanilla tag, then vanilla's odds. `tag` says whether the block is in
/// a block tag. Water is the caller's business ([`at`]).
pub fn of(id: &str, mature: bool, tag: &dyn Fn(&str) -> bool, odds: &dyn Fn() -> Option<(i32, i32)>) -> Option<Material> {
    if tag("foundry_settlements:fireproof") {
        return NEVER;
    }
    if let Some((_, class)) = CLASSES.iter().find(|(name, _)| tag(&format!("foundry_settlements:fire/{name}"))) {
        return *class;
    }
    if is_safe_heat_or_light(id) || is_intentional_fire_base(id) {
        return NEVER;
    }
    if let Some(path) = id.strip_prefix("foundry_settlements:") {
        if let Some(class) = foundry(path) {
            return class;
        }
    }
    let t = |name: &str| tag(&format!("minecraft:{name}"));
    let path = short(id);
    let vanilla = id.starts_with("minecraft:");
    // Nether woods first: they are planks, doors and gates too.
    if t("non_flammable_wood") {
        return NEVER;
    }
    if vanilla && matches!(path, "hay_block" | "dried_kelp_block" | "bamboo_mosaic" | "bamboo_mosaic_slab" | "bamboo_mosaic_stairs") {
        HAY
    } else if t("wool") {
        WOOL
    } else if t("wool_carpets") || t("banners") {
        CARPET
    } else if t("beds") {
        BED
    } else if t("planks") || t("wooden_slabs") || t("wooden_stairs") || t("wooden_fences") || t("fence_gates") {
        PLANKS
    } else if t("logs_that_burn") {
        LOG
    } else if t("wooden_doors") || t("wooden_trapdoors") || t("all_signs") || (vanilla && matches!(path, "ladder" | "scaffolding")) {
        FITTING
    } else if vanilla && matches!(path, "crafting_table" | "bookshelf" | "lectern" | "loom" | "composter" | "cartography_table" | "fletching_table") {
        FURNITURE
    } else if vanilla && matches!(path, "chest" | "trapped_chest" | "barrel" | "beehive" | "bee_nest") {
        CONTAINER
    } else if t("leaves") || (vanilla && path == "vine") {
        LEAVES
    } else if t("flowers") || (vanilla && matches!(path, "short_grass" | "tall_grass" | "fern" | "large_fern")) || (vanilla && mature && matches!(path, "wheat" | "carrots" | "potatoes" | "beetroots")) {
        PLANT
    } else if path == "coal_block" || path.ends_with("charcoal_block") {
        COAL
    } else if id == TNT_ID {
        TNT
    } else {
        by_odds(odds())
    }
}

/// The six face neighbours.
pub const FACES: [[i32; 3]; 6] = [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];

pub fn offset(p: Pos, d: [i32; 3]) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

/// Whether the block at `p` is water, or holds some, or touches water on a face.
pub fn wet_through(w: &dyn World, p: Pos) -> bool {
    w.is_water(p) || FACES.iter().any(|&d| w.is_water(offset(p, d)))
}

pub fn is_fire(id: &str) -> bool {
    id == "minecraft:fire" || id == "minecraft:soul_fire"
}

/// Intentional heat, cooking or lighting blocks that are never unwanted fires or fuel.
pub fn is_safe_heat_or_light(id: &str) -> bool {
    let path = short(id);
    matches!(
        path,
        "campfire"
            | "soul_campfire"
            | "furnace"
            | "blast_furnace"
            | "smoker"
            | "fireplace"
            | "candle"
            | "candle_cake"
            | "torch"
            | "lantern"
            | "lava"
            | "lava_cauldron"
    ) || path.ends_with("_campfire")
        || path.ends_with("_furnace")
        || path.ends_with("_candle")
        || path.ends_with("_candle_cake")
        || path.ends_with("_torch")
        || path.ends_with("_lantern")
}

/// Blocks on which vanilla fire or soul fire burns on purpose.
pub fn is_intentional_fire_base(id: &str) -> bool {
    matches!(short(id), "netherrack" | "magma_block" | "soul_sand" | "soul_soil")
}

/// The material of the block standing at `p`; `None` when it can't burn (or isn't loaded). `special`
/// answers for blocks whose class the id doesn't tell (sculptures, fireproofed buildings).
pub fn at(w: &dyn World, p: Pos, special: &dyn Fn(Pos, &str) -> Option<Option<Material>>) -> Option<Material> {
    let view = w.block(p);
    if view == super::BlockView::Unloaded {
        return None;
    }
    // FIRE-F2: the filth block's id doesn't tell its kind; the block view does (`filth_fuel`).
    let id = match &view {
        super::BlockView::Block { id, .. } if short(id).starts_with("filth_") => id.clone(),
        _ => w.block_id(p)?,
    };
    if is_fire(&id) || wet_through(w, p) {
        return None;
    }
    if w.block_in_tag(p, "foundry_settlements:fireproof") {
        return None;
    }
    if let Some(class) = special(p, &id) {
        return class;
    }
    let mature = matches!(view, super::BlockView::Block { mature: true, .. });
    of(&id, mature, &|tag| w.block_in_tag(p, tag), &|| w.fire_odds(p))
}

// ------------------------------------------------------------------------------------- stored items

/// Item tags a data pack may use: `#foundry_settlements:fire/<name>` and the factor.
const ITEM_TAGS: [(&str, f32); 4] = [("tinder", 1.5), ("cloth", 1.2), ("wood", 1.0), ("organic", 0.7)];

/// Items that are any food (vanilla), beside what [`super::nutrition`] knows.
const FOODS: [&str; 24] = [
    "potato", "beef", "porkchop", "chicken", "mutton", "cod", "salmon", "rabbit", "tropical_fish", "pufferfish", "beetroot", "melon_slice",
    "pumpkin_pie", "cookie", "cake", "sweet_berries", "glow_berries", "golden_apple", "golden_carrot", "rotten_flesh", "spider_eye", "honey_bottle", "rabbit_stew", "suspicious_stew",
];

/// The colony sim's flammability of a stored item (FIRE.md section 2.1); 0 survives a fire. Unknown items are 0.
pub fn item_flam(id: &str, tag: &dyn Fn(&str) -> bool) -> f32 {
    if id == super::animals::volatile_oil::VOLATILE_OIL { return 2.0; }
    if let Some((_, f)) = ITEM_TAGS.iter().find(|(name, _)| tag(&format!("foundry_settlements:fire/{name}"))) {
        return *f;
    }
    let path = short(id);
    let nether = path.starts_with("crimson_") || path.starts_with("warped_");
    if nether || path.starts_with("netherite_") {
        return 0.0;
    }
    if let Some(own) = id.strip_prefix("foundry_settlements:") {
        return foundry_item(own);
    }
    if matches!(path, "hay_block" | "wheat" | "dried_kelp" | "dried_kelp_block") || path.ends_with("_seeds") {
        1.5
    } else if path.ends_with("_wool") || path.ends_with("_carpet") || path.ends_with("_banner") {
        1.2
    } else if path == "leather" || path.starts_with("leather_") || matches!(path, "coal" | "charcoal" | "coal_block") || is_wooden(path) {
        1.0
    } else if super::nutrition(id).is_some() || FOODS.contains(&path) || path == "bread" || path.starts_with("cooked_") {
        0.7
    } else {
        0.0
    }
}

fn foundry_item(path: &str) -> f32 {
    match path {
        "peg_leg" | "wooden_hand" | "chair" | "dining_table" | "chess_table" | "billiards_table" | "poker_table" | "game_of_ur_board" | "horseshoe_pin" | "sculptors_table" | "food_trough" | "shingles" | "timber_frame" | "butcher_table" | "animal_bed" | "medium_animal_bed" | "large_animal_bed" | "feed_trough" => 1.0,
        "feeding_spot" | "animal_sleeping_spot" => 1.5,
        "wedding_spot" => 1.2,
        "hive" => 1.0,
        "hive_jelly" => 0.7,
        p if p.starts_with("cloth_") => 1.2,
        p if p.starts_with("leather_") => 1.0,
        // Natural parts and bodies; bionics and prosthetics are metal.
        p if p.starts_with("part_") || p.ends_with("_body") => 0.7,
        _ => 0.0,
    }
}

/// Wood and paper things by vanilla naming.
fn is_wooden(path: &str) -> bool {
    const WOODS: [&str; 10] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo"];
    const PARTS: [&str; 14] = ["_planks", "_log", "_wood", "_slab", "_stairs", "_fence", "_fence_gate", "_door", "_trapdoor", "_sign", "_boat", "_raft", "_button", "_pressure_plate"];
    if path.starts_with("wooden_") || path.ends_with("_bed") || path.ends_with("_boat") || path.ends_with("_raft") {
        return true;
    }
    if matches!(path, "stick" | "bowl" | "paper" | "book" | "writable_book" | "written_book" | "enchanted_book" | "bookshelf" | "chest" | "barrel" | "ladder" | "scaffolding" | "crafting_table" | "lectern" | "loom" | "composter" | "bamboo") {
        return true;
    }
    let stem = path.strip_prefix("stripped_").unwrap_or(path);
    WOODS.iter().any(|w| stem.strip_prefix(w).is_some_and(|rest| PARTS.iter().any(|p| rest.starts_with(p) || rest.ends_with(p))))
}

#[cfg(test)]
#[path = "tests/fire_materials_tests.rs"]
mod tests;
