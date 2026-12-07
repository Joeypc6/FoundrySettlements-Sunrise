//! FILTH-FL6: sterile tiles research node, crafting research gate, cleanliness effect, recipe and assets.

use crate::core::beauty::{self, cleanliness_label, floor_cleanliness};
use crate::core::camp::Camp;
use crate::core::fire_materials;
use crate::core::permissions::Rank;
use crate::core::research_tree as rt;
use crate::core::rooms::pasted_bounds;
use crate::core::surgery;
use crate::core::{BlockView, Pos};
use crate::engine::state::{QUEUE_TEST_LOCK, with_state};
use crate::{STERILE_TILE, STERILE_TILES_RESEARCH, gate_sterile_tile_craft, sterile_tile_craft_allowed};

#[test]
fn sterile_tiles_research_node_matches_spec() {
    let t = rt::tree();
    let node = t.node(STERILE_TILES_RESEARCH).expect("foundry/sterile_tiles exists");
    assert_eq!(rt::find("sterile_tiles").map(|n| n.id.as_str()), Some(STERILE_TILES_RESEARCH));
    assert_eq!(node.name, "Sterile Tiles");
    assert_eq!(node.branch, "foundry");
    assert_eq!(node.parent.as_deref(), Some("foundry/medicine"));
    assert_eq!(node.research_reqs, vec!["foundry/masonry".to_owned()]);
    assert_eq!(node.icon, STERILE_TILE);
    assert_eq!(node.costs.len(), 1);
    assert_eq!(node.costs[0].item.as_deref(), Some("minecraft:quartz"));
    assert_eq!(node.costs[0].count, 32);

    let mut camp = Camp::new(1, "Med", [0, 64, 0]);
    assert!(rt::blocked(&camp, node).is_some(), "blocked without medicine and masonry");
    camp.research.grant("foundry/medicine");
    assert!(rt::blocked(&camp, node).is_some(), "still blocked without masonry");
    camp.research.grant("foundry/masonry");
    assert!(rt::blocked(&camp, node).is_none(), "unblocked once both prerequisites are done");
}

#[test]
fn sterile_tile_craft_gate_checks_membership_research_and_held_state() {
    let _q = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let owner_has = 0x1001;
    let officer_has = 0x1002;
    let friend_has = 0x1003;
    let neutral_outsider = 0x2001;
    let hostile_outsider = 0x2002;
    let member_without = 0x3001;

    let mut camp_with = Camp::new(owner_has, "Hospital", [0, 64, 0]);
    camp_with.permissions.set_rank(officer_has, Rank::Officer);
    camp_with.permissions.set_rank(friend_has, Rank::Friend);
    camp_with.permissions.set_rank(hostile_outsider, Rank::Hostile);
    camp_with.research.grant(STERILE_TILES_RESEARCH);

    let camp_without = Camp::new(member_without, "Outpost", [200, 64, 0]);

    let prev = with_state(|s| std::mem::replace(&mut s.camps, vec![camp_with, camp_without]));

    assert!(sterile_tile_craft_allowed(owner_has), "owner with research may craft");
    assert!(sterile_tile_craft_allowed(officer_has), "officer with research may craft");
    assert!(sterile_tile_craft_allowed(friend_has), "friend with research may craft");
    assert!(!sterile_tile_craft_allowed(member_without), "member without research is refused");
    assert!(!sterile_tile_craft_allowed(neutral_outsider), "outsider is refused");
    assert!(!sterile_tile_craft_allowed(hostile_outsider), "hostile outsider is refused");

    let mut res = Some(STERILE_TILE.to_owned());
    gate_sterile_tile_craft(owner_has, &mut res);
    assert_eq!(res.as_deref(), Some(STERILE_TILE));

    let mut res = Some(STERILE_TILE.to_owned());
    gate_sterile_tile_craft(member_without, &mut res);
    assert_eq!(res, None, "ungated player gets empty result");

    let mut other = Some("minecraft:quartz_bricks".to_owned());
    gate_sterile_tile_craft(neutral_outsider, &mut other);
    assert_eq!(other.as_deref(), Some("minecraft:quartz_bricks"), "non-sterile items pass through");

    with_state(|_| {
        assert!(!sterile_tile_craft_allowed(owner_has), "held state fails closed even for researched member");
        let mut held_res = Some(STERILE_TILE.to_owned());
        gate_sterile_tile_craft(owner_has, &mut held_res);
        assert_eq!(held_res, None);
    });

    with_state(|s| s.camps = prev);
}

