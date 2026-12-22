//! #676: a builder's pauses between blocks, measured on the residence replay, and the task queue.

use super::*;
use crate::core::camp::Task;
use crate::core::jobs::{Action, JobKey};
use crate::core::task_queue::{Bypass, QueueStats, queueable};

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
    m.blocks.insert(
        CHEST,
        BlockView::Block {
            id: "minecraft:chest".into(),
            mature: false,
        },
    );
    m.containers.insert(CHEST, bill_of(&bp));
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
    println!(
        "dwell {dwell} placed {} idle {idle} walking_or_fetching {walking} working {working} start_or_act {start}",
        placed_at.len()
    );
    println!("gaps {gaps:?}");
}

/// One block colonist 0 worked: the tick its task appeared, the tick it was gone, and how it began.
#[derive(Debug)]
struct Block {
    key: JobKey,
    assigned: u64,
    done: u64,
    dwell: u32,
    /// Work already in the task on its first tick.
    worked: u32,
    /// A lone work stage within reach: no fetch and no walk.
    in_reach: bool,
    stage: crate::core::construction::Stage,
}

fn current_block(camp: &Camp) -> Option<JobKey> {
    match camp.colonists[0].task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Job(key)) if queueable(key) => Some(key.clone()),
        _ => None,
    }
}

/// A builder whose planner falls behind: six planned blocks go up in less than the time between plans.
const FAST: u32 = 5;

/// Mood and skill would change the speed: at exactly 1 a block takes its dwell in ticks.
fn steady_speed(camp: &mut Camp) {
    for c in &mut camp.colonists {
        c.mood = 0;
        c.xp = Default::default();
    }
}

/// Ticks until colonist 0 has finished `blocks`; `before` runs ahead of every tick, `dwell` replaces each block's.
fn record(
    camp: &mut Camp,
    m: &mut Mock,
    blocks: usize,
    dwell: Option<u32>,
    mut before: impl FnMut(&mut Camp),
) -> Vec<Block> {
    let (mut out, mut open, mut t) = (Vec::new(), None::<Block>, 0u64);
    while out.len() < blocks && t < 20_000 {
        steady_speed(camp);
        before(camp);
        camp.tick(m);
        t += 1;
        if let (Some(d), Some(task)) = (dwell, camp.colonists[0].task.as_mut()) {
            for stage in &mut task.stages {
                if matches!(stage.action, Action::Place { .. }) {
                    stage.dwell = d;
                }
            }
        }
        let key = current_block(camp);
        if open.as_ref().map(|b| &b.key) != key.as_ref() {
            if let Some(mut block) = open.take() {
                block.done = t;
                out.push(block);
            }
            open = key.map(|key| {
                let id = camp.colonists[0].id;
                let task = camp.colonists[0].task.as_ref().unwrap();
                let stage = task.stages.back().unwrap();
                let pos = m.pos[&id];
                let in_reach = task.stages.len() == 1
                    && matches!(stage.action, Action::Place { pos: block, .. }
                        if camp::within_build_range(pos, block) && !camp::in_cell(pos, block));
                Block {
                    key,
                    assigned: t,
                    done: 0,
                    dwell: stage.dwell,
                    worked: task.worked,
                    in_reach,
                    stage: camp.orders[0].stage,
                }
            });
        }
        m.advance();
    }
    out
}

fn gaps(blocks: &[Block]) -> Vec<u64> {
    blocks
        .windows(2)
        .map(|w| w[1].assigned - w[0].done)
        .collect()
}

fn stats(camp: &Camp) -> QueueStats {
    camp.rt
        .queue_stats
        .get(&camp.colonists[0].id)
        .cloned()
        .unwrap_or_default()
}

fn switch(camp: &mut Camp, on: bool) {
    camp.rt
        .rules
        .set("task_queue", if on { "true" } else { "false" })
        .unwrap();
}

fn assert_nothing_failed(camp: &Camp) {
    assert!(camp.rt.fails.is_empty(), "{:?}", camp.rt.fails);
    assert!(
        !camp.rt.backoff.keys().any(queueable),
        "{:?}",
        camp.rt.backoff
    );
}

fn replay_fifty(on: bool, dwell: Option<u32>) -> (Vec<Block>, QueueStats) {
    let (mut camp, mut m, _, _) = flat_site();
    switch(&mut camp, on);
    let blocks = record(&mut camp, &mut m, 50, dwell, |_| {});
    assert_eq!(blocks.len(), 50);
    assert_nothing_failed(&camp);
    let counted = stats(&camp);
    let waits = gaps(&blocks);
    println!(
        "queue {on}: ticks {} gaps {waits:?}\nperiods {:?}\n{counted:?}",
        blocks[49].done - blocks[0].assigned,
        blocks
            .iter()
            .map(|b| (b.done - b.assigned, b.dwell, b.in_reach))
            .collect::<Vec<_>>()
    );
    (blocks, counted)
}

