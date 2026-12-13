use crate::core::animals::AnimalData;
use crate::core::camp::Camp;
use crate::core::damage::{Cause, Settings};
use crate::core::mobs::enderman::*;
use crate::core::rules::Rules;

#[test]
fn claim_keeps_protected_and_unrepairable_blocks() {
    let pickup = |protected, repairable| blocks_pickup("minecraft:enderman", true, false, true, protected, repairable);
    assert!(pickup(true, true));
    assert!(pickup(false, false));
    assert!(!pickup(false, true));
    assert!(!blocks_pickup("minecraft:enderman", false, false, true, true, false));
    assert!(!takes("minecraft:enderman", true, true, false));
    assert!(!takes("minecraft:zombie", true, false, true));
}

#[test]
fn protected_blocks() {
    for id in ["minecraft:red_bed", "minecraft:oak_door", "foundry_settlements:town_hall", "foundry_settlements:hut_miner"] {
        assert!(is_protected_block(id, false), "{id}");
    }
    assert!(is_protected_block("minecraft:chest", true));
    assert!(!is_protected_block("minecraft:dirt", false));
    assert!(is_repairable("minecraft:dirt", &[]));
    assert!(!is_repairable("minecraft:poppy", &[]));
}

#[test]
fn theft_caps_and_exclusions() {
    assert_eq!(theft_amount(32), 8);
    assert_eq!(theft_amount(3), 3);
    assert!(may_steal_item("minecraft:bread", false));
    assert!(!may_steal_item("minecraft:iron_pickaxe", true));
    assert!(!may_steal_item("foundry_settlements:gear", false));
    assert!(!may_steal_item("minecraft:air", false));
}

#[test]
fn theft_roll_follows_percent() {
    let hits = |percent| (0..1000u64).filter(|&n| theft_roll(7, n, percent)).count();
    assert_eq!(hits(0), 0);
    assert_eq!(hits(100), 1000);
    assert!((50..150).contains(&hits(10)));
}

#[test]
fn taken_terrain_is_recorded_as_colony_land() {
    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    let pos = [3, 63, 3];
    assert!(camp.record_taken(pos, "minecraft:grass_block".into(), Vec::new(), 100));
    let ghost = camp.damage.get(pos).expect("ghost");
    assert_eq!((ghost.cause, ghost.building), (Cause::Mob, TERRAIN_KEY));
    assert_eq!(ghost.item.as_deref(), Some("minecraft:dirt"));
    assert!(camp.repair_building(TERRAIN_KEY));
    let order = camp.orders.last().unwrap();
    assert_eq!((order.blueprint.name.as_str(), order.origin, order.part_pos(0)), (TERRAIN, pos, pos));
    camp.orders.last_mut().unwrap().done = true;
    assert!(camp.standing_orders().is_empty());
}

#[test]
fn ground_blocks_are_repaired_with_what_a_colonist_can_get() {
    let cases = [
        ("grass_block", "dirt"), ("mycelium", "dirt"), ("podzol", "dirt"),
        ("crimson_nylium", "netherrack"), ("warped_nylium", "netherrack"), ("sand", "sand"),
    ];
    for (block, item) in cases {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        assert!(camp.record_taken([3, 63, 3], format!("minecraft:{block}"), Vec::new(), 0));
        assert_eq!(camp.damage.get([3, 63, 3]).unwrap().item, Some(format!("minecraft:{item}")), "{block}");
    }
}

#[test]
fn repair_off_keeps_blocks_in_place() {
    for rules in [Rules { repair_ghosts: false, ..Rules::default() }, Rules { repair_ghost_cap: 0, ..Rules::default() }] {
        let recording = Settings::of(&rules).records();
        assert!(!recording);
        assert!(blocks_pickup("minecraft:enderman", true, false, true, false, recording && is_repairable("minecraft:dirt", &[])));
    }
    assert!(Settings::of(&Rules::default()).records());
}
