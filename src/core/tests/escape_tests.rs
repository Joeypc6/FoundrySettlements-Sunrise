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
    escape::judge(m, m.pos[&camp.colonists[i].id], &[CENTER], camp.rt.rules.task_queue.then(|| m.traversal(camp.colonists[i].id)))
}

#[test]
fn strict_escape_obeys_the_workers_climbing_ability() {
    let mut m = Mock::default();
    for y in 59..=63 { solid(&mut m, [0,y,0], "minecraft:ladder"); }
    let at = [0.5,59.,0.5];
    assert_eq!(escape::judge(&m,at,&[[3,64,0]],Some(Default::default())), Verdict::Free);
    let confined = pathing::Traversal { climb: false, swim: true };
    assert_eq!(escape::judge(&m,at,&[[3,64,0]],Some(confined)), Verdict::Trapped);
    // The exposed upper ledge is reachable only with climbing. Neither the edit
    // candidates nor the before/after height scores may assume that ability.
    for y in 59..=63 {
        m.blocks.insert([0,y,0], BlockView::Air);
        m.walk_shapes.insert([0,y,0], pathing::Cell { kind: pathing::Kind::Climb, ..pathing::Cell::AIR });
    }
    let dig = |p: Pos, _: &str| {
        assert!(p[1] <= 61, "inspected an edit above reach at {p:?}");
        p[0] == 1 && p[2] == 0
    };
    let edit = escape::plan(&m, &dig, at, &[[3,64,0]], &[], Some(confined));
    assert!(matches!(edit, Some(escape::Edit::Dig(cells)) if cells.iter().any(|(p, _)| *p == [1,60,0])));
    assert!(escape::plan(&m, &|_, _| true, at, &[[3,64,0]], &[], None).is_none());
}

#[test]
fn an_isolated_pocket_near_a_goal_is_not_an_escape_destination() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.center = [30,94,0];
    let id = camp.colonists[0].id;
    let at = [0.5,84.,0.5];
    m.pos.insert(id,at);
    for y in 84..=85 { solid(&mut m,[0,y,0],"minecraft:stone"); }
    // The only fallback floor near the floating goal has no walk to it.
    solid(&mut m,[27,93,0],"minecraft:stone");
    camp.rt.escape.cases.insert(id,escape::Case { first:1, last:1, step:escape::Step::Own, marks:vec![] });
    assert!(!camp.escape_step(0,&mut m,at,200));
    assert!(m.placed.is_empty());
    assert!(camp.rt.escape.next[&id]>201);
}

#[test]
fn unknown_escape_suspends_helpers_and_respects_the_retry_deadline() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.rules.task_queue = true;
    let id = camp.colonists[0].id;
    let helper = camp.colonists[1].id;
    let rim = [1,64,0];
    let stand = jobs::Stage::new(rim, jobs::Action::Hold);
    camp.colonists[1].task = Some(Task::new(TaskKind::Order, vec![stand], vec![], 1));
    camp.rt.escape.cases.insert(id, escape::Case {
        first: 1, last: 1, marks: vec![], step: escape::Step::Help { from: 1, helper, rim },
    });
    camp.center = [12,74,0];
    let pos = [0.5,64.,0.5];
    assert!(!camp.escape_step(0, &mut m, pos, 200));
    assert!(camp.rt.escape.cases.is_empty() && camp.colonists[1].task.is_none());
    let next = camp.rt.escape.next[&id];
    assert!(next > 201);
    camp.center = CENTER;
    assert!(!camp.escape_step(0, &mut m, pos, 201));
    assert_eq!(camp.rt.escape.next[&id], next);
}

#[test]
fn partial_navigation_is_not_proof_of_escape() {
    let m = Mock::default();
    let here = [0.5, 64.0, 0.5];
    let goal = [12, 74, 0];
    let path = pathing::find(&|p| escape::base(&m, p), here, goal).unwrap();
    assert!(!path.complete && path.nodes.len() > 1);
    assert_eq!(escape::judge(&m, here, &[goal], None), Verdict::Free);
    assert_eq!(escape::judge(&m, here, &[goal], Some(Default::default())), Verdict::Unknown);
    assert_eq!(escape::judge(&m, here, &[[0, 74, 0]], Some(Default::default())), Verdict::Unknown);
    assert_eq!(escape::judge(&m, here, &[goal, [3, 64, 0]], Some(Default::default())), Verdict::Free);
}