fn assert_periods_are_dwell(blocks: &[Block]) {
    assert!(blocks.iter().filter(|b| b.in_reach).count() > 10);
    for b in blocks.iter().filter(|b| b.in_reach) {
        assert_eq!(b.done - b.assigned, u64::from(b.dwell), "{b:?}");
    }
}

#[test]
fn fifty_blocks_in_reach_have_no_tick_between_them() {
    for dwell in [None, Some(FAST)] {
        let (blocks, counted) = replay_fifty(true, dwell);
        assert_eq!(gaps(&blocks), vec![0; 49], "{dwell:?}");
        assert_periods_are_dwell(&blocks);
        assert!(counted.starts_queue > 40, "{counted:?}");
        assert_eq!(counted.idle_ticks, 0, "{counted:?}");
        assert_eq!(counted.queued_followups, counted.eligible_followups);
    }
}

#[test]
fn without_the_queue_the_same_replay_waits_between_blocks() {
    let (blocks, counted) = replay_fifty(false, Some(FAST));
    assert!(gaps(&blocks).iter().any(|&g| g > 0));
    assert_periods_are_dwell(&blocks);
    assert_eq!(counted.starts_queue, 0, "{counted:?}");
    assert!(counted.starts_planner >= 50, "{counted:?}");
    assert!(counted.idle_ticks > 0, "{counted:?}");
    assert_eq!(counted.queued_followups, 0);
    assert_eq!(
        counted.bypass.keys().collect::<Vec<_>>(),
        [&Bypass::Off],
        "{counted:?}"
    );
}

#[test]
fn a_lone_builders_eligibility_is_the_same_with_the_queue_on_and_off() {
    let (_, on) = replay_fifty(true, Some(FAST));
    let (_, off) = replay_fifty(false, Some(FAST));
    assert!(on.eligible_followups > 10, "{on:?}");
    assert_eq!(on.eligible_followups, off.eligible_followups);
    assert_eq!(off.bypass.get(&Bypass::Off), Some(&off.eligible_followups));
}

#[test]
fn an_empty_queue_and_board_cost_no_tick_and_no_planner_start() {
    let (mut camp, mut m, _, _) = flat_site();
    let blocks = record(&mut camp, &mut m, 30, None, |camp| {
        let current = current_block(camp);
        if current.is_some() {
            camp.queue_release(0);
            camp.rt
                .board
                .retain(|j| !queueable(&j.key) || Some(&j.key) == current.as_ref());
        }
    });
    assert_eq!(gaps(&blocks), vec![0; 29]);
    assert_nothing_failed(&camp);
    assert_eq!(stats(&camp).starts_planner, 1, "{:?}", stats(&camp));
}

#[test]
fn a_stage_change_costs_no_tick() {
    let (mut camp, mut m, _, _) = flat_site();
    let blocks = record(&mut camp, &mut m, usize::MAX, Some(FAST), |_| {});
    let changes: Vec<u64> = blocks
        .windows(2)
        .filter(|w| w[0].stage != w[1].stage)
        .map(|w| w[1].assigned - w[0].done)
        .collect();
    println!("stage changes {changes:?}");
    assert!(!changes.is_empty());
    assert!(changes.iter().all(|&g| g == 0), "{changes:?}");
}

#[test]
fn a_chained_block_starts_with_no_work_of_the_tick_that_ended_the_last() {
    let (mut camp, mut m, _, _) = flat_site();
    let blocks = record(&mut camp, &mut m, 20, None, |_| {});
    assert!(stats(&camp).starts_queue > 10);
    assert!(blocks.iter().all(|b| b.worked == 0), "{blocks:?}");
    assert_periods_are_dwell(&blocks);
}

#[test]
fn a_failed_block_goes_on_to_the_next_in_the_same_tick() {
    let (mut camp, mut m, _) = seeded_queue_builder();
    let id = camp.colonists[0].id;
    let mut failed = None;
    for _ in 0..400 {
        let before = current_block(&camp);
        m.cargo.remove(&id);
        camp.tick(&mut m);
        m.advance();
        if !camp.rt.material_wait.values().any(|items| items.values().any(|workers| workers.contains_key(&id))) {
            continue;
        }
        assert!(!camp.rt.backoff.keys().any(queueable), "a carrier must still be able to take the block");
        failed = before;
        break;
    }
    let failed = failed.expect("placing without the item fails");
    assert_eq!(stats(&camp).bypass.get(&Bypass::Fail), Some(&1));
    assert!(current_block(&camp).is_some_and(|k| k != failed));
}

