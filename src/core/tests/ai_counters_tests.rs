//! #680: the behaviour counters count what they name, and only while they are on.

use super::*;
use crate::core::ai_counters::{Counts as Ai, STUCK_LIMIT};
use crate::core::camp::{Task, TaskKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};

fn on(n: usize, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    camp.set_ai_counters(true);
    camp
}

fn counts(camp: &Camp, i: usize) -> Ai {
    camp.ai
        .as_ref()
        .expect("counters on")
        .counts(camp.colonists[i].id)
}

fn sample(camp: &mut Camp, m: &Mock, from: u64, to: u64) {
    for now in from..to {
        camp.sample_ai(m, now);
    }
}

fn task(camp: &mut Camp, kind: TaskKind, at: Pos, action: Action) {
    camp.colonists[0].task = Some(Task::new(kind, vec![Stage::new(at, action)], vec![], 0));
}

#[test]
fn nothing_is_counted_until_someone_turns_it_on() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hunger = 10.0;
    stock(&mut m, "minecraft:bread", 8);
    run(&mut camp, &mut m, 60, |_, _| false);
    assert!(camp.ai.is_none());
    assert_eq!(camp.ai_report().len(), 1);
    assert_eq!(
        camp.ai_report()[0].key,
        "message.foundry_settlements.ai_off"
    );

    camp.set_ai_counters(true);
    camp.tick(&mut m);
    assert_eq!(camp.ai.as_ref().unwrap().ticks, 1, "a tick samples once");
    camp.set_ai_counters(false);
    assert!(camp.ai.is_none());
}

#[test]
fn hungry_time_counts_only_with_food_in_reach_and_keeps_the_longest_run() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].hunger = 20.0;
    sample(&mut camp, &m, 0, 5);
    assert_eq!(counts(&camp, 0).hungry_ticks, 0, "the camp has no food");

    stock(&mut m, "minecraft:bread", 8);
    sample(&mut camp, &m, 5, 8);
    camp.colonists[0].hunger = 100.0;
    sample(&mut camp, &m, 8, 9);
    camp.colonists[0].hunger = 20.0;
    sample(&mut camp, &m, 9, 11);
    let n = counts(&camp, 0);
    assert_eq!((n.hungry_ticks, n.hungry_longest), (5, 3));
}

#[test]
fn tired_time_counts_at_night_while_a_bed_is_free() {
    let mut m = Mock::default();
    let mut camp = on(2, &mut m);
    let bed: Pos = [3, 64, 0];
    camp.rt.beds = vec![bed];
    camp.rt.home_beds = vec![bed];
    sample(&mut camp, &m, 0, 3);
    assert_eq!(counts(&camp, 0).tired_ticks, 0, "daytime");

    m.night = true;
    m.day_time = Some(14_000);
    sample(&mut camp, &m, 3, 7);
    assert_eq!(counts(&camp, 0).tired_longest, 4);
    camp.colonists[0].asleep = true;
    sample(&mut camp, &m, 7, 9);
    assert_eq!(
        counts(&camp, 0).tired_ticks,
        4,
        "asleep is not tired and awake"
    );
    // The only bed is taken: the other has none to go to.
    camp.colonists[0].bed = Some(bed);
    let before = counts(&camp, 1).tired_ticks;
    sample(&mut camp, &m, 9, 12);
    assert_eq!(counts(&camp, 1).tired_ticks, before);
}

#[test]
fn idle_time_counts_only_with_work_the_colonist_could_take() {
    let mut m = Mock::default();
    let mut camp = on(2, &mut m);
    sample(&mut camp, &m, 0, 3);
    let n = counts(&camp, 0);
    assert_eq!((n.work_ticks, n.idle_ticks), (3, 0), "nothing on the board");

    let at: Pos = [2, 63, 0];
    let key = JobKey::Till { pos: at };
    camp.rt.board = vec![Job {
        key: key.clone(),
        at,
        urgent: false,
        detail: Detail::Till,
    }];
    sample(&mut camp, &m, 3, 5);
    assert_eq!(counts(&camp, 0).idle_ticks, 2);

    camp.rt.claims.insert(key, camp.colonists[1].id);
    sample(&mut camp, &m, 5, 8);
    assert_eq!(counts(&camp, 0).idle_ticks, 2, "somebody else holds it");
}

