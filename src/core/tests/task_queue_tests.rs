//! #676: a builder's pauses between blocks, measured on the residence replay, and the task queue.

use super::*;
use crate::core::camp::Task;
use crate::core::jobs::{Action, JobKey};

const RESIDENCE1: &str = include_str!(
    "../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json"
);
const ORIGIN: Pos = [0, 100, 30];
const CHEST: Pos = [8, 100, 40];

fn flat_site() -> (Camp, Mock, ColonistId, u32) {
    let bp = Blueprint::from_import("residence_1", "medievaloak", RESIDENCE1).unwrap();
    let mut m = Mock::default();
    m.time = 1_000_000;
    for x in -30..=30 {
        for z in -2..=50 {
            for y in 90..99 {
                m.blocks.insert(
                    [x, y, z],
                    BlockView::Block {
                        id: "minecraft:dirt".into(),
                        mature: false,
                    },
                );
            }
            m.blocks.insert(
                [x, 99, z],
                BlockView::Block {
                    id: "minecraft:grass_block".into(),
                    mature: false,
                },
            );
        }
    }
    let mut camp = Camp::new(7, "Ashford", [0, 100, 22]);
    let id = camp.recruit(100, "Ada", 0).unwrap();
    camp.colonists[0].traits.clear();
    camp.colonists[0].priorities.set(Work::Build, 1);
    m.pos.insert(id, [0.5, 100.0, 23.5]);
    let mut bill = Counts::new();
    for part in &bp.parts {
        *bill.entry(part.item.clone()).or_default() += 1;
    }
    m.blocks.insert(
        CHEST,
        BlockView::Block {
            id: "minecraft:chest".into(),
            mature: false,
        },
    );
    m.containers.insert(CHEST, bill);
    camp.add_zone(ZoneKind::Stockpile, [7, 100, 39], [9, 100, 43])
        .unwrap();
    let order = camp.add_order(bp, ORIGIN, 0, Some([-12, 100, 40])).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for p in camp.survey(&o, &m).dig {
        m.blocks.insert(p, BlockView::Air);
    }
    (camp, m, id, order)
}

fn standing(camp: &Camp, m: &Mock, order: u32) -> usize {
    let o = camp.orders.iter().find(|o| o.id == order).unwrap();
    (0..o.blueprint.parts.len())
        .filter(|&i| m.block(o.part_pos(i)).id() == Some(o.blueprint.parts[i].block.as_str()))
        .count()
}

#[test]
#[ignore = "measurement"]
fn measure_builder_pauses() {
    let (mut camp, mut m, id, order) = flat_site();
    let dwell = camp.build_dwell(0, false);
    let (mut idle, mut walking, mut working, mut start, mut placed_at) =
        (0u32, 0u32, 0u32, 0u32, Vec::new());
    let mut last = standing(&camp, &m, order);
    let mut last_pos = m.pos[&id];
    for t in 1..=4000u64 {
        camp.tick(&mut m);
        let n = standing(&camp, &m, order);
        if n > last {
            placed_at.push(t);
        }
        last = n;
        let p = m.pos[&id];
        let moved = p != last_pos;
        last_pos = p;
        match camp.colonists[0].task.as_ref() {
            None => idle += 1,
            Some(_) if moved => walking += 1,
            Some(task) if task.worked > 0 => working += 1,
            Some(_) => start += 1,
        }
        m.advance();
    }
    let gaps: Vec<u64> = placed_at.windows(2).map(|w| w[1] - w[0]).collect();
    println!("dwell {dwell} placed {} idle {idle} walking_or_fetching {walking} working {working} start_or_act {start}", placed_at.len());
    println!("gaps {gaps:?}");
}

/// Runs the replay until `blocks` are standing, counting the ticks the builder stood in reach of the next
/// block and did no work (no placing, no progress). Returns (ticks, dead ticks, placed).
fn run_until(blocks: usize, camp: &mut Camp, m: &mut Mock, order: u32) -> (u64, u32, usize) {
    let start = standing(camp, m, order);
    let (mut dead, mut t) = (0u32, 0u64);
    while standing(camp, m, order) < start + blocks && t < 20_000 {
        let before = camp.colonists[0].task.as_ref().map(|k| k.worked);
        let n = standing(camp, m, order);
        let pos = m.pos[&camp.colonists[0].id];
        camp.tick(m);
        t += 1;
        let placed = standing(camp, m, order) > n;
        let still = m.pos[&camp.colonists[0].id] == pos;
        let working = camp.colonists[0].task.as_ref().is_some_and(|k| {
            matches!(
                k.stages.front().map(|s| &s.action),
                Some(Action::Place { .. } | Action::Break { .. })
            )
        });
        let progressed = camp.colonists[0].task.as_ref().map(|k| k.worked) > before;
        let held = !camp.colonists[0].queue.is_empty();
        if n > start && still && held && working && !placed && !progressed {
            dead += 1;
        }
        m.advance();
    }
    (t, dead, standing(camp, m, order) - start)
}