#[test]
fn queue_holders_all_start_again_in_one_pass() {
    let (mut camp, mut m, _, _) = flat_site();
    for k in 1..5u128 {
        let id = camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
        let i = camp.colonists.len() - 1;
        camp.colonists[i].traits.clear();
        camp.colonists[i].priorities.set(Work::Build, 1);
        m.pos.insert(id, [k as f64 - 2.5, 100.0, 23.5]);
    }
    ticks(&mut camp, &mut m, 60);
    for i in 0..camp.colonists.len() {
        camp.abort(i);
        camp.queue_release(i);
    }
    // Everyone fetches for itself again, from a chest with enough for all.
    m.cargo.clear();
    let chest = m.containers.get_mut(&CHEST).unwrap();
    for part in &camp.orders[0].blueprint.parts {
        *chest.entry(part.item.clone()).or_default() += 4;
    }
    camp.plan(&m);
    let open: Vec<JobKey> = camp
        .rt
        .board
        .iter()
        .filter(|j| queueable(&j.key) && !camp.rt.claims.contains_key(&j.key))
        .map(|j| j.key.clone())
        .collect();
    assert!(open.len() >= camp.colonists.len(), "{open:?}");
    for (i, key) in (0..camp.colonists.len()).zip(open) {
        camp.rt.claims.insert(key.clone(), camp.colonists[i].id);
        camp.colonists[i].queue.push(key);
    }
    assert!(camp.colonists.len() > camp::ASSIGN_PER_PASS);
    camp.rt.replan = false;
    camp.rt.dispatch_now = true;
    ticks(&mut camp, &mut m, 1);
    for c in &camp.colonists {
        let stats = camp.rt.queue_stats.get(&c.id);
        assert!(c.task.is_some(), "{}: {:?} {stats:?}", c.name, c.status);
    }
}

#[test]
fn the_switch_off_drops_a_held_queue() {
    let (mut camp, mut m, _) = seeded_queue_builder();
    let held = camp.colonists[0].queue.clone();
    switch(&mut camp, false);
    assert!(!camp.queue_next(0, &m, 1));
    ticks(&mut camp, &mut m, 1);
    assert!(camp.colonists[0].queue.is_empty());
    let id = camp.colonists[0].id;
    assert!(held
        .iter()
        .all(|k| camp.rt.claims.get(k) != Some(&id) || current_block(&camp).as_ref() == Some(k)));
}

fn ticks(camp: &mut Camp, m: &mut Mock, n: u64) {
    for _ in 0..n {
        camp.tick(m);
        m.advance();
    }
}

fn bill_of(bp: &Blueprint) -> Counts {
    let mut bill = Counts::new();
    for part in &bp.parts {
        *bill.entry(part.item.clone()).or_default() += 1;
    }
    bill
}

fn seeded_queue_builder() -> (Camp, Mock, u32) {
    let (mut camp, mut m, _, order) = flat_site();
    ticks(&mut camp, &mut m, 60);
    assert!((5..=task_queue::QUEUE_LEN).contains(&camp.colonists[0].queue.len()));
    // These interruption cases need both a real queue and other open board work.
    trim_queue(&mut camp, 3);
    // One trip can empty the chest (#341); later blocks in these cases still need stock.
    let bp = &camp.orders.iter().find(|o| o.id == order).unwrap().blueprint;
    m.containers.insert(CHEST, bill_of(bp));
    (camp, m, order)
}

fn trim_queue(camp: &mut Camp, len: usize) {
    while camp.colonists[0].queue.len() > len {
        let key = camp.colonists[0].queue.pop().unwrap();
        assert_eq!(camp.rt.claims.remove(&key), Some(camp.colonists[0].id));
    }
}

fn seed_queue_to(camp: &mut Camp, len: usize) {
    while camp.colonists[0].queue.len() < len {
        let key = open_unclaimed(camp).key;
        camp.rt.claims.insert(key.clone(), camp.colonists[0].id);
        camp.colonists[0].queue.push(key);
    }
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
        let (mut camp, mut m, _) = seeded_queue_builder();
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
    let (mut camp, mut m, _) = seeded_queue_builder();
    let gone = camp.colonists[0].queue[1].clone();
    camp.rt.board.retain(|j| j.key != gone);
    ticks(&mut camp, &mut m, 1);
    assert!(!camp.colonists[0].queue.contains(&gone));
    assert!(!camp.rt.claims.contains_key(&gone));
}

#[test]
fn the_player_removes_a_task_or_moves_it_to_the_front() {
    let (mut camp, _, _) = seeded_queue_builder();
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
    let (camp, mut m, _) = seeded_queue_builder();
    let held = camp.colonists[0].queue.clone();
    let saved = serde_json::to_string(&camp.colonists[0]).unwrap();
    assert!(saved.contains("\"queue\""));
    let mut back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.colonists[0].queue, held);
    // A loaded queue claims its blocks again once the board is planned.
    back.plan(&m);
    ticks(&mut back, &mut m, 2);
    assert!(
        back.colonists[0]
            .queue
            .iter()
            .all(|k| back.rt.claims.get(k) == Some(&back.colonists[0].id))
    );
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
    for on in [true, false, true, false] {
        let (mut camp, mut m, order) = crew(25);
        switch(&mut camp, on);
        let mut times = Vec::with_capacity(3000);
        for _ in 0..3000 {
            let t = std::time::Instant::now();
            camp.tick(&mut m);
            times.push(t.elapsed().as_secs_f64() * 1e6);
            m.advance();
        }
        times.sort_by(f64::total_cmp);
        println!(
            "25 colonists, queue {on}: median {:.1} us, p95 {:.1} us, worst {:.1} us, placed {}",
            times[1500],
            times[2850],
            times[2999],
            standing(&camp, &m, order)
        );
    }
}

