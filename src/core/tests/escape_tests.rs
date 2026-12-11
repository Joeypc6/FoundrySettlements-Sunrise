//! AI2: colonists get themselves out of holes, pits and closed rooms, task or not.

use super::*;
use crate::core::escape::{self, Verdict};

const AIRY: BlockView = BlockView::Air;

fn solid(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(
        p,
        BlockView::Block {
            id: id.into(),
            mature: false,
        },
    );
}

/// A one-wide shaft `depth` deep at `x`, `z`; the colonist stands at its bottom.
fn shaft(m: &mut Mock, id: ColonistId, x: i32, z: i32, depth: i32) {
    for y in 64 - depth..64 {
        m.blocks.insert([x, y, z], AIRY);
    }
    m.pos.insert(
        id,
        [
            f64::from(x) + 0.5,
            f64::from(64 - depth),
            f64::from(z) + 0.5,
        ],
    );
}

fn verdict(camp: &Camp, m: &Mock, i: usize) -> Verdict {
    escape::judge(m, m.pos[&camp.colonists[i].id], &[CENTER])
}

fn run_free(camp: &mut Camp, m: &mut Mock, ticks: u64) -> bool {
    run(camp, m, ticks, |c, mm| {
        (0..c.colonists.len()).all(|i| verdict(c, mm, i) == Verdict::Free)
    })
}

#[test]
fn a_one_deep_pit_is_walked_out_of_and_nothing_is_done() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    shaft(&mut m, id, 5, 5, 1);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Free);
    for _ in 0..400 {
        camp.tick(&mut m);
        m.advance();
    }
    assert!(m.broken.is_empty() && m.placed.is_empty());
}

#[test]
fn a_two_deep_pit_gets_a_step_dug_that_is_repaired_afterwards() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    shaft(&mut m, id, 5, 5, 2);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Trapped);
    assert!(
        run_free(&mut camp, &mut m, 600),
        "out: {:?}",
        verdict(&camp, &m, 0)
    );
    assert!(!m.broken.is_empty(), "a step was dug");
    assert!(m.placed.is_empty(), "no one was moved");
    let dug = m.broken.clone();
    m.pos.insert(id, [0.5, 64.0, 0.5]);
    assert!(
        run(&mut camp, &mut m, 1500, |_, mm| dug.iter().all(|p| mm
            .blocks
            .get(p)
            .is_some_and(|b| b.id() == Some("minecraft:dirt")))),
        "the dug blocks are back: {:?} {:?} {:?}",
        dug.iter()
            .map(|p| m.blocks.get(p).cloned())
            .collect::<Vec<_>>(),
        m.pos,
        camp.rt.escape
    );
}

#[test]
fn a_three_deep_pit_gets_stairs_dug_without_moving_anyone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    shaft(&mut m, id, 5, 5, 3);
    assert!(
        run_free(&mut camp, &mut m, 800),
        "{:?}",
        verdict(&camp, &m, 0)
    );
    assert!(m.broken.len() >= 3);
    assert!(m.placed.is_empty());
}

#[test]
fn two_colonists_in_one_pit_are_both_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    shaft(&mut m, a, 5, 5, 3);
    m.pos.insert(b, [5.5, 61.0, 5.5]);
    assert!(run_free(&mut camp, &mut m, 800));
    assert!(m.placed.is_empty());
}

fn room(m: &mut Mock, wall: &str) {
    for x in 4..=6 {
        for z in 4..=6 {
            for y in 64..=66 {
                let inside = (x, z) == (5, 5) && y < 66;
                m.blocks.insert(
                    [x, y, z],
                    if inside {
                        AIRY
                    } else {
                        BlockView::Block {
                            id: wall.into(),
                            mature: false,
                        }
                    },
                );
            }
        }
    }
}

#[test]
fn a_closed_room_is_left_by_the_nearest_safe_spot_and_no_wall_is_broken() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    room(&mut m, "minecraft:oak_planks");
    m.pos.insert(id, [5.5, 64.0, 5.5]);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Trapped);
    assert!(run_free(&mut camp, &mut m, 800));
    assert_eq!(m.placed.len(), 1, "moved once");
    assert!(m.broken.is_empty(), "nothing the player built was broken");
    assert!(m.blocks[&[4, 64, 5]].id() == Some("minecraft:oak_planks"));
}

