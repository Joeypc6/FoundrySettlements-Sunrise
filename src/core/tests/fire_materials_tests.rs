//! FIRE-F1 materials: one case per row of FIRE.md section 2, the resolution order and the item table.

use super::*;

#[test]
fn sculpture_material_rows_control_fuel_and_missing_rows_keep_legacy() {
    let jade = include_str!("../../../data/foundry_settlements/foundry_materials/jade.json");
    let burning = jade.replace("\"flammability\":  0", "\"flammability\":  1.5");
    let (data, problems) = super::super::materials::MaterialData::load([
        ("foundry_settlements", "gold", jade),
        ("test", "fuel", burning.as_str()),
    ]);
    assert!(problems.is_empty());
    let mut mat = super::super::sculpture_materials::resolve("gold").unwrap();
    assert_eq!(sculpture_with_data(&mat, &data), None);
    mat.material_key = Some("test:fuel".into());
    assert_eq!(sculpture_with_data(&mat, &data), Some(Material { flam: 1.5, hp: 30.0 }));
    mat.material_key = Some("test:missing".into());
    assert_eq!(sculpture_with_data(&mat, &data), sculpture(mat.category));
    mat.category = super::super::sculpture::Material::Wood;
    assert_eq!(sculpture_with_data(&mat, &data), FURNITURE);
}

/// The vanilla block tags the cases need.
fn tags_of(path: &str) -> &'static [&'static str] {
    match path {
        "white_wool" => &["wool"],
        "red_carpet" => &["wool_carpets"],
        "blue_banner" => &["banners"],
        "red_bed" => &["beds"],
        "oak_planks" => &["planks"],
        "oak_slab" => &["wooden_slabs"],
        "oak_stairs" => &["wooden_stairs"],
        "oak_fence" => &["wooden_fences"],
        "oak_fence_gate" => &["fence_gates"],
        "bamboo_mosaic_slab" => &["wooden_slabs"],
        "crimson_planks" => &["planks", "non_flammable_wood"],
        "warped_fence_gate" => &["fence_gates", "non_flammable_wood"],
        "oak_log" => &["logs_that_burn"],
        "oak_door" => &["wooden_doors"],
        "oak_trapdoor" => &["wooden_trapdoors"],
        "oak_sign" => &["all_signs"],
        "oak_leaves" => &["leaves"],
        "poppy" => &["flowers"],
        _ => &[],
    }
}

fn class(id: &str, mature: bool) -> Option<Material> {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    of(id, mature, &|t| t.strip_prefix("minecraft:").is_some_and(|t| tags_of(path).contains(&t)), &|| None)
}

#[test]
fn every_row_of_the_block_table() {
    let rows: [(&[&str], Option<Material>, f32, f32); 12] = [
        (&["hay_block", "dried_kelp_block", "bamboo_mosaic", "bamboo_mosaic_slab"], HAY, 1.5, 60.0),
        (&["white_wool"], WOOL, 1.7, 45.0),
        (&["red_carpet", "blue_banner"], CARPET, 1.5, 20.0),
        (&["red_bed"], BED, 1.2, 60.0),
        (&["oak_planks", "oak_slab", "oak_stairs", "oak_fence", "oak_fence_gate"], PLANKS, 1.0, 90.0),
        (&["oak_log"], LOG, 0.7, 180.0),
        (&["oak_door", "oak_trapdoor", "oak_sign", "ladder", "scaffolding"], FITTING, 1.0, 50.0),
        (&["crafting_table", "bookshelf", "lectern", "loom", "composter", "cartography_table", "fletching_table"], FURNITURE, 1.0, 60.0),
        (&["chest", "trapped_chest", "barrel", "beehive", "bee_nest"], CONTAINER, 0.8, 90.0),
        (&["oak_leaves", "vine"], LEAVES, 1.2, 15.0),
        (&["poppy", "short_grass", "tall_grass", "fern"], PLANT, 1.0, 6.0),
        (&["coal_block"], COAL, 0.6, 300.0),
    ];
    for (ids, want, flam, hp) in rows {
        assert_eq!(want, Some(Material { flam, hp }));
        for id in ids {
            assert_eq!(class(&format!("minecraft:{id}"), false), want, "{id}");
        }
    }
    assert_eq!(class("somemod:charcoal_block", false), COAL);
    assert_eq!(class("minecraft:wheat", true), PLANT);
    assert_eq!(class("minecraft:wheat", false), None, "a green crop doesn't burn");
    for id in ["stone", "cobblestone", "bricks", "deepslate", "white_concrete", "terracotta", "mud_bricks", "iron_block", "glass", "dirt", "sand", "gravel", "crimson_planks", "warped_fence_gate"] {
        assert_eq!(class(&format!("minecraft:{id}"), false), None, "{id}");
    }
}