#[test]
fn fifty_blocks_in_reach_have_no_tick_between_them() {
    let (mut camp, mut m, _, order) = flat_site();
    let (ticks, dead, placed) = run_until(50, &mut camp, &mut m, order);
    println!("ticks {ticks} dead {dead} placed {placed}");
    assert!(placed >= 50);
    assert_eq!(dead, 0);
}

fn ticks(camp: &mut Camp, m: &mut Mock, n: u64) {
    for _ in 0..n {
        camp.tick(m);
        m.advance();
    }
}

fn queued_builder() -> (Camp, Mock, u32) {
    let (mut camp, mut m, _, order) = flat_site();
    ticks(&mut camp, &mut m, 60);
    assert!(
        camp.colonists[0].queue.len() > 1,
        "queue {:?}",
        camp.colonists[0].queue
    );
    (camp, m, order)
}

#[test]
fn queued_blocks_are_claimed_and_nobody_else_takes_them() {
    let (mut camp, mut m, _, _) = flat_site();
    let second = camp.recruit(101, "Bo", 0).unwrap();
    camp.colonists[1].traits.clear();
    camp.colonists[1].priorities.set(Work::Build, 1);
    m.pos.insert(second, [1.5, 100.0, 23.5]);
    for _ in 0..40 {
        ticks(&mut camp, &mut m, 10);
        for c in &camp.colonists {
            for k in &c.queue {
                assert_eq!(camp.rt.claims.get(k), Some(&c.id), "{k:?} of {}", c.name);
                let others = camp.colonists.iter().filter(|o| o.id != c.id);
                assert!(
                    others.clone().all(|o| !o.queue.contains(k)),
                    "{k:?} queued twice"
                );
                assert!(
                    others
                        .filter_map(|o| o.task.as_ref())
                        .all(|t| t.kind != TaskKind::Job(k.clone())),
                    "{k:?} also worked by another"
                );
            }
        }
    }
}

#[test]
fn danger_downing_and_drafting_free_the_queue() {
    for how in 0..3 {
        let (mut camp, mut m, _) = queued_builder();
        let held = camp.colonists[0].queue.clone();
        let id = camp.colonists[0].id;
        match how {
            0 => {
                camp.abort(0);
                camp.colonists[0].task = Some(Task::new(
                    TaskKind::Flee,
                    vec![crate::core::jobs::Stage::new([0, 100, 10], Action::Watch)],
                    vec![],
                    0,
                ));
            }
            1 => {
                camp.rt.downed.push(id);
            }
            _ => {
                camp.draft(0, id, true, true).unwrap();
            }
        }
        if how == 0 {
            camp.queue_guard(0, &m);
        } else {
            ticks(&mut camp, &mut m, 2);
        }
        assert!(camp.colonists[0].queue.is_empty(), "case {how}");
        assert!(
            held.iter().all(|k| camp.rt.claims.get(k) != Some(&id)),
            "case {how}: claims kept"
        );
    }
}

#[test]
fn a_queued_block_that_left_the_board_is_dropped() {
    let (mut camp, mut m, _) = queued_builder();
    let gone = camp.colonists[0].queue[1].clone();
    camp.rt.board.retain(|j| j.key != gone);
    ticks(&mut camp, &mut m, 1);
    assert!(!camp.colonists[0].queue.contains(&gone));
    assert!(!camp.rt.claims.contains_key(&gone));
}

#[test]
fn the_player_removes_a_task_or_moves_it_to_the_front() {
    let (mut camp, _, _) = queued_builder();
    let id = camp.colonists[0].id;
    let before = camp.colonists[0].queue.clone();
    assert!(camp.queue_to_front(id, 2));
    assert_eq!(camp.colonists[0].queue[0], before[2]);
    assert_eq!(camp.colonists[0].queue.len(), before.len());
    assert!(camp.queue_remove(id, 0));
    assert!(!camp.rt.claims.contains_key(&before[2]));
    assert!(!camp.queue_remove(id, 99) && !camp.queue_to_front(id, 99));
    assert_eq!(camp.queue_lines(id).len(), before.len() - 1);
}

#[test]
fn the_queue_saves_and_loads_and_old_saves_still_load() {
    let (camp, mut m, _) = queued_builder();
    let held = camp.colonists[0].queue.clone();
    let saved = serde_json::to_string(&camp.colonists[0]).unwrap();
    assert!(saved.contains("\"queue\""));
    let mut back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.colonists[0].queue, held);
    // A loaded queue claims its blocks again once the board is planned.
    back.plan(&m);
    ticks(&mut back, &mut m, 2);
    assert!(back.colonists[0]
        .queue
        .iter()
        .all(|k| back.rt.claims.get(k) == Some(&back.colonists[0].id)));
    let mut value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    value.as_object_mut().unwrap().remove("queue");
    let old: camp::Colonist = serde_json::from_value(value).unwrap();
    assert!(old.queue.is_empty());
}