const HORSE_ORDER: Pos = [439, 120, -118];
const HORSE_APPROACH: Pos = [396, 120, -118];
const APPROACH_START: [f64; 3] = [387.5, 120.0, -117.5];
const APPROACH_PROGRESS: [f64; 3] = [391.7866, 120.0, -117.4983];
const RELOCATION_TICK: u64 = 97327;

fn set_move_task(camp: &mut Camp, goal: Pos) {
    camp.colonists[0].order = Some(DirectOrder::MoveTo(goal));
    camp.colonists[0].task = Some(Task::new(TaskKind::Order, vec![jobs::Stage::new(goal, jobs::Action::Hold)], vec![], 97280));
}

fn horse_escape_scene(queue: bool) -> (Camp, Mock, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = queue;
    camp.center = [390, 98, -140];
    for x in 387..=393 {
        for z in -143..=-137 { solid(&mut m, [x, 97, z], "minecraft:stone"); }
    }
    for x in 367..=443 {
        for z in -122..=-114 { solid(&mut m, [x, 119, z], "minecraft:stone"); }
    }
    // The final goal is real but inaccessible from the horse approach.
    for z in -122..=-114 {
        for y in 120..=123 { solid(&mut m, [430, y, z], "minecraft:stone"); }
    }
    let id = camp.colonists[0].id;
    m.pos.insert(id, APPROACH_PROGRESS);
    set_move_task(&mut camp, HORSE_ORDER);
    camp.rt.escape.cases.insert(id, escape::Case { first: 97280, last: 97280, step: escape::Step::Own, marks: vec![] });
    m.horse_escape_approaches.insert(id, crate::engine::horse_nav::EscapeApproachFixture::new(
        HORSE_ORDER, HORSE_APPROACH, APPROACH_START, 97284));
    (camp, m, id)
}

fn horse_escape_check(camp: &mut Camp, m: &mut Mock, id: ColonistId, tick: u64) -> bool {
    m.time = tick;
    let at = m.pos[&id];
    camp.escape_step(0, m, at, tick)
}

fn horse_home_verdict(camp: &Camp, m: &Mock, id: ColonistId) -> Verdict {
    escape::judge(m, m.pos[&id], &camp.escape_goals(0), camp.rt.rules.task_queue.then(|| m.traversal(id)))
}

#[test]
fn a_mature_escape_is_not_deferred_before_real_approach_progress() {
    for queue in [false, true] {
        let (mut camp, mut m, id) = horse_escape_scene(queue);
        let early = [387.9, 120.0, -117.5];
        m.pos.insert(id, early);
        m.horse_escape_approaches.get_mut(&id).unwrap().observe(early, RELOCATION_TICK - 1, true);
        assert_eq!(horse_home_verdict(&camp, &m, id), Verdict::Trapped);
        assert!(horse_escape_check(&mut camp, &mut m, id, RELOCATION_TICK), "queue={queue}");
        assert_eq!(m.placed.len(), 1);
        assert_eq!(m.horse_escape_queries.borrow().as_slice(), [(id, HORSE_ORDER)]);
    }
}