#[test]
fn foundry_blocks() {
    let flam_hp = |path: &str| class(&format!("foundry_settlements:{path}"), false).map(|m| (m.flam, m.hp));
    assert_eq!(flam_hp("shingles"), Some((1.0, 60.0)));
    assert_eq!(flam_hp("timber_frame"), Some((0.8, 120.0)));
    for path in ["chair", "dining_table", "chess_table", "billiards_table", "poker_table", "game_of_ur_board", "horseshoe_pin", "sculptors_table", "food_trough", "prisoner_cot"] {
        assert_eq!(flam_hp(path), Some((1.0, 60.0)), "{path}");
    }
    assert_eq!(flam_hp("corpse"), Some((0.7, 40.0)));
    assert_eq!(flam_hp("placed_part_arm"), Some((0.7, 40.0)));
    assert_eq!(flam_hp("ice_box"), Some((0.3, 90.0)));
    assert_eq!(flam_hp("filth_fuel"), Some((2.0, 30.0)));
    for path in ["town_hall", "hut_cook", "fireplace", "fabrication_bench", "grave", "named_grave", "hoopstone_ring", "blood", "vomit", "filth", "filth_ash", "filth_dirt", "filth_blood", "sculpture_small"] {
        assert_eq!(flam_hp(path), None, "{path}");
    }
    use crate::core::sculpture::Material as Carved;
    assert_eq!(sculpture(Carved::Wood), FURNITURE);
    assert_eq!((sculpture(Carved::Stone), sculpture(Carved::Metal)), (None, None));
}

#[test]
fn every_foundry_block_has_a_decided_class() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/blockstates");
    let mut undecided = Vec::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let Some(path) = name.strip_suffix(".json") else { continue };
        seen += 1;
        if foundry(path).is_none() {
            undecided.push(path.to_owned());
        }
    }
    assert!(seen > 60);
    assert!(undecided.is_empty(), "give these blocks a class in fire_materials::foundry: {undecided:?}");
}

#[test]
fn override_tags_beat_the_table_and_unknown_blocks_go_by_vanillas_odds() {
    let tagged = |tag: &'static str| of("minecraft:oak_planks", false, &move |t| t == tag || t == "minecraft:planks", &|| None);
    assert_eq!(tagged("foundry_settlements:fireproof"), None);
    assert_eq!(tagged("foundry_settlements:fire/wool"), WOOL);
    assert_eq!(of("somemod:marble", false, &|t| t == "foundry_settlements:fire/coal", &|| None), COAL);
    let odds = |o: (i32, i32)| of("somemod:thing", false, &|_| false, &move || Some(o)).map(|m| (m.flam, m.hp));
    assert_eq!(odds((0, 0)), None);
    assert_eq!(odds((30, 60)), Some((1.5, 40.0)));
    assert_eq!(odds((5, 20)), Some((1.0, 90.0)));
    assert_eq!(odds((5, 5)), Some((0.7, 180.0)));
    assert_eq!(of("somemod:thing", false, &|_| false, &|| None), None);
}

#[test]
fn stored_items_burn_by_what_they_are() {
    let f = |id: &str| item_flam(id, &|_| false);
    assert_eq!(f("foundry_settlements:volatile_oil"), 2.0);
    for (flam, ids) in [
        (1.5, vec!["minecraft:wheat", "minecraft:wheat_seeds", "minecraft:hay_block", "minecraft:dried_kelp"]),
        (1.2, vec!["minecraft:white_wool", "minecraft:red_carpet", "minecraft:blue_banner", "foundry_settlements:cloth_parka"]),
        (1.0, vec!["minecraft:oak_planks", "minecraft:stripped_spruce_log", "minecraft:stick", "minecraft:bowl", "minecraft:wooden_axe", "minecraft:red_bed", "minecraft:oak_boat", "minecraft:paper", "minecraft:book", "minecraft:leather", "minecraft:leather_boots", "foundry_settlements:leather_cap", "minecraft:coal", "minecraft:charcoal"]),
        (0.7, vec!["minecraft:bread", "minecraft:cooked_beef", "minecraft:potato", "minecraft:apple", "foundry_settlements:part_heart", "foundry_settlements:colonist_body"]),
        (0.0, vec!["minecraft:iron_ingot", "minecraft:stone", "minecraft:diamond", "minecraft:glass", "foundry_settlements:bionic_arm", "minecraft:crimson_planks", "minecraft:warped_door", "minecraft:netherite_ingot", "minecraft:iron_door", "minecraft:stone_slab", "minecraft:tnt"]),
    ] {
        for id in ids {
            assert_eq!(f(id), flam, "{id}");
        }
    }
    assert_eq!(item_flam("somemod:silk", &|t| t == "foundry_settlements:fire/cloth"), 1.2);
}

#[test]
fn safe_heat_light_and_intentional_fire_bases_never_burn() {
    let safe = [
        "minecraft:campfire",
        "minecraft:soul_campfire",
        "minecraft:furnace",
        "minecraft:blast_furnace",
        "minecraft:smoker",
        "ironfurnaces:iron_furnace",
        "foundry_settlements:fireplace",
        "minecraft:candle",
        "minecraft:white_candle",
        "minecraft:candle_cake",
        "minecraft:red_candle_cake",
        "minecraft:torch",
        "minecraft:wall_torch",
        "minecraft:soul_torch",
        "minecraft:redstone_torch",
        "minecraft:lantern",
        "minecraft:soul_lantern",
        "minecraft:lava",
        "minecraft:lava_cauldron",
    ];
    for id in safe {
        assert!(is_safe_heat_or_light(id), "{id}");
        assert_eq!(of(id, false, &|_| false, &|| Some((30, 60))), None, "{id} must never burn");
    }
    for id in ["minecraft:netherrack", "minecraft:magma_block", "minecraft:soul_sand", "minecraft:soul_soil"] {
        assert!(is_intentional_fire_base(id), "{id}");
        assert_eq!(of(id, false, &|_| false, &|| Some((30, 60))), None, "{id} must never burn");
    }
    assert!(!is_safe_heat_or_light("minecraft:oak_planks"));
    assert!(!is_intentional_fire_base("minecraft:oak_planks"));
}
