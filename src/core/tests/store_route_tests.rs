use super::*;

// NEAR is closer in a straight line but behind a wall; OPEN is farther and a shorter walk.
const NEAR: Pos = [4, 64, 0];
const OPEN: Pos = [-8, 64, 0];
const LOG: &str = "minecraft:oak_log";

fn wall(m: &mut Mock, x: i32) {
    for z in -7..=7 {
        for y in 64..=66 {
            m.blocks.insert(
                [x, y, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
}

fn fixture() -> (Mock, Camp, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.walk_grid = true;
    m.containers.remove(&STOCK);
    for p in [NEAR, OPEN] {
        m.containers.insert(p, Counts::new());
        camp.add_zone(ZoneKind::Stockpile, p, p).unwrap();
    }
    wall(&mut m, 2);
    add(m.cargo.entry(id).or_default(), LOG, 3);
    camp.plan(&m);
    (m, camp, id)
}

fn walk_length(m: &Mock, to: Pos) -> usize {
    let read = crate::core::reach::reader(m);
    let path = pathing::find(&read, [0.5, 64.0, 0.5], to).expect("a way there");
    assert!(path.complete);
    path.nodes.len() - 1
}

#[test]
fn a_shorter_walk_beats_a_closer_store_and_the_worker_goes_on_to_the_next_job() {
    let (mut m, mut camp, id) = fixture();
    let (near, open) = (walk_length(&m, NEAR), walk_length(&m, OPEN));
    assert!(open < near, "walks: open {open}, behind the wall {near}");
    assert_eq!(
        camp.deposit_dest(LOG, CENTER, &[]),
        Some(NEAR),
        "distance alone picks the walled one"
    );
    assert_eq!(camp.deposit_by_route(&m, id, LOG, &[]), Some(OPEN));
    assert!(run(&mut camp, &mut m, 1000, |_, m| m.containers[&OPEN]
        .get(LOG)
        == Some(&3)));
    assert_eq!(total(&m, LOG), 3);
    m.loose.push(Loose {
        handle: 9,
        item: "minecraft:bread".into(),
        count: 6,
        pos: [-6.5, 64.0, 3.5],
    });
    assert!(
        run(&mut camp, &mut m, 2000, |_, m| m.loose.is_empty()),
        "the next haul is taken"
    );
}

#[test]
fn a_full_store_falls_back_without_losing_or_copying_items() {
    let (mut m, mut camp, id) = fixture();
    m.full.push(OPEN);
    assert!(run(&mut camp, &mut m, 1000, |_, m| m.containers[&NEAR]
        .get(LOG)
        == Some(&3)));
    assert_eq!(total(&m, LOG), 3);
    assert_eq!(m.cargo(id).get(LOG).copied().unwrap_or(0), 0);
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn a_walled_off_or_kept_out_store_is_not_chosen() {
    let (mut m, camp, id) = fixture();
    for x in [-12, -4] {
        wall(&mut m, x);
    }
    for x in -12..=-4 {
        for z in [-7, 7] {
            for y in 64..=66 {
                m.blocks.insert(
                    [x, y, z],
                    BlockView::Block {
                        id: "minecraft:stone".into(),
                        mature: false,
                    },
                );
            }
        }
    }
    assert_eq!(camp.deposit_by_route(&m, id, LOG, &[]), Some(NEAR));

    let (mut m, mut camp, id) = fixture();
    m.blocks.insert(
        OPEN,
        BlockView::Block {
            id: "minecraft:chest".into(),
            mature: false,
        },
    );
    camp.colony_chests.toggle_keep_out(OPEN);
    assert_eq!(camp.deposit_by_route(&m, id, LOG, &[]), Some(NEAR));
}
