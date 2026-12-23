use super::*;
use crate::core::body::Kind;
use crate::core::damage_types::ArmourCategory;
use crate::core::garments::{Garment, GarmentKind, Material, Quality};

#[test]
fn shipped_covers_every_vanilla_armour_piece() {
    let reg = ArmourRegistry::shipped();
    let vanilla = [
        ("minecraft:leather_helmet", Coverage::HEAD),
        ("minecraft:leather_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:leather_leggings", Coverage::LEGS),
        ("minecraft:leather_boots", Coverage::FEET),
        ("minecraft:copper_helmet", Coverage::HEAD),
        ("minecraft:copper_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:copper_leggings", Coverage::LEGS),
        ("minecraft:copper_boots", Coverage::FEET),
        ("minecraft:golden_helmet", Coverage::HEAD),
        ("minecraft:golden_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:golden_leggings", Coverage::LEGS),
        ("minecraft:golden_boots", Coverage::FEET),
        ("minecraft:chainmail_helmet", Coverage::HEAD),
        ("minecraft:chainmail_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:chainmail_leggings", Coverage::LEGS),
        ("minecraft:chainmail_boots", Coverage::FEET),
        ("minecraft:turtle_helmet", Coverage::HEAD),
        ("minecraft:iron_helmet", Coverage::HEAD),
        ("minecraft:iron_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:iron_leggings", Coverage::LEGS),
        ("minecraft:iron_boots", Coverage::FEET),
        ("minecraft:diamond_helmet", Coverage::HEAD),
        ("minecraft:diamond_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:diamond_leggings", Coverage::LEGS),
        ("minecraft:diamond_boots", Coverage::FEET),
        ("minecraft:netherite_helmet", Coverage::HEAD),
        ("minecraft:netherite_chestplate", Coverage::TORSO.or(Coverage::ARMS)),
        ("minecraft:netherite_leggings", Coverage::LEGS),
        ("minecraft:netherite_boots", Coverage::FEET),
    ];
    for (id, expected_cov) in vanilla {
        let entry = reg.get(id).unwrap_or_else(|| panic!("missing vanilla armour {id}"));
        assert_eq!(entry.coverage, expected_cov, "{id}");
        assert!(entry.rating.sharp > 0.0 && entry.rating.blunt > 0.0 && entry.rating.heat > 0.0, "{id}");
    }
    let leather = reg.get("minecraft:leather_chestplate").unwrap().rating;
    let iron = reg.get("minecraft:iron_chestplate").unwrap().rating;
    let diamond = reg.get("minecraft:diamond_chestplate").unwrap().rating;
    let netherite = reg.get("minecraft:netherite_chestplate").unwrap().rating;
    assert!(leather.sharp < iron.sharp && iron.sharp < diamond.sharp && diamond.sharp < netherite.sharp);
    assert!(diamond.heat < netherite.heat);
}

#[test]
fn shipped_covers_every_foundry_garment_uniform_and_pirate_piece() {
    let reg = ArmourRegistry::shipped();
    for material in Material::ALL {
        for kind in GarmentKind::ALL {
            let id = kind.item_id(material);
            let entry = reg.get(&id).unwrap_or_else(|| panic!("missing garment {id}"));
            assert_eq!(entry.coverage, kind.coverage(), "{id}");
            let normal = Garment::new(1, kind, material, Quality::Normal).armour();
            assert!((entry.rating.sharp - normal.sharp).abs() < 1e-5, "{id} sharp");
            assert!((entry.rating.blunt - normal.blunt).abs() < 1e-5, "{id} blunt");
            assert!((entry.rating.heat - normal.heat).abs() < 1e-5, "{id} heat");
        }
    }
    for (id, expected_cov) in [
        ("foundry_settlements:prisoner_tunic", Coverage::TORSO.or(Coverage::ARMS)),
        ("foundry_settlements:prisoner_trousers", Coverage::LEGS),
        ("foundry_settlements:pirate_hat", Coverage::HEAD),
        ("foundry_settlements:pirate_top", Coverage::TORSO.or(Coverage::ARMS)),
        ("foundry_settlements:pirate_leggins", Coverage::LEGS),
        ("foundry_settlements:pirate_boots", Coverage::FEET),
        ("foundry_settlements:pirate_cap", Coverage::HEAD),
        ("foundry_settlements:pirate_chest", Coverage::TORSO.or(Coverage::ARMS)),
        ("foundry_settlements:pirate_legs", Coverage::LEGS),
        ("foundry_settlements:pirate_shoes", Coverage::FEET),
    ] {
        let entry = reg.get(id).unwrap_or_else(|| panic!("missing foundry piece {id}"));
        assert_eq!(entry.coverage, expected_cov, "{id}");
    }
    assert_eq!(reg.len(), 29 + 24 + 2 + 8 + 16);
}