#[test]
fn blocks_are_taken_nearest_first_inside_a_layer() {
    use crate::core::jobs::{Detail, Job};
    let job = |part: u32, at: Pos| Job {
        key: JobKey::Place { order: 1, part },
        at,
        urgent: false,
        detail: Detail::Harvest,
    };
    let board = [
        job(0, [10, 5, 0]),
        job(1, [1, 5, 0]),
        job(2, [2, 5, 0]),
        job(3, [0, 6, 0]),
        job(4, [0, 5, 0]),
    ];
    let picked = crate::core::task_queue::order_by_place([0, 5, 0], &board, 4);
    let parts: Vec<u32> = picked
        .iter()
        .map(|k| match k {
            JobKey::Place { part, .. } => *part,
            _ => 99,
        })
        .collect();
    assert_eq!(parts, vec![4, 1, 2, 0]);
}

#[test]
#[ignore = "measurement"]
fn measure_tick_time_with_25_colonists() {
    let (mut camp, mut m, _, order) = flat_site();
    for k in 1..25u128 {
        let id = camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
        let i = camp.colonists.len() - 1;
        camp.colonists[i].traits.clear();
        camp.colonists[i].priorities.set(Work::Build, 1);
        m.pos
            .insert(id, [(k % 10) as f64 - 4.5, 100.0, 22.5 + (k / 10) as f64]);
    }
    let start = std::time::Instant::now();
    let mut worst = std::time::Duration::ZERO;
    for _ in 0..3000 {
        let t = std::time::Instant::now();
        camp.tick(&mut m);
        worst = worst.max(t.elapsed());
        m.advance();
    }
    let total = start.elapsed();
    println!(
        "25 colonists: avg {:?} per tick, worst {:?}, placed {}",
        total / 3000,
        worst,
        standing(&camp, &m, order)
    );
}

fn haul_job(urgent: bool) -> crate::core::jobs::Job {
    crate::core::jobs::Job {
        key: JobKey::Deliver {
            order: 999,
            item: "minecraft:dirt".into(),
            batch: 0,
        },
        at: [3, 100, 30],
        urgent,
        detail: crate::core::jobs::Detail::Deliver {
            item: "minecraft:dirt".into(),
            count: 1,
            to: [3, 100, 30],
        },
    }
}

#[test]
fn a_better_priority_work_beats_the_building_queue_and_a_worse_one_does_not() {
    let (mut camp, mut m, _) = queued_builder();
    camp.abort(0);
    camp.rt.board.push(haul_job(false));
    camp.colonists[0].priorities.set(Work::Haul, 3);
    assert!(
        !camp.outranked_by_board(0, &m),
        "Build 1 keeps its queue against Haul 3"
    );
    assert_eq!(camp.choose(0, &m).map(|j| j.key.work()), Some(Work::Build));
    camp.colonists[0].priorities.set(Work::Build, 3);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(
        camp.outranked_by_board(0, &m),
        "a priority change applies on the next pick"
    );
    assert_eq!(camp.choose(0, &m).map(|j| j.key.work()), Some(Work::Haul));
    let held = camp.colonists[0].queue.clone();
    assert!(!camp.queue_next(0, &m, 1));
    assert!(camp.colonists[0].queue.is_empty());
    assert!(
        held.iter().all(|k| !camp.rt.claims.contains_key(k)),
        "released blocks return to the board"
    );
    let _ = &mut m;
}

#[test]
fn urgent_orders_and_fires_still_come_first_at_the_same_priority() {
    let (mut camp, m, _) = queued_builder();
    camp.abort(0);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    camp.rt.board.push(haul_job(false));
    assert!(
        !camp.outranked_by_board(0, &m),
        "same priority, not urgent: the queue goes on"
    );
    camp.rt.board.pop();
    camp.rt.board.push(haul_job(true));
    assert!(
        camp.outranked_by_board(0, &m),
        "an urgent order at the same priority goes first"
    );
    camp.rt.board.pop();
    camp.colonists[0].priorities.set(Work::Haul, 0);
    for (work, key, who) in [
        (
            Work::Firefight,
            JobKey::Extinguish {
                pos: [1, 100, 24],
                hand: 0,
            },
            "fire",
        ),
        (Work::Guard, JobKey::Defend { target: 5 }, "defence"),
    ] {
        camp.colonists[0].priorities.set(Work::Build, 1);
        camp.colonists[0].priorities.set(work, 1);
        camp.rt.board.push(crate::core::jobs::Job {
            key: key.clone(),
            at: [1, 100, 24],
            urgent: false,
            detail: crate::core::jobs::Detail::Till,
        });
        assert!(
            camp.outranked_by_board(0, &m),
            "{who} first when all are on 1"
        );
        camp.colonists[0].priorities.set(work, 2);
        assert!(
            !camp.outranked_by_board(0, &m),
            "{who} on 2 waits for building on 1"
        );
        camp.rt.board.pop();
    }
}
