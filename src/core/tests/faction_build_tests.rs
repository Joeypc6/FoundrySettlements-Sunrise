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
fn a_faction_piece_covers_wild_ground_and_trees() {
    let mut m = Mock::default();
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Clear);
    for y in 64..67 {
        put(&mut m, [501, y, 501], "minecraft:oak_log");
    }
    put(&mut m, [501, 67, 501], "minecraft:oak_leaves");
    put(&mut m, [500, 64, 500], "minecraft:poppy");
    assert_eq!(footprint(&m, &[], &cells(64)), Footprint::Clear);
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
