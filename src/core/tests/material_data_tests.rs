//! #235: a material that exists only as data changes beauty, fire, work and armour.

use super::*;
use crate::core::fire_materials;
use crate::core::materials::MaterialData;
use crate::core::sculpture::{Placed, Quality, Size, Studio};
use std::sync::Arc;

/// A row no code knows: three times the beauty plus ten, half flammable, three times the work.
pub(super) fn mythril(items: &[&str], blocks: &[&str]) -> Arc<MaterialData> {
    let row = serde_json::json!({
        "beauty_factor": 3.0, "beauty_offset": 10.0, "max_hp_factor": 2.0, "flammability": 0.5,
        "work_to_make_factor": 3.0, "market_value": 50.0, "mass": 0.001,
        "armor_sharp": 1.0, "armor_blunt": 0.5, "armor_heat": 0.5,
        "melee_sharp_damage": 1.0, "melee_blunt_damage": 1.0, "melee_cooldown": 1.0,
        "items": items, "blocks": blocks,
    })
    .to_string();
    let (data, problems) = MaterialData::load([("test_pack", "mythril", row.as_str())]);
    assert!(problems.is_empty(), "{problems:?}");
    Arc::new(data)
}

const BLOCK: &str = "test_pack:mythril_block";

/// A roofed 5 by 5 stone hut on `floor`.
fn hut(m: &mut Mock, floor: &str) {
    let block = |id: &str| BlockView::Block {
        id: id.into(),
        mature: false,
    };
    for x in -1..=5 {
        for z in -1..=5 {
            m.blocks.insert([x, 63, z], block(floor));
            m.blocks.insert([x, 67, z], block("minecraft:stone"));
            if x == -1 || x == 5 || z == -1 || z == 5 {
                for y in 64..67 {
                    m.blocks.insert([x, y, z], block("minecraft:stone"));
                }
            }
        }
    }
}

fn room_beauty(space: &dyn rooms::Space) -> f32 {
    let found = rooms::scan(space, ([-1, 64, -1], [5, 67, 5]), rooms::Hint::default(), 1).unwrap();
    assert_eq!(found.rooms.len(), 1);
    found.rooms[0].stats.beauty
}

#[test]
fn a_data_only_material_block_makes_a_room_and_the_outdoors_nicer() {
    let mut m = Mock::default();
    hut(&mut m, BLOCK);
    let camp = Camp::new(7, "Test", CENTER);
    let room_before = room_beauty(&rooms::Of(&m));
    let outside = [20, 64, 20];
    for x in 16..=24 {
        for z in 16..=24 {
            m.blocks.insert(
                [x, 63, z],
                BlockView::Block {
                    id: BLOCK.into(),
                    mature: false,
                },
            );
        }
    }
    let open_before = room_mood::perceived_beauty(&camp.rt.rooms, &m, outside);
    m.material_rows = mythril(&[], &[BLOCK]);
    assert!(room_beauty(&rooms::Of(&m)) > room_before);
    assert!(room_mood::perceived_beauty(&camp.rt.rooms, &m, outside) > open_before);
}

#[test]
fn a_recorded_sculpture_keeps_its_material_beauty_in_a_room() {
    let mut m = Mock::default();
    hut(&mut m, "minecraft:stone");
    let at = [2, 64, 2];
    m.blocks.insert(
        at,
        BlockView::Block {
            id: "foundry_settlements:sculpture_small".into(),
            mature: false,
        },
    );
    let data = mythril(&[], &[]);
    let mut carved = sculpture_materials::resolve("jade").unwrap();
    carved.material_key = Some("test_pack:mythril".into());
    let beauty = carved.beauty(Size::Small, Quality::Normal, &data);
    assert_eq!(beauty, 160);
    let plain = Studio::default();
    let mut art = Studio::default();
    art.placed.push(Placed {
        pos: at,
        size: Size::Small,
        material: carved.category,
        material_id: None,
        quality: Quality::Normal,
        beauty,
        sculptor: "t".into(),
        made: 0,
        subject: None,
    });
    assert!(
        room_beauty(&rooms::WithArt::new(&m, &art)) > room_beauty(&rooms::WithArt::new(&m, &plain))
    );
}

#[test]
fn a_data_only_material_block_burns_by_its_row() {
    let mut m = Mock::default();
    let at = [3, 64, 3];
    m.blocks.insert(
        at,
        BlockView::Block {
            id: BLOCK.into(),
            mature: false,
        },
    );
    let camp = Camp::new(7, "Test", CENTER);
    assert_eq!(camp.flam_at(&m, at), 0.0);
    m.material_rows = mythril(&[], &[BLOCK]);
    assert!(camp.flam_at(&m, at) > 0.0);
    assert_eq!(
        fire_materials::built(BLOCK, &m.material_rows),
        Some(Some(fire_materials::Material {
            flam: 0.5,
            hp: 180.0
        }))
    );
    assert_eq!(
        fire_materials::built("minecraft:stone", &m.material_rows),
        None
    );
}

#[test]
fn recipe_work_weighs_each_ingredient_by_its_count() {
    let data = mythril(&["test_pack:mythril_ingot"], &[]);
    let inputs = [
        ("test_pack:mythril_ingot".to_owned(), 2),
        ("minecraft:stick".to_owned(), 1),
    ];
    assert_eq!(data.work_ticks(&inputs, 30), 70);
    assert_eq!(data.work_ticks(&inputs[1..], 30), 30);
}

#[test]
fn a_data_only_material_rates_armour() {
    let mut registry = armour_data::ArmourRegistry::shipped();
    let item = "test_pack:mythril_helmet";
    registry
        .insert_json(
            item,
            r#"{"material":"test_pack:mythril","base":0.9,"coverage":["head"]}"#,
        )
        .unwrap();
    assert_eq!(registry.get(item), None);
    let rating = registry.get_with(item, &mythril(&[], &[])).unwrap().rating;
    assert_eq!((rating.sharp, rating.blunt), (0.9, 0.45));
}

#[test]
fn plasteel_armour_beats_diamond_and_loses_to_netherite() {
    let registry = armour_data::ArmourRegistry::shipped();
    let [diamond, plasteel, netherite] = [
        "minecraft:diamond_chestplate",
        "foundry_settlements:plasteel_chestplate",
        "minecraft:netherite_chestplate",
    ];
    let picks: [fn(garments::ArmourRating) -> f32; 3] = [|r| r.sharp, |r| r.blunt, |r| r.heat];
    for pick in picks {
        let of = |item: &str| pick(registry.get(item).unwrap().rating);
        assert!(of(diamond) < of(plasteel) && of(plasteel) < of(netherite));
    }
    assert!(registry.rank(diamond) < registry.rank(plasteel));
    assert!(registry.rank(plasteel) < registry.rank(netherite));
}