/// `n` builders on the one residence order.
fn crew(n: u128) -> (Camp, Mock, u32) {
    let (mut camp, mut m, _, order) = flat_site();
    for k in 1..n {
        let id = camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
        let i = camp.colonists.len() - 1;
        camp.colonists[i].traits.clear();
        camp.colonists[i].priorities.set(Work::Build, 1);
        m.pos
            .insert(id, [(k % 10) as f64 - 4.5, 100.0, 22.5 + (k / 10) as f64]);
    }
    (camp, m, order)
}

/// Blocks `n` builders place in 3000 ticks, summed over six fixed start positions.
fn placed_from_six_starts(n: u128, on: bool) -> usize {
    (0..6u32)
        .map(|start| {
            let (mut camp, mut m, order) = crew(n);
            for pos in m.pos.values_mut() {
                pos[0] += f64::from(start % 3) * 2.0;
                pos[2] += f64::from(start / 3) * 3.0;
            }
            switch(&mut camp, on);
            ticks(&mut camp, &mut m, 3000);
            standing(&camp, &m, order)
        })
        .sum()
}

/// One run swings with who fetches which material, so the totals are compared, with 2% to spare.
fn assert_the_queue_keeps_throughput(n: u128) {
    let (on, off) = (
        placed_from_six_starts(n, true),
        placed_from_six_starts(n, false),
    );
    println!("{n} builders: queue on {on}, queue off {off}");
    assert!(on * 100 >= off * 98, "{n} builders: on {on}, off {off}");
}

#[test]
#[ignore = "measurement"]
fn three_builders_place_as_much_with_the_queue_as_without() {
    assert_the_queue_keeps_throughput(3);
}

#[test]
fn queue_snapshot_captures_progress_and_counters_without_mutating_them() {
    let (mut camp, mut m, _, order) = flat_site();
    ticks(&mut camp, &mut m, 100);
    let session = "0123456789abcdef0123456789abcdef";
    assert!(camp.request_queue_snapshot(order, "bad").is_none());
    let (request, after) = camp.request_queue_snapshot(order, session).unwrap();
    assert!(camp.request_queue_snapshot(order, session).is_none());
    camp.tick(&mut m);
    let before = stats(&camp);
    let snapshot: serde_json::Value = serde_json::from_str(&camp.rt.queue_snapshot_ready.as_ref().unwrap().1).unwrap();
    assert_eq!(snapshot["request_id"], request);
    assert_eq!(snapshot["session"], session);
    assert_eq!(snapshot["after_tick"], after);
    assert_eq!(snapshot["tick"], after + 1);
    assert_eq!(snapshot["camp_tick"], after + 1);
    assert_eq!(snapshot["placed"], standing(&camp, &m, order));
    assert_eq!(snapshot["colonists"][0]["eligible_followups"], before.eligible_followups);
    assert_eq!(snapshot["colonists"][0]["queued_followups"], before.queued_followups);
    assert_eq!(stats(&camp).eligible_followups, before.eligible_followups);
    let captured = camp.rt.queue_snapshot_ready.as_ref().unwrap().1.clone();
    m.advance();
    ticks(&mut camp, &mut m, 100);
    assert_eq!(camp.rt.queue_snapshot_ready.as_ref().unwrap().1, captured);
    assert_eq!(snapshot["tick"], after + 1);
    assert_eq!(snapshot["colonists"][0]["eligible_followups"], before.eligible_followups);
    assert!(camp.request_queue_snapshot(u32::MAX, session).is_none());
    let other = "fedcba9876543210fedcba9876543210";
    let (next, _) = camp.request_queue_snapshot(order, other).unwrap();
    assert_ne!(next, request);
    camp.tick(&mut m);
    let next_snapshot: serde_json::Value = serde_json::from_str(&camp.rt.queue_snapshot_ready.as_ref().unwrap().1).unwrap();
    assert_eq!(next_snapshot["session"], other);
}

#[test]
fn queue_snapshot_rejects_skipped_and_duplicate_ticks() {
    for duplicate in [false, true] {
        let (mut camp, mut m, _, order) = flat_site();
        ticks(&mut camp, &mut m, 5);
        let (id, _) = camp.request_queue_snapshot(order, "0123456789abcdef0123456789abcdef").unwrap();
        if duplicate { m.time -= 1; } else { m.advance(); }
        camp.tick(&mut m);
        let result: serde_json::Value = serde_json::from_str(&camp.rt.queue_snapshot_ready.as_ref().unwrap().1).unwrap();
        assert_eq!(result["request_id"], id);
        assert_eq!(result["status"], "invalid");
    }
}

#[test]
fn queue_snapshot_does_no_capture_without_a_request() {
    let (mut camp, mut m, _, _) = flat_site();
    ticks(&mut camp, &mut m, 200);
    assert_eq!(camp.rt.queue_snapshot_sequence, 0);
    assert!(camp.rt.queue_snapshot_pending.is_none());
    assert!(camp.rt.queue_snapshot_ready.is_none());
}