#[test]
fn a_sleeper_in_a_closed_room_wakes_when_moved() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    room(&mut m, "minecraft:oak_planks");
    m.pos.insert(id, [5.5, 64.0, 5.5]);
    camp.colonists[0].asleep = true;
    assert!(run_free(&mut camp, &mut m, 800));
    assert!(!camp.colonists[0].asleep);
}

#[test]
fn an_island_in_lava_is_left_without_touching_the_lava() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    for x in 4..=6 {
        for z in 4..=6 {
            if (x, z) != (5, 5) {
                solid(&mut m, [x, 64, z], "minecraft:lava");
            }
        }
    }
    m.pos.insert(id, [5.5, 64.0, 5.5]);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Trapped);
    assert!(run_free(&mut camp, &mut m, 800));
    assert!(m.broken.is_empty());
    assert_eq!(m.placed.len(), 1);
}

#[test]
fn under_a_player_floor_nothing_is_dug_up_through_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    for x in 2..=8 {
        for z in 2..=8 {
            solid(&mut m, [x, 64, z], "minecraft:oak_planks");
        }
    }
    m.blocks.insert([5, 62, 5], AIRY);
    m.blocks.insert([5, 63, 5], AIRY);
    m.pos.insert(id, [5.5, 62.0, 5.5]);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Trapped);
    assert!(run_free(&mut camp, &mut m, 800));
    assert!(m.broken.iter().all(|p| p[1] < 64), "the floor stands");
    assert!(
        m.blocks
            .iter()
            .filter(|(p, _)| p[1] == 64 && (2..=8).contains(&p[0]) && (2..=8).contains(&p[2]))
            .all(|(_, b)| b.id() == Some("minecraft:oak_planks"))
    );
}

#[test]
fn a_helper_with_blocks_fills_the_pit_when_the_colonist_has_none() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    for x in 3..=7 {
        for z in 3..=7 {
            for y in 62..=63 {
                let inside = (4..=6).contains(&x) && (4..=6).contains(&z);
                m.blocks.insert(
                    [x, y, z],
                    if inside {
                        AIRY
                    } else {
                        BlockView::Block {
                            id: "minecraft:cobblestone".into(),
                            mature: false,
                        }
                    },
                );
            }
        }
    }
    m.pos.insert(a, [5.5, 62.0, 5.5]);
    m.pos.insert(b, [9.5, 64.0, 5.5]);
    m.cargo
        .entry(b)
        .or_default()
        .insert("minecraft:dirt".into(), 12);
    assert_eq!(verdict(&camp, &m, 0), Verdict::Trapped);
    let mut out = false;
    for _ in 0..900 {
        if camp.colonists[1]
            .task
            .as_ref()
            .is_some_and(|t| t.kind == TaskKind::Order)
        {
            m.cargo
                .entry(b)
                .or_default()
                .insert("minecraft:dirt".into(), 12);
        }
        camp.tick(&mut m);
        m.advance();
        if (0..2).all(|i| verdict(&camp, &m, i) == Verdict::Free) {
            out = true;
            break;
        }
    }
    assert!(out, "{:?} {:?}", verdict(&camp, &m, 0), m.pos);
    assert!(m.placed.is_empty(), "it was helped, not moved");
    assert!(!m.announced.is_empty(), "blocks placed");
}

#[test]
fn a_prisoner_does_not_use_it_to_escape() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner {
        id: 1,
        kind: crate::core::prison::Kind::Raider,
        resistance: 1.0,
        order: crate::core::prison::Order::ReduceResistance,
        mood: 0,
        food: 1.0,
        cot: [0, 64, 0],
        break_in: 1e9,
        since_talk: 0,
        faction: None,
        guilty_until: 0,
        was_colonist: false,
        factionless: false,
        was_turned_captive: false,
    });
    room(&mut m, "minecraft:oak_planks");
    m.pos.insert(id, [5.5, 64.0, 5.5]);
    for now in 0..600 {
        let pos = m.pos[&id];
        assert!(!camp.escape_step(0, &mut m, pos, now));
    }
    assert!(m.placed.is_empty() && m.broken.is_empty());
}