#[test]
fn garment_quality_scales_armour_ratings_and_respects_cap() {
    let awful = Garment::new(1, GarmentKind::Duster, Material::Leather, Quality::Awful).armour();
    let normal = Garment::new(2, GarmentKind::Duster, Material::Leather, Quality::Normal).armour();
    let legendary = Garment::new(3, GarmentKind::Duster, Material::Leather, Quality::Legendary).armour();
    assert!(awful.sharp < normal.sharp && normal.sharp < legendary.sharp);
    assert!((legendary.sharp - normal.sharp * 2.0).abs() < 1e-5);
    assert_eq!(normal.for_category(ArmourCategory::Sharp), normal.sharp);
    assert_eq!(normal.for_category(ArmourCategory::Blunt), normal.blunt);
    assert_eq!(normal.for_category(ArmourCategory::Heat), normal.heat);
    assert_eq!(ArmourRating { sharp: 1.5, blunt: 1.5, heat: 1.5 }.scaled(2.0).sharp, MAX_ARMOUR_RATING);
}

#[test]
fn coverage_maps_body_parts_and_excludes_hands() {
    assert!(Coverage::HEAD.covers_body_part(Kind::Head));
    assert!(Coverage::HEAD.covers_body_part(Kind::Eye));
    assert!(Coverage::TORSO.covers_body_part(Kind::Torso));
    assert!(Coverage::TORSO.covers_body_part(Kind::Heart));
    assert!(Coverage::ARMS.covers_body_part(Kind::Arm));
    assert!(Coverage::LEGS.covers_body_part(Kind::Leg));
    assert!(Coverage::FEET.covers_body_part(Kind::Foot));
    assert!(Coverage::FEET.covers_body_part(Kind::Toe));
    let full = Coverage::HEAD.or(Coverage::TORSO).or(Coverage::ARMS).or(Coverage::LEGS).or(Coverage::FEET);
    assert!(!full.covers_body_part(Kind::Hand));
    assert!(!full.covers_body_part(Kind::Finger));
}

#[test]
fn modded_armour_estimates_from_points_and_datapack_entry_wins() {
    let mut reg = ArmourRegistry::shipped();
    let (est_iron_chest, estimated) = reg.resolve("modpack:steel_chestplate", 6.0, 0.0, Some(Slot::Chest)).unwrap();
    assert!(estimated);
    assert_eq!(est_iron_chest.coverage, Coverage::TORSO.or(Coverage::ARMS));
    let (est_diamond_chest, _) = reg.resolve("modpack:mythril_chestplate", 8.0, 2.0, Some(Slot::Chest)).unwrap();
    assert!(est_diamond_chest.rating.sharp > est_iron_chest.rating.sharp);
    assert!(est_diamond_chest.rating.blunt > est_iron_chest.rating.blunt);
    assert!(est_diamond_chest.rating.heat > est_iron_chest.rating.heat);
    assert!(reg.resolve("modpack:plain_ring", 0.0, 0.0, Some(Slot::Chest)).is_none());
    assert!(reg.resolve("modpack:sword", 6.0, 0.0, Some(Slot::MainHand)).is_none());

    reg.insert_json(
        "modpack:steel_chestplate",
        r#"{"sharp":1.25,"blunt":0.70,"heat":0.40,"coverage":["torso","arms"]}"#,
    )
    .unwrap();
    let (overridden, is_est) = reg.resolve("modpack:steel_chestplate", 6.0, 0.0, Some(Slot::Chest)).unwrap();
    assert!(!is_est);
    assert_eq!(overridden.rating.sharp, 1.25);
    assert_eq!(overridden.rating.blunt, 0.70);
    assert_eq!(overridden.rating.heat, 0.40);

    reg.insert_json(
        "minecraft:iron_helmet",
        r#"{"sharp":0.95,"blunt":0.50,"heat":0.30,"coverage":["head"]}"#,
    )
    .unwrap();
    assert_eq!(reg.get("minecraft:iron_helmet").unwrap().rating.sharp, 0.95);
}

#[test]
fn invalid_armour_rows_are_rejected_without_clobbering_existing_entries() {
    let mut reg = ArmourRegistry::shipped();
    let before = reg.get("minecraft:iron_helmet").unwrap();
    for bad in [
        r#"{"sharp":-0.1,"blunt":0.2,"heat":0.2,"coverage":["head"]}"#,
        r#"{"sharp":2.5,"blunt":0.2,"heat":0.2,"coverage":["head"]}"#,
        r#"{"sharp":0.5,"blunt":0.2,"heat":0.2,"coverage":[]}"#,
        r#"{"sharp":0.5,"blunt":0.2,"heat":0.2,"coverage":["wings"]}"#,
        r#"{"sharp":0.5,"blunt":0.2,"heat":0.2,"coverage":["head"],"extra":1}"#,
    ] {
        assert!(reg.insert_json("minecraft:iron_helmet", bad).is_err(), "{bad}");
    }
    assert!(reg.insert_json("no_namespace", r#"{"sharp":0.5,"blunt":0.2,"heat":0.2,"coverage":["head"]}"#).is_err());
    assert_eq!(reg.get("minecraft:iron_helmet").unwrap(), before);
}

#[test]
fn fallback_log_once_suppresses_duplicates_until_cleared() {
    let mut log = FallbackLogOnce::default();
    assert!(log.should_log("modpack:plate"));
    assert!(!log.should_log("modpack:plate"));
    assert!(log.should_log("modpack:helm"));
    log.clear();
    assert!(log.should_log("modpack:plate"));
}