#[test]
fn a_block_nobody_has_the_material_for_is_not_open_work() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    let at: Pos = [2, 64, 0];
    let item = "foundry_settlements:shingles";
    camp.rt.board = vec![Job {
        key: JobKey::Place { order: 1, part: 0 },
        at,
        urgent: false,
        detail: Detail::Place {
            pos: at,
            item: item.into(),
            block: item.into(),
            yaw: None,
            stand: at,
            props: vec![],
        },
    }];
    sample(&mut camp, &m, 0, 3);
    assert_eq!(counts(&camp, 0).idle_ticks, 3, "it could look for the block");

    let id = camp.colonists[0].id;
    let waiting = camp.rt.material_wait.entry(1).or_default();
    waiting.entry(item.into()).or_default().insert(id, 1_000);
    sample(&mut camp, &m, 3, 6);
    let n = counts(&camp, 0);
    assert_eq!(
        (n.work_ticks, n.idle_ticks, n.held_up_ticks),
        (6, 3, 3),
        "it waits for shingles, and the table says so"
    );
    let report: Vec<String> = camp.ai_report().iter().map(|l| l.to_english()).collect();
    assert!(
        report.iter().any(|l| l == "held up 3 ticks by Place at [2, 64, 0]: waits for foundry_settlements:shingles"),
        "{report:?}"
    );
}

#[test]
fn a_walk_that_gets_nowhere_is_stuck_once_even_across_retries() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    let far: Pos = [30, 64, 0];
    task(&mut camp, TaskKind::Order, far, Action::Hold);
    sample(&mut camp, &m, 0, 160);
    camp.colonists[0].task = None;
    sample(&mut camp, &m, 160, 360);
    task(&mut camp, TaskKind::Order, far, Action::Hold);
    sample(&mut camp, &m, 360, STUCK_LIMIT + 1);
    assert_eq!(counts(&camp, 0).stuck, 0, "20 seconds are not over");
    sample(&mut camp, &m, STUCK_LIMIT + 1, STUCK_LIMIT + 200);
    assert_eq!(counts(&camp, 0).stuck, 1);
}

#[test]
fn a_walk_that_keeps_gaining_ground_is_not_stuck() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    let id = camp.colonists[0].id;
    task(&mut camp, TaskKind::Order, [300, 64, 0], Action::Hold);
    for now in 0..1200 {
        m.pos.insert(id, [(now / 100) as f64 * 2.0, 64.0, 0.0]);
        camp.sample_ai(&m, now);
    }
    assert_eq!(counts(&camp, 0).stuck, 0);
}

#[test]
fn pauses_between_two_blocks_in_reach_are_measured_and_walks_are_not() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    let id = camp.colonists[0].id;
    let next: Pos = [1, 64, 0];
    camp.ai.as_mut().unwrap().block_done(id, 10);
    task(
        &mut camp,
        TaskKind::Job(JobKey::Clear {
            order: 1,
            pos: next,
        }),
        next,
        Action::Break {
            pos: next,
            tool: None,
        },
    );
    sample(&mut camp, &m, 10, 13);
    camp.colonists[0].task.as_mut().unwrap().worked = 100;
    sample(&mut camp, &m, 13, 16);
    let n = counts(&camp, 0);
    assert_eq!(
        (n.pauses, n.pause_ticks, n.pause_max),
        (1, 2, 2),
        "ticks 11 and 12 did no work"
    );

    let far: Pos = [40, 64, 0];
    camp.ai.as_mut().unwrap().block_done(id, 20);
    task(
        &mut camp,
        TaskKind::Job(JobKey::Clear { order: 1, pos: far }),
        far,
        Action::Break {
            pos: far,
            tool: None,
        },
    );
    sample(&mut camp, &m, 21, 25);
    assert_eq!(counts(&camp, 0).pauses, 1, "it had to walk there");
}

#[test]
fn a_failed_walk_counts_as_no_path_and_a_lost_chase_as_a_lost_fight() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    let id = camp.colonists[0].id;
    m.frozen.push(id);
    camp.report_failure(0, None, &Reason::WaitingFor("minecraft:dirt".into()));
    assert_eq!(counts(&camp, 0).no_paths, 0);
    camp.report_failure(0, None, &Reason::NoPath);
    assert_eq!(counts(&camp, 0).no_paths, 1);
    camp.give_up_chase(0, &mut m, 7, [5.0, 64.0, 5.0], 1);
    assert_eq!(counts(&camp, 0).lost_fights, 1);
}