#[test]
fn a_progressing_reserved_approach_defers_escape_only_until_the_next_invalidated_check() {
    for queue in [false, true] {
        for lost in ["stalled", "replaced", "cancelled", "blocked", "expired", "order replaced"] {
            let (mut camp, mut m, id) = horse_escape_scene(queue);
            assert_eq!(horse_home_verdict(&camp, &m, id), Verdict::Trapped);
            let read = |p| escape::base(&m, p);
            let traversal = m.traversal(id);
            assert!(pathing::find_with_traversal(&read, APPROACH_PROGRESS, HORSE_APPROACH, traversal)
                .is_some_and(|path| path.complete && path.nodes.last() == Some(&HORSE_APPROACH)));
            assert!(!pathing::find_with_traversal(&read, APPROACH_PROGRESS, HORSE_ORDER, traversal)
                .is_some_and(|path| path.complete && path.nodes.last() == Some(&HORSE_ORDER)));
            let next = RELOCATION_TICK + 10;
            let approach = m.horse_escape_approaches.get_mut(&id).unwrap();
            approach.observe(APPROACH_PROGRESS, RELOCATION_TICK - 10, true);
            approach.observe(APPROACH_PROGRESS, RELOCATION_TICK - 1, true);
            assert!(!horse_escape_check(&mut camp, &mut m, id, RELOCATION_TICK), "queue={queue}, {lost}");
            assert!(camp.rt.escape.cases.is_empty() && m.placed.is_empty());
            assert_eq!(camp.rt.escape.next[&id], next);
            let approach = m.horse_escape_approaches.get_mut(&id).unwrap();
            match lost {
                "stalled" => approach.observe(APPROACH_PROGRESS, next - 1, true),
                "replaced" => approach.replace(51, [397, 120, -118], APPROACH_PROGRESS, next - 1),
                "cancelled" => approach.cancel(),
                "blocked" => approach.observe(APPROACH_PROGRESS, next - 1, false),
                "expired" => {} // No refreshed validation before the next escape check.
                "order replaced" => set_move_task(&mut camp, [440, 120, -118]),
                _ => unreachable!(),
            }
            assert!(!horse_escape_check(&mut camp, &mut m, id, next - 1));
            assert!(camp.rt.escape.cases.is_empty());
            assert!(!horse_escape_check(&mut camp, &mut m, id, next), "queue={queue}, {lost}");
            assert_eq!(camp.rt.escape.cases[&id].first, next);
            for tick in next + 1..next + 40 {
                if lost == "stalled" {
                    m.horse_escape_approaches.get_mut(&id).unwrap().observe(APPROACH_PROGRESS, tick, true);
                }
                assert!(!horse_escape_check(&mut camp, &mut m, id, tick));
                assert_eq!(camp.rt.escape.cases[&id].first, next);
            }
            assert!(horse_escape_check(&mut camp, &mut m, id, next + 40), "queue={queue}, {lost}");
            assert_eq!(m.placed.len(), 1);
        }
    }
}

#[test]
fn a_sealed_room_and_unknown_or_buried_verdicts_keep_normal_escape_behavior() {
    for queue in [false, true] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.rt.rules.task_queue = queue;
        let id = camp.colonists[0].id;
        let feet = [5, 64, 5];
        let at = [5.5, 64.0, 5.5];
        room(&mut m, "minecraft:oak_planks");
        m.pos.insert(id, at);
        set_move_task(&mut camp, feet);
        let mut approach = crate::engine::horse_nav::EscapeApproachFixture::new(feet, feet, at, 97284);
        approach.observe(at, RELOCATION_TICK - 1, true);
        m.horse_escape_approaches.insert(id, approach);
        camp.rt.escape.cases.insert(id, escape::Case { first: 97280, last: 97280, step: escape::Step::Own, marks: vec![] });
        assert_eq!(horse_home_verdict(&camp, &m, id), Verdict::Trapped);
        assert!(horse_escape_check(&mut camp, &mut m, id, RELOCATION_TICK));
        assert_eq!(m.placed.len(), 1);

        let (mut camp, mut m, id) = horse_escape_scene(queue);
        m.blocks.insert(camp.center, BlockView::Unloaded);
        m.horse_escape_approaches.get_mut(&id).unwrap().observe(APPROACH_PROGRESS, RELOCATION_TICK - 1, true);
        assert_eq!(horse_home_verdict(&camp, &m, id), Verdict::Unknown);
        assert!(!horse_escape_check(&mut camp, &mut m, id, RELOCATION_TICK));
        assert!(m.placed.is_empty() && m.horse_escape_queries.borrow().is_empty());
        assert_eq!(camp.rt.escape.cases.contains_key(&id), !queue);

        let (mut camp, mut m, id) = horse_escape_scene(queue);
        let buried = [391.5, 120.0, -117.5];
        m.pos.insert(id, buried);
        for y in 120..=121 { solid(&mut m, [391, y, -118], "minecraft:stone"); }
        m.horse_escape_approaches.get_mut(&id).unwrap().observe(buried, RELOCATION_TICK - 1, true);
        assert_eq!(horse_home_verdict(&camp, &m, id), Verdict::Buried);
        assert!(horse_escape_check(&mut camp, &mut m, id, RELOCATION_TICK));
        assert!(m.horse_escape_queries.borrow().is_empty());
    }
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
fn successful_escape_edits_invalidate_only_the_trapped_deadline() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    let id = camp.colonists[0].id;
    shaft(&mut m, id, 5, 5, 2);
    let pos = m.pos[&id];
    for now in 1..=100 {
        camp.escape_step(0, &mut m, pos, now);
        if !m.broken.is_empty() {
            camp.escape_step(0, &mut m, pos, now + 1);
            assert!(!camp.rt.escape.cases.contains_key(&id));
            assert_eq!(camp.escape_repairs[&id].marks.len(), m.broken.len());
            return;
        }
    }
    panic!("no escape edit");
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