#[test]
fn sterile_tile_room_effect_and_fire_material() {
    assert_eq!(floor_cleanliness(STERILE_TILE), 0.6);
    assert_eq!(fire_materials::foundry("sterile_tile"), Some(None));
    assert_eq!(fire_materials::item_flam(STERILE_TILE, &|_| false), 0.0);
    assert!((surgery::infect_room(Some(0.6)) - 0.32).abs() < 1e-4);

    let origin: Pos = [10, 63, 10];
    let mut blocks = std::collections::HashMap::new();
    let mut offsets = Vec::new();
    for x in 0..5 {
        for z in 0..5 {
            for y in 0..4 {
                if x == 0 || x == 4 || z == 0 || z == 4 || y == 0 || y == 3 {
                    offsets.push([x, y, z]);
                    let id = if y == 0 && (1..=3).contains(&x) && (1..=3).contains(&z) { STERILE_TILE } else { "minecraft:stone_bricks" };
                    blocks.insert([origin[0] + x, origin[1] + y, origin[2] + z], BlockView::Block { id: id.into(), mature: false });
                }
            }
        }
    }
    struct Grid(std::collections::HashMap<Pos, BlockView>);
    impl crate::core::rooms::Space for Grid {
        fn block(&self, p: Pos) -> BlockView {
            self.0.get(&p).cloned().unwrap_or(BlockView::Air)
        }
    }
    let bounds = pasted_bounds(&offsets, origin, 0);
    let room_pos = [origin[0] + 1, origin[1] + 1, origin[2] + 1];
    let scan = crate::core::rooms::scan(&Grid(blocks), bounds, crate::core::rooms::Hint { hospital: true, prison: false }, 0).expect("scan succeeds");
    let room = scan.rooms.iter().find(|r| r.contains(room_pos)).expect("sterile tiled room scanned");
    assert!((room.stats.cleanliness - 0.6).abs() < 1e-4, "cleanliness {}", room.stats.cleanliness);
    assert_eq!(cleanliness_label(room.stats.cleanliness), "Sterile");
    assert!(!beauty::is_filth_block(STERILE_TILE));
}

#[test]
fn sterile_tile_recipe_and_assets_are_complete_and_unique() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap() };

    let recipe = read("data/foundry_settlements/recipe/sterile_tile.json");
    assert_eq!(recipe["type"], "minecraft:crafting_shaped");
    let pattern: Vec<&str> = recipe["pattern"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(pattern, vec![" Q ", "QCQ", " Q "]);
    assert_eq!(recipe["key"]["Q"], "minecraft:quartz_block");
    assert_eq!(recipe["key"]["C"], "minecraft:clay_ball");
    assert_eq!(recipe["result"]["id"], STERILE_TILE);
    assert_eq!(recipe["result"]["count"], 8);

    // Distinct from every vanilla quartz crafting recipe (2x2 quartz bricks/block, 1x2 pillar/chiseled, 3x1 slab, stairs).
    assert_eq!(pattern.len(), 3);
    assert!(recipe["key"].as_object().unwrap().len() == 2 && recipe["key"].get("C").is_some());

    let block = read("data/foundry_settlements/sunrise/block/sterile_tile.json");
    assert_eq!(block["template"], "minecraft:stone");
    assert_eq!(block["properties"]["sounds"], "minecraft:stone");

    let bs = read("assets/foundry_settlements/blockstates/sterile_tile.json");
    assert_eq!(bs["variants"][""]["model"], "foundry_settlements:block/sterile_tile");
    let model = read("assets/foundry_settlements/models/block/sterile_tile.json");
    assert_eq!(model["textures"]["all"], "foundry_settlements:block/sterile_tile");
    let item = read("assets/foundry_settlements/items/sterile_tile.json");
    assert_eq!(item["model"]["model"], "foundry_settlements:block/sterile_tile");
    let loot = read("data/foundry_settlements/loot_table/blocks/sterile_tile.json");
    assert_eq!(loot["pools"][0]["entries"][0]["name"], STERILE_TILE);
    assert!(root.join("assets/foundry_settlements/textures/block/sterile_tile.png").is_file());

    let en = read("assets/foundry_settlements/lang/en_us.json");
    let de = read("assets/foundry_settlements/lang/de_de.json");
    assert_eq!(en["block.foundry_settlements.sterile_tile"], "Sterile Tile");
    assert_eq!(de["block.foundry_settlements.sterile_tile"], "Sterile Fliese");
}
