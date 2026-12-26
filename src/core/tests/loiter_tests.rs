//! #671: idle colonists leave building sites, pits and narrow ways, and two do not rest on one spot.

use super::*;
use crate::core::camp::TaskKind;

fn pit(m: &mut Mock, x: i32, z: i32) -> Pos {
    m.blocks.insert([x, 63, z], BlockView::Air);
    [x, 63, z]
}

fn put(m: &mut Mock, camp: &Camp, i: usize, at: Pos) {
    m.pos.insert(camp.colonists[i].id, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5]);
}

fn rest_spot(camp: &Camp, i: usize) -> Pos {
    let task = camp.colonists[i].task.as_ref().expect("a resting task");
    assert_eq!(task.kind, TaskKind::Loiter);
    task.stages[0].at
}

#[test]
fn idle_in_a_pit_goes_to_open_ground() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let at = pit(&mut m, 5, 5);
    put(&mut m, &camp, 0, at);
    let task = camp.plan_loiter(0, &m, 0).expect("a spot out of the pit");
    let spot = task.stages[0].at;
    assert!(standable(&m, spot) && !loiter::narrow(&m, spot) && spot != at);
}

#[test]
fn idle_on_open_ground_stays() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    put(&mut m, &camp, 0, [3, 64, 3]);
    assert!(camp.plan_loiter(0, &m, 0).is_none());
}

#[test]
fn idle_in_a_doorway_moves_out() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    for y in [64, 65] {
        for x in [4, 6] {
            m.blocks.insert([x, y, 5], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    put(&mut m, &camp, 0, [5, 64, 5]);
    let spot = camp.plan_loiter(0, &m, 0).expect("out of the doorway").stages[0].at;
    assert!(!loiter::narrow(&m, spot));
}

#[test]
fn idle_on_a_building_site_moves_off_it() {
    let bp = Blueprint::from_import("residence_1", "medievaloak", include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json")).unwrap();
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let origin = [20, 64, 20];
    let id = camp.add_order(bp, origin, 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    let (min, max) = order.bounds();
    let here = [(min[0] + max[0]) / 2, 64, (min[2] + max[2]) / 2];
    assert!(camp.on_building_site(here));
    put(&mut m, &camp, 0, here);
    let spot = camp.plan_loiter(0, &m, 0).expect("a spot off the site").stages[0].at;
    assert!(!camp.on_building_site(spot));
}

#[test]
fn pushed_out_of_the_pit_it_is_left_alone() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let at = pit(&mut m, 5, 5);
    put(&mut m, &camp, 0, at);
    let spot = camp.plan_loiter(0, &m, 0).unwrap().stages[0].at;
    put(&mut m, &camp, 0, spot);
    assert!(camp.plan_loiter(0, &m, 0).is_none());
}

#[test]
fn two_colonists_do_not_take_one_spot() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    for (i, x) in [(0, 5), (1, 9)] {
        let at = pit(&mut m, x, 5);
        put(&mut m, &camp, i, at);
    }
    let first = camp.plan_loiter(0, &m, 0).unwrap();
    camp.colonists[0].task = Some(first);
    let a = rest_spot(&camp, 0);
    let second = camp.plan_loiter(1, &m, 0).unwrap().stages[0].at;
    assert!(dist2([a[0] as f64 + 0.5, a[1] as f64, a[2] as f64 + 0.5], second) >= 4.0, "{a:?} and {second:?} are too close");
}

#[test]
fn dispatch_sends_the_idle_one_out_of_the_pit() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let at = pit(&mut m, 5, 5);
    put(&mut m, &camp, 0, at);
    assert!(run(&mut camp, &mut m, 200, |c, _| c.colonists[0].task.as_ref().is_some_and(|t| t.kind == TaskKind::Loiter)));
}

#[test]
fn a_trapped_colonist_is_left_to_the_escape_logic() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let at = pit(&mut m, 5, 5);
    put(&mut m, &camp, 0, at);
    let id = camp.colonists[0].id;
    camp.rt.escape.cases.insert(id, crate::core::escape::Case { first: 0, step: crate::core::escape::Step::Own, last: 0, marks: Vec::new() });
    assert!(camp.plan_loiter(0, &m, 0).is_none());
}

#[test]
fn a_colonist_that_cannot_climb_out_is_left_to_the_escape_logic() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    m.blocks.insert([5, 62, 5], BlockView::Air);
    m.blocks.insert([5, 63, 5], BlockView::Air);
    put(&mut m, &camp, 0, [5, 62, 5]);
    assert!(camp.plan_loiter(0, &m, 0).is_none());
}

/// A colonist on a resting task, and a dropped stack for it to haul.
fn resting_with_work(m: &mut Mock) -> Camp {
    let mut camp = camp_with(1, m);
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [0.5, 64.0, 0.5]);
    m.loose.push(Loose { handle: 61, item: "minecraft:stone".into(), count: 3, pos: [3.5, 64.0, 0.5] });
    let mut board = Vec::new();
    camp.plan_collecting(m, &mut board);
    camp.rt.board = board;
    camp.rt.last_plan = Some(m.time);
    camp.rt.replan = false;
    camp.rt.dispatch_now = true;
    let mut rest = crate::core::jobs::Stage::new([0, 64, 3], crate::core::jobs::Action::Watch);
    rest.dwell = crate::core::loiter::REST_TICKS;
    camp.colonists[0].task = Some(crate::core::camp::Task::new(TaskKind::Loiter, vec![rest], vec![], m.time));
    camp
}

fn kind(camp: &Camp) -> Option<TaskKind> {
    camp.colonists[0].task.as_ref().map(|t| t.kind.clone())
}

#[test]
fn a_resting_colonist_takes_open_work_at_once() {
    let mut m = Mock::default();
    let mut camp = resting_with_work(&mut m);
    camp.tick(&mut m);
    assert!(matches!(kind(&camp), Some(TaskKind::Job(_))), "{:?}", kind(&camp));
}

#[test]
fn a_hurt_colonists_retreat_is_not_ended_for_work() {
    let mut m = Mock::default();
    let mut camp = resting_with_work(&mut m);
    camp.colonists[0].task.as_mut().unwrap().stages[0].dwell = 0;
    camp.tick(&mut m);
    assert_eq!(kind(&camp), Some(TaskKind::Loiter));
}

#[test]
fn a_resting_colonist_walks_out_of_the_pit_before_it_takes_work() {
    let mut m = Mock::default();
    let mut camp = resting_with_work(&mut m);
    let at = pit(&mut m, 0, 0);
    put(&mut m, &camp, 0, at);
    camp.tick(&mut m);
    assert_eq!(kind(&camp), Some(TaskKind::Loiter));
}
