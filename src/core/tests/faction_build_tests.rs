use super::*;
use crate::core::claims::Claim;
use crate::core::colony_build::{Footprint, footprint};

/// A 3x3x3 piece standing on the mock's dirt.
fn cells(from_y: i32) -> Vec<Pos> {
    (500..503)
        .flat_map(|x| (from_y..from_y + 3).flat_map(move |y| (500..503).map(move |z| [x, y, z])))
        .collect()
}

fn put(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(
        p,
        BlockView::Block {
            id: id.to_owned(),
            mature: false,
        },
    );
}

#[test]
fn quest_places_and_faction_sites_keep_off_each_other() {
    use crate::core::quest_sites::{Elsewhere, Places, SPACING, crowds};
    let place = [[0, 64, 0]];
    assert!(crowds(&place, [38, 0], 10) && crowds(&place, [0, -38], 10));
    assert!(!crowds(&place, [39, 0], 10));

    let sites = Elsewhere::of(&[Places::faction_sites(vec![[2_000, 64, 2_000]])], 1);
    assert_eq!(sites.counted, 0, "not one of the server's quest places");
    let mut camp = Camp::new(1, "Home", [500, 64, 500]);
    camp.rt.quests.elsewhere = sites;
    assert!(!crate::core::quest_sites::free(&camp, [2_000 + SPACING - 1, 64, 2_000], None));
    assert!(crate::core::quest_sites::free(&camp, [2_000 + SPACING, 64, 2_000], None));
}

#[test]
fn a_faction_piece_covers_wild_ground_and_trees() {
    let mut m = Mock::default();
    m.raid.on = true; // the mock reads block states only then
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Clear);
    for y in 64..67 {
        put(&mut m, [501, y, 501], "minecraft:oak_log");
    }
    put(&mut m, [501, 67, 501], "minecraft:oak_leaves");
    put(&mut m, [500, 64, 500], "minecraft:poppy");
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Clear);
}

#[test]
fn a_players_blocks_that_look_natural_are_not_covered() {
    for block in [
        "terracotta", "orange_terracotta", "cyan_terracotta", "ice", "packed_ice", "blue_ice", "oak_sapling", "pumpkin",
        "melon", "sugar_cane", "cactus", "bamboo", "sandstone", "red_sand", "netherrack",
    ] {
        for biome in [None, Some("minecraft:plains")] {
            let mut m = Mock { biome, ..Mock::default() };
            put(&mut m, [501, 64, 501], &format!("minecraft:{block}"));
            assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Taken, "{block} in {biome:?}");
        }
    }
}

#[test]
fn terracotta_and_ice_count_as_land_only_in_their_own_biomes() {
    for (block, biome, expected) in [
        ("orange_terracotta", "minecraft:badlands", Footprint::Clear),
        ("ice", "minecraft:snowy_plains", Footprint::Clear),
        ("sandstone", "minecraft:desert", Footprint::Clear),
        ("ice", "minecraft:badlands", Footprint::Taken),
        ("orange_terracotta", "minecraft:snowy_plains", Footprint::Taken),
        ("cyan_terracotta", "minecraft:badlands", Footprint::Taken),
        ("sweet_berry_bush", "minecraft:taiga", Footprint::Clear),
        ("pale_moss_block", "minecraft:pale_garden", Footprint::Clear),
        ("sweet_berry_bush", "minecraft:plains", Footprint::Taken),
    ] {
        let mut m = Mock { biome: Some(biome), ..Mock::default() };
        put(&mut m, [501, 64, 501], &format!("minecraft:{block}"));
        assert_eq!(footprint(&m, &[], &cells(64)), expected, "{block} in {biome}");
    }
}

#[test]
fn leaves_a_player_placed_are_not_covered_and_make_no_tree() {
    let mut m = Mock::default();
    m.raid.on = true;
    put(&mut m, [501, 64, 501], "minecraft:oak_leaves");
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Clear);
    m.props.insert(([501, 64, 501], "persistent".to_owned()), "true".to_owned());
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Taken);
    put(&mut m, [501, 64, 501], "minecraft:oak_log");
    put(&mut m, [501, 65, 501], "minecraft:oak_leaves");
    m.props.insert(([501, 65, 501], "persistent".to_owned()), "true".to_owned());
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Taken, "a log under placed leaves is someone's");
}

#[test]
fn a_faction_piece_is_never_put_over_a_build_or_a_claim() {
    let mut m = Mock::default();
    put(&mut m, [501, 64, 501], "minecraft:oak_planks");
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Taken);
    assert_eq!(
        footprint(&m, &[], &cells(66)),
        Footprint::Taken,
        "nor on a roof"
    );
    let mut m = Mock::default();
    put(&mut m, [501, 64, 501], "minecraft:oak_log");
    assert_eq!(
        footprint(&m, &[], &cells(64)),
        Footprint::Taken,
        "a log without leaves is someone's"
    );
    let camp = Camp::new(1, "Home", [500, 64, 500]);
    assert_eq!(
        footprint(&Mock::default(), &[Claim::of(&camp)], &cells(64)),
        Footprint::Taken
    );
}