#[test]
fn a_colonist_the_camp_moves_counts_as_a_rescue() {
    let (mut camp, mut m, id) = frozen_builder();
    camp.set_ai_counters(true);
    m.path_ends.insert(id, [2.5, 64.0, 39.5]);
    assert!(run(&mut camp, &mut m, 400, |_, m| !m.placed.is_empty()));
    assert_eq!(counts(&camp, 0).rescues, 1);
}

#[test]
fn the_table_has_a_row_per_colonist_and_names_the_broken_limits() {
    let mut m = Mock::default();
    let mut camp = on(2, &mut m);
    assert_eq!(
        camp.ai_report().len(),
        5,
        "header, columns, two colonists, all: nothing sampled, no verdict"
    );

    sample(&mut camp, &m, 0, 1);
    assert_eq!(
        camp.ai_report().last().unwrap().key,
        "message.foundry_settlements.ai_limits_met"
    );

    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[1].hunger = 20.0;
    stock(&mut m, "minecraft:bread", 8);
    sample(&mut camp, &m, 1, 603);
    let report = camp.ai_report();
    assert!(report[3].to_english().starts_with("C1 | "), "{}", report[3]);
    assert!(
        report[3].to_english().contains(" 602/602 "),
        "{}",
        report[3]
    );
    assert_eq!(
        report.last().unwrap().to_english(),
        "Limits broken: hungry too long"
    );
}

#[test]
fn the_camp_row_keeps_the_counts_of_a_colonist_that_is_gone() {
    let mut m = Mock::default();
    let mut camp = on(2, &mut m);
    camp.report_failure(1, None, &Reason::NoPath);
    camp.colonists.remove(1);
    let all = camp.ai_report()[3].to_english();
    assert!(all.starts_with("All | 0.0 | 0.0 | 1 | "), "{all}");
}

#[test]
fn a_broken_limit_is_noted_and_the_counts_survive_a_save() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, "minecraft:bread", 8);
    camp.colonists[0].hunger = 20.0;
    sample(&mut camp, &m, 0, 700);
    let notes = camp.ai_breaches();
    let hungry = notes.iter().filter(|l| l.to_string().contains("hungry 601 ticks")).count();
    assert_eq!(hungry, 1, "one note per run: {notes:?}");

    let saved = serde_json::to_string(&camp).unwrap();
    let camp: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(counts(&camp, 0).hungry_longest, 700);
    assert_eq!(camp.ai_breaches().len(), notes.len());
    assert!(camp.ai_report().iter().any(|l| l.to_english().contains("before the restart")), "still on after a load is said");
}

/// The first colonist sent to fill the cell it stands in.
fn in_its_own_way(camp: &mut Camp) {
    let item = "minecraft:stone".to_owned();
    let action = Action::Place { pos: [0, 64, 0], item: item.clone(), block: item, yaw: None, props: Vec::new() };
    task(camp, TaskKind::Job(JobKey::Place { order: 1, part: 0 }), [0, 64, 0], action);
}

#[test]
fn standing_in_its_own_way_is_a_pause_even_when_the_job_is_dropped() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    in_its_own_way(&mut camp);
    sample(&mut camp, &m, 1, 21);
    camp.colonists[0].task = None;
    sample(&mut camp, &m, 21, 22);
    let n = counts(&camp, 0);
    assert_eq!((n.pauses, n.pause_max, n.stuck), (1, 20, 0));
    assert!(camp.ai_breaches().iter().any(|l| l.to_english().contains("own way")));
}

#[test]
fn standing_at_its_spot_unable_to_work_counts_as_stuck() {
    let mut m = Mock::default();
    let mut camp = on(1, &mut m);
    in_its_own_way(&mut camp);
    sample(&mut camp, &m, 1, 60);
    assert_eq!(counts(&camp, 0).stuck, 1);
}

#[test]
fn counters_saved_without_the_newer_fields_still_load() {
    let old: crate::core::ai_counters::AiCounters = serde_json::from_str("{\"watch\":{}}").unwrap();
    assert_eq!(old.ticks, 0);
}