#[test]
#[ignore = "measurement"]
fn a_crew_of_25_places_as_much_with_the_queue_as_without() {
    assert_the_queue_keeps_throughput(25);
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
fn a_deferred_haul_keeps_the_build_queue_until_dispatch_can_decide() {
    for reachable in [true, false] {
        let (mut camp, mut m, _) = seeded_queue_builder();
        camp.abort(0);
        let id = camp.colonists[0].id;
        let held = camp.colonists[0].queue.clone();
        camp.colonists[0].priorities.set(Work::Haul, 1);
        camp.colonists[0].priorities.set(Work::Build, 3);
        m.cargo.remove(&id);
        m.pos.insert(id, [0.5, 100., 15.5]);
        m.walk_grid = true;
        let at = [4, if reachable { 100 } else { 95 }, 15];
        let key = JobKey::Collect { handle: 67 };
        m.loose.push(Loose { handle: 67, pos: [4.5, f64::from(at[1]), 15.5], item: "minecraft:dirt".into(), count: 1 });
        camp.rt.board.push(jobs::Job { key: key.clone(), at, urgent: false, detail: jobs::Detail::Collect { item: "minecraft:dirt".into() } });
        // Other reach checks used this tick's budget. Drive the real dispatch loop
        // twice, a single tick apart, without forcing the second dispatch.
        camp.rt.reach.begin(m.time);
        {
            let read = reach::reader(&m);
            let mut probe = pathing::Probe::new(&read);
            for x in 0..8 { camp.reach_check(0, &m, m.time, &mut probe, [x, 100, 15]); }
        }
        camp.rt.last_plan = Some(m.time);
        camp.rt.replan = false;
        camp.rt.dispatch_now = true;
        camp.tick(&mut m);
        assert!(camp.colonists[0].task.is_none());
        assert!(camp.rt.reach.route_waits(id));
        assert_eq!(camp.colonists[0].queue, held);
        assert!(held.iter().all(|k| camp.rt.claims.get(k) == Some(&id)));
        assert!(!camp.rt.backoff.contains_key(&key) && !camp.retry_later(id, &key));
        m.advance();
        camp.tick(&mut m);
        assert_eq!(camp.rt.last_dispatch, Some(m.time));
        let chosen = if reachable { key } else { held[0].clone() };
        assert_eq!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(&TaskKind::Job(chosen.clone())));
        assert_eq!(camp.rt.claims.get(&chosen), Some(&id));
        if reachable {
            assert!(held.iter().all(|k| !camp.rt.claims.contains_key(k)));
        }
    }
}

