//! #674: jobs and stores are taken only when a stand spot in reach can be walked to.

use super::*;
use crate::core::pathing::{Cell, Probe};
use crate::core::reach::{self, Verdict};

const START: Vec3 = [0.5, 64.0, 0.5];
const CHEST: Pos = [10, 64, 0];
const WALL: i32 = 6;

fn stone(m: &mut Mock, p: Pos) {
    m.blocks.insert(p, BlockView::Block { id: "minecraft:stone".into(), mature: false });
}

fn world() -> Mock {
    let mut m = Mock::default();
    m.walk_grid = true;
    m
}

/// A closed ring of wall four blocks high around `at`, `WALL` blocks out.
fn walled(m: &mut Mock, at: Pos) {
    for x in -WALL..=WALL {
        for z in -WALL..=WALL {
            if x.abs() == WALL || z.abs() == WALL {
                for y in 64..68 {
                    stone(m, [at[0] + x, y, at[2] + z]);
                }
            }
        }
    }
}

fn verdict_of(m: &Mock, target: Pos) -> Verdict {
    let read = reach::reader(m);
    let mut probe = Probe::new(&read);
    reach::verdict(&mut probe, START, target)
}

#[test]
fn open_ground_is_reachable() {
    assert_eq!(verdict_of(&world(), CHEST), Verdict::Reachable);
}

#[test]
fn a_chest_behind_a_wall_is_unreachable() {
    let mut m = world();
    walled(&mut m, CHEST);
    assert_eq!(verdict_of(&m, CHEST), Verdict::Unreachable("walled off"));
}

#[test]
fn a_target_becomes_reachable_after_a_block_is_removed() {
    let mut m = world();
    walled(&mut m, CHEST);
    assert!(matches!(verdict_of(&m, CHEST), Verdict::Unreachable(_)));
    for y in 64..68 {
        m.blocks.remove(&[CHEST[0] - WALL, y, CHEST[2]]);
    }
    assert_eq!(verdict_of(&m, CHEST), Verdict::Reachable);
}

#[test]
fn a_site_on_a_cliff_needs_a_way_up() {
    let mut m = world();
    for x in 20..=30 {
        for z in -8..=8 {
            for y in 64..76 {
                stone(&mut m, [x, y, z]);
            }
        }
    }
    let site = [25, 75, 0];
    assert_eq!(verdict_of(&m, site), Verdict::Unreachable("walled off"));
    // Steps rise one block each, from the ground up to the top of the cliff.
    for k in 1..=11 {
        for y in 64..64 + k {
            stone(&mut m, [8 + k, y, 1]);
        }
    }
    assert_eq!(verdict_of(&m, site), Verdict::Reachable);
}

#[test]
fn a_target_with_nothing_to_stand_on_in_reach_is_unreachable() {
    let m = world();
    assert!(matches!(verdict_of(&m, [10, 90, 0]), Verdict::Unreachable("nothing to stand on within reach")));
}

fn two_chests() -> (Camp, Mock, Pos, Pos) {
    let mut m = world();
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, START);
    let (shut, open) = (CHEST, [0, 64, 10]);
    walled(&mut m, shut);
    camp.rt.stockpiles = vec![shut, open];
    (camp, m, shut, open)
}

#[test]
fn the_second_chest_is_used_when_the_nearest_cannot_be_reached() {
    let (mut camp, m, shut, open) = two_chests();
    let id = camp.colonists[0].id;
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    camp.rt.acting = Some(id);
    camp.prime_stores(0, &m, m.time, &mut probe);
    assert!(!camp.reachable(shut));
    assert!(camp.reachable(open));
}

#[test]
fn an_unreachable_target_is_told_once_and_forgotten_when_blocks_nearby_change() {
    let (mut camp, m, shut, _) = two_chests();
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    let id = camp.colonists[0].id;
    for now in [m.time, m.time + 1, m.time + 2] {
        assert!(!camp.reach_check(0, &m, now, &mut probe, shut));
    }
    assert_eq!(camp.rt.fails.iter().filter(|f| f.contains("nobody can reach")).count(), 1);
    assert!(camp.rt.reach.blocks(id, shut));
    camp.rt.reach.touch([shut[0] - WALL, 65, shut[2]]);
    assert!(!camp.rt.reach.blocks(id, shut));
    camp.rt.reach.touch([shut[0] + 200, 65, shut[2]]);
}

#[test]
fn a_world_without_cells_checks_nothing() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    assert!(camp.reach_check(0, &m, 5, &mut probe, [3, 64, 3]));
    let _ = Cell::AIR;
}