#[test]
fn a_better_priority_work_beats_the_building_queue_and_a_worse_one_does_not() {
    let (mut camp, mut m, _) = seeded_queue_builder();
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
    let (mut camp, m, _) = seeded_queue_builder();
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
            detail: crate::core::jobs::Detail::Patrol,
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

#[test]
fn the_report_line_has_the_parsed_shape() {
    let (mut camp, _, _) = seeded_queue_builder();
    let id = camp.colonists[0].id;
    let stats = camp.rt.queue_stats.get_mut(&id).unwrap();
    stats.bypass.clear();
    stats.bypass.insert(Bypass::Fail, 1);
    stats.bypass.insert(Bypass::EmptyQueue, 2);
    (stats.starts_queue, stats.starts_planner, stats.idle_ticks) = (3, 1, 0);
    (stats.eligible_followups, stats.queued_followups) = (2, 2);
    assert_eq!(
        camp.queue_reports(),
        [
            "foundry: task_queue Ashford: Ada starts_queue=3 starts_planner=1 idle_ticks=0 eligible_followups=2 queued_followups=2 bypass=fail:1,empty_queue:2"
        ]
    );
}

#[test]
fn the_config_lists_the_switch() {
    let (camp, _, _, _) = flat_site();
    let list = camp.rt.rules.list();
    let (_, now, default) = list.iter().find(|(k, _, _)| k == "task_queue").unwrap();
    assert_eq!((now.as_str(), default.as_str()), ("true", "true"));
}

/// Ticks until colonist 0's current block is no longer its task.
fn end_block(camp: &mut Camp, m: &mut Mock) {
    let first = current_block(camp).expect("a block in hand");
    for _ in 0..400 {
        ticks(camp, m, 1);
        if current_block(camp).as_ref() != Some(&first) {
            return;
        }
    }
    panic!("{first:?} never ended");
}

/// A queued builder on the first tick of a block with more queued behind it.
fn at_a_block_start() -> (Camp, Mock, u32) {
    let (mut camp, mut m, order) = seeded_queue_builder();
    end_block(&mut camp, &mut m);
    assert!(current_block(&camp).is_some() && !camp.colonists[0].queue.is_empty());
    trim_queue(&mut camp, 2);
    (camp, m, order)
}

fn open_unclaimed(camp: &Camp) -> crate::core::jobs::Job {
    camp.rt
        .board
        .iter()
        .find(|j| queueable(&j.key) && !camp.rt.claims.contains_key(&j.key))
        .expect("an unheld block on the board")
        .clone()
}

#[test]
fn work_turned_off_frees_the_queue_and_fills_nothing() {
    let (mut camp, mut m, _) = at_a_block_start();
    let id = camp.colonists[0].id;
    let held = camp.colonists[0].queue.clone();
    camp.colonists[0].priorities.set(Work::Build, 0);
    camp.queue_fill(0, &m);
    assert_eq!(camp.colonists[0].queue, held, "nothing added");
    ticks(&mut camp, &mut m, 1);
    assert!(camp.colonists[0].queue.is_empty());
    assert!(held.iter().all(|k| camp.rt.claims.get(k) != Some(&id)));
    camp.queue_fill(0, &m);
    assert!(camp.colonists[0].queue.is_empty(), "off work is not filled");
    let started = stats(&camp).starts_queue;
    ticks(&mut camp, &mut m, 200);
    assert_eq!(current_block(&camp), None);
    assert_eq!(stats(&camp).starts_queue, started);
}

#[test]
fn an_unreachable_block_is_not_queued() {
    let (mut camp, mut m, _) = at_a_block_start();
    m.walk_grid = true;
    camp.queue_release(0);
    let far = open_unclaimed(&camp);
    let at = [far.at[0], 160, far.at[2]];
    camp.rt
        .board
        .iter_mut()
        .filter(|j| j.key == far.key)
        .for_each(|j| j.at = at);
    let read = crate::core::reach::reader(&m);
    let mut probe = crate::core::pathing::Probe::new(&read);
    let now = camp.rt.last_tick.unwrap();
    assert!(!camp.reach_check(0, &m, now, &mut probe, at));
    camp.queue_fill(0, &m);
    assert!(!camp.colonists[0].queue.is_empty());
    assert!(!camp.colonists[0].queue.contains(&far.key));
}

#[test]
fn an_unreachable_or_stale_better_job_does_not_break_the_queue() {
    let (mut camp, mut m, _) = at_a_block_start();
    m.walk_grid = true;
    camp.colonists[0].priorities.set(Work::Build, 3);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    let mut unreachable = haul_job(false);
    unreachable.at = [3, 160, 30];
    camp.rt.board.push(unreachable);
    assert!(!camp.outranked_by_board(0, &m), "nobody can walk there");
    camp.rt.board.pop();
    let mut stale = haul_job(false);
    stale.detail = crate::core::jobs::Detail::Till;
    camp.rt.board.push(stale.clone());
    assert!(!camp.outranked_by_board(0, &m), "nothing left to do there");
    assert!(camp.rt.board.iter().all(|j| j.key != stale.key));
    camp.rt.board.push(haul_job(false));
    assert!(camp.outranked_by_board(0, &m), "a walkable open one does");
}

#[test]
fn a_removed_task_is_not_taken_back_until_it_times_out() {
    let (mut camp, mut m, _) = at_a_block_start();
    let id = camp.colonists[0].id;
    let gone = camp.colonists[0].queue[0].clone();
    assert!(camp.queue_remove(id, 0));
    camp.queue_fill(0, &m);
    assert!(!camp.colonists[0].queue.contains(&gone));
    camp.queue_release(0);
    camp.queue_fill(0, &m);
    assert!(!camp.colonists[0].queue.contains(&gone), "a later refill");
    camp.abort(0);
    camp.queue_release(0);
    assert!(camp.choose(0, &m).is_some_and(|j| j.key != gone));
    for _ in 0..crate::core::task_queue::REMOVED_TICKS + 1 {
        ticks(&mut camp, &mut m, 1);
    }
    assert!(camp.rt.queue_removed.is_empty());
}

#[test]
fn a_due_gear_upgrade_comes_before_the_next_queued_block() {
    let (mut camp, mut m, _) = at_a_block_start();
    let id = camp.colonists[0].id;
    m.containers
        .get_mut(&CHEST)
        .unwrap()
        .insert("minecraft:iron_chestplate".into(), 1);
    let before = stats(&camp);
    let next = camp.colonists[0].queue[0].clone();
    end_block(&mut camp, &mut m);
    let task = camp.colonists[0].task.as_ref().map(|t| t.kind.clone());
    assert_eq!(task, Some(TaskKind::Gear));
    assert_eq!(camp.colonists[0].queue[0], next, "the queue stays claimed");
    assert_eq!(camp.rt.claims.get(&next), Some(&id));
    let after = stats(&camp);
    assert_eq!(after.eligible_followups, before.eligible_followups);
    assert_eq!(after.bypass, before.bypass);
    for _ in 0..600 {
        if current_block(&camp).is_some() {
            break;
        }
        ticks(&mut camp, &mut m, 1);
    }
    assert_eq!(current_block(&camp), Some(next));
    assert_eq!(
        m.equipment(id).get(&Slot::Chest).map(String::as_str),
        Some("minecraft:iron_chestplate")
    );
}

#[test]
fn low_recreation_interrupts_between_blocks() {
    let (mut camp, mut m, _) = at_a_block_start();
    let started = stats(&camp).starts_queue;
    camp.colonists[0].recreation.level = crate::core::recreation::SEEK - 1.0;
    end_block(&mut camp, &mut m);
    assert_eq!(current_block(&camp), None);
    assert!(matches!(
        camp.colonists[0].task.as_ref().map(|t| &t.kind),
        Some(TaskKind::Recreate { .. })
    ));
    assert_eq!(stats(&camp).starts_queue, started);
    assert!(camp.colonists[0].queue.is_empty());
    assert!(
        !camp.rt.claims.keys().any(queueable),
        "{:?}",
        camp.rt.claims
    );
}

#[test]
fn a_prioritized_block_is_next_whether_queued_or_not() {
    for queued in [false, true] {
        let (mut camp, mut m, _) = at_a_block_start();
        let key = if queued {
            seed_queue_to(&mut camp, 4);
            camp.colonists[0].queue[3].clone()
        } else {
            open_unclaimed(&camp).key
        };
        camp.colonists[0].order = Some(camp::DirectOrder::Prioritize(key.clone()));
        end_block(&mut camp, &mut m);
        for _ in 0..400 {
            if current_block(&camp).is_some() {
                break;
            }
            ticks(&mut camp, &mut m, 1);
        }
        assert_eq!(current_block(&camp), Some(key), "queued {queued}");
        assert_eq!(camp.colonists[0].order, None);
    }
}

#[test]
fn a_hungry_builder_with_no_food_still_counts_its_follow_ups() {
    for food in [false, true] {
        let (mut camp, mut m, order) = at_a_block_start();
        let id = camp.colonists[0].id;
        camp.abort(0);
        if food {
            m.containers
                .get_mut(&CHEST)
                .unwrap()
                .insert("minecraft:bread".into(), 4);
        }
        camp.colonists[0].hunger = camp::HUNGRY - 1.0;
        let before = stats(&camp).eligible_followups;
        camp.rt.followups = vec![(id, order, false)];
        let now = camp.rt.last_tick.unwrap();
        camp.queue_follow_ups(&m, now);
        let counted = stats(&camp).eligible_followups - before;
        assert_eq!(counted, u32::from(!food), "food {food}");
    }
}

#[test]
fn eligibility_is_the_same_with_the_queue_on_and_off() {
    for on in [true, false] {
        let (mut camp, mut m, order) = at_a_block_start();
        switch(&mut camp, on);
        let id = camp.colonists[0].id;
        camp.abort(0);
        camp.queue_release(0);
        let others: Vec<usize> = (1..3u128)
            .map(|k| {
                let other = camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
                m.pos.insert(other, [k as f64 - 2.5, 100.0, 22.5]);
                camp.colonists.len() - 1
            })
            .collect();
        if on {
            // Every open block sits in somebody else's queue.
            let open: Vec<JobKey> = camp
                .rt
                .board
                .iter()
                .filter(|j| queueable(&j.key) && !camp.rt.claims.contains_key(&j.key))
                .map(|j| j.key.clone())
                .collect();
            for (n, key) in open.into_iter().enumerate() {
                let i = others[n % others.len()];
                camp.rt.claims.insert(key.clone(), camp.colonists[i].id);
                camp.colonists[i].queue.push(key);
            }
        }
        camp.rt.windowed.clear();
        let before = stats(&camp).eligible_followups;
        camp.rt.followups = vec![(id, order, false)];
        let now = camp.rt.last_tick.unwrap();
        camp.queue_follow_ups(&m, now);
        assert_eq!(stats(&camp).eligible_followups - before, 1, "queue {on}");
    }
}

#[test]
fn blocks_that_cannot_be_queued_do_not_idle_the_builder() {
    let (mut camp, m, order) = at_a_block_start();
    let id = camp.colonists[0].id;
    camp.abort(0);
    camp.queue_release(0);
    let only = open_unclaimed(&camp).key;
    camp.rt.board.retain(|j| j.key == only);
    camp.rt.queue_removed.push((id, only, u64::MAX));
    camp.rt.followups = vec![(id, order, false)];
    let now = camp.rt.last_tick.unwrap();
    camp.queue_follow_ups(&m, now);
    assert!(!camp.colonists[0].queue.is_empty(), "{:?}", stats(&camp));
}

#[test]
fn a_block_whose_material_others_carry_is_neither_queued_nor_backed_off() {
    let (mut camp, mut m, _) = seeded_queue_builder();
    let id = camp.colonists[0].id;
    camp.abort(0);
    let held = camp.colonists[0].queue.clone();
    m.cargo.remove(&id);
    m.containers.get_mut(&CHEST).unwrap().clear();
    let now = camp.rt.last_tick.unwrap();
    assert!(!camp.queue_next(0, &m, now));
    assert!(
        !camp.rt.backoff.keys().any(queueable),
        "{:?}",
        camp.rt.backoff
    );
    assert!(held.iter().all(|k| !camp.rt.claims.contains_key(k)));
}

/// A builder whose queue holds every open block of the order, and an idle second one with stock to fetch.
fn a_hoarded_order() -> (Camp, Mock, u32) {
    let (mut camp, mut m, order) = at_a_block_start();
    let other = camp.recruit(101, "Bo", 0).unwrap();
    camp.colonists[1].traits.clear();
    camp.colonists[1].priorities.set(Work::Build, 1);
    m.pos.insert(other, [1.5, 100.0, 22.5]);
    let chest = m.containers.get_mut(&CHEST).unwrap();
    for part in &camp.orders[0].blueprint.parts {
        *chest.entry(part.item.clone()).or_default() += 4;
    }
    let open: Vec<JobKey> = camp
        .rt
        .board
        .iter()
        .filter(|j| queueable(&j.key) && !camp.rt.claims.contains_key(&j.key))
        .map(|j| j.key.clone())
        .collect();
    for key in open {
        camp.rt.claims.insert(key.clone(), camp.colonists[0].id);
        camp.colonists[0].queue.push(key);
    }
    assert!(camp.colonists[0].queue.len() > 1);
    (camp, m, order)
}

fn transferred(camp: &Camp) -> u32 {
    camp.rt
        .queue_stats
        .values()
        .filter_map(|s| s.bypass.get(&Bypass::Transferred))
        .sum()
}

#[test]
fn an_idle_builder_takes_the_last_queued_block_and_its_claim() {
    let (mut camp, m, order) = a_hoarded_order();
    let before = camp.colonists[0].queue.clone();
    let eligible = stats(&camp).eligible_followups;
    assert!(camp.queue_transfer(1, Some(order), &m));
    let last = before.last().unwrap();
    assert_eq!(camp.colonists[1].queue, [last.clone()]);
    assert_eq!(camp.colonists[0].queue, before[..before.len() - 1]);
    assert_eq!(camp.rt.claims.get(last), Some(&camp.colonists[1].id));
    assert_eq!(stats(&camp).bypass.get(&Bypass::Transferred), Some(&1));
    assert_eq!(stats(&camp).eligible_followups, eligible);
    assert_eq!(transferred(&camp), 1);
}

#[test]
fn a_queues_only_block_is_transferred_when_not_in_progress() {
    let (mut camp, m, order) = a_hoarded_order();
    let front = camp.colonists[0].queue[0].clone();
    let current = current_block(&camp);
    camp.colonists[0].queue.truncate(1);
    camp.rt
        .board
        .retain(|j| j.key == front || Some(&j.key) == current.as_ref());
    assert!(camp.queue_transfer(1, Some(order), &m));
    assert!(camp.colonists[0].queue.is_empty());
    assert_eq!(camp.colonists[1].queue, std::slice::from_ref(&front));
    assert_eq!(camp.rt.claims.get(&front), Some(&camp.colonists[1].id));
}

#[test]
fn the_in_progress_task_is_never_taken() {
    let (mut camp, m, order) = a_hoarded_order();
    let current = current_block(&camp).expect("a block in hand");
    camp.queue_release(0);
    camp.colonists[0].queue.push(current.clone());
    camp.rt.board.retain(|j| j.key == current);
    assert!(!camp.queue_transfer(1, Some(order), &m));
    assert_eq!(camp.rt.claims.get(&current), Some(&camp.colonists[0].id));
    assert!(camp.colonists[1].queue.is_empty());
}

#[test]
fn a_block_the_idle_builder_cannot_supply_is_not_transferred() {
    let (mut camp, mut m, order) = a_hoarded_order();
    m.containers.get_mut(&CHEST).unwrap().clear();
    let before = camp.colonists[0].queue.clone();
    assert!(!camp.queue_transfer(1, Some(order), &m));
    assert_eq!(camp.colonists[0].queue, before);
}

#[test]
fn transfers_leave_every_block_with_one_holder() {
    let (mut camp, mut m, order) = a_hoarded_order();
    let third = camp.recruit(102, "Cy", 0).unwrap();
    camp.colonists[2].traits.clear();
    camp.colonists[2].priorities.set(Work::Build, 1);
    m.pos.insert(third, [2.5, 100.0, 22.5]);
    assert!(camp.queue_transfer(1, Some(order), &m));
    for t in 0..3000 {
        camp.tick(&mut m);
        m.advance();
        let mut held = std::collections::HashSet::new();
        for c in &camp.colonists {
            for k in &c.queue {
                assert!(held.insert(k.clone()), "tick {t}: {k:?} queued twice");
                assert_eq!(camp.rt.claims.get(k), Some(&c.id), "tick {t}: {k:?}");
            }
        }
        for c in &camp.colonists {
            if let Some(TaskKind::Job(k)) = c.task.as_ref().map(|t| &t.kind) {
                assert!(!held.contains(k), "tick {t}: {k:?} queued and worked");
            }
        }
    }
    assert!(transferred(&camp) > 0);
}
