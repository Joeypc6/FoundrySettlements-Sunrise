//! NET8: builders wire the roads and the huts' terminals with infrastructure cable.

use super::net_stock_tests::raise_terminal;
use super::*;
use crate::core::construction::{Kind, Stage as BuildStage};
use crate::core::net_cable::{self, CABLE_BLOCK};
use crate::core::net_road::{CableEnd, Ground, route};
use std::collections::BTreeSet;

const STATION: Pos = [20, 64, 20];
const TERMINAL: Pos = [4, 64, 8];
const END: Pos = [4, 63, 8];
const PLANKS: &str = "minecraft:oak_planks";
const NO_CABLE: &str = "The builders need infrastructure cable to wire the roads.";

fn road(x: i32) -> Pos {
    [x, 63, 4]
}

fn under(p: Pos) -> Pos {
    [p[0], p[1] - 1, p[2]]
}

fn planks(cells: &[Pos]) -> Blueprint {
    let part = |at: &Pos| blueprint::Part {
        at: *at,
        block: PLANKS.into(),
        item: PLANKS.into(),
        facing: None,
        props: Vec::new(),
    };
    Blueprint {
        name: "floor".into(),
        parts: cells.iter().map(part).collect(),
        style: None,
        graves: Vec::new(),
        volume: None,
    }
}

/// A networked colony with one builder, a road of six blocks and one hut with a terminal beside it.
fn wired(cable: u32) -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Build,
        tier: 1,
        origin: STATION,
        rot: 0,
        station: STATION,
        upgrading: None,
        style: None,
        building: String::new(),
    });
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    raise_terminal(&mut camp, &mut m, STATION, TERMINAL);
    for x in 0..=5 {
        block(&mut m, road(x), "minecraft:dirt_path");
    }
    if cable > 0 {
        stock(&mut m, CABLE_BLOCK, cable);
    }
    (camp, m)
}

fn is_cable(m: &Mock, p: Pos) -> bool {
    m.block(p).id() == Some(CABLE_BLOCK)
}

fn wired_up(m: &Mock) -> bool {
    is_cable(m, END) && (0..=5).all(|x| is_cable(m, under(road(x))))
}

fn standing(m: &Mock) -> BTreeSet<Pos> {
    m.blocks
        .keys()
        .copied()
        .filter(|&p| is_cable(m, p))
        .collect()
}

#[test]
fn all_buildings_end_in_one_connected_component() {
    let roads: BTreeSet<Pos> = (0..=20).map(|x| [x, 0, 0]).collect();
    let buildings: [Pos; 3] = [[3, 0, 5], [10, 0, -4], [18, 0, 7]];
    let targets: BTreeSet<Pos> = roads.iter().copied().chain(buildings).collect();
    // A wall with one gap lies across the way to two of the buildings.
    let wall = |p: Pos| p[2] == 3 && p[0] != 7;
    let run = route(
        [0, 0, 0],
        &targets,
        |p| p[1] == 0 && !wall(p),
        |p| if roads.contains(&p) { 1 } else { 4 },
    );
    let cells: BTreeSet<Pos> = run.iter().copied().collect();
    assert!(targets.iter().all(|p| cells.contains(p)));
    assert_eq!(net_cable::components(&cells).len(), 1);
    assert!(!cells.iter().any(|&p| wall(p)));
    for i in 1..run.len() {
        let touches = |q: &Pos| (0..3).map(|k| (q[k] - run[i][k]).abs()).sum::<i32>() == 1;
        assert!(run[..i].iter().any(touches), "cell {i} is laid in the air");
    }
}

#[test]
fn a_target_nothing_reaches_is_left_out() {
    let targets = BTreeSet::from([[3, 0, 0], [0, 5, 0]]);
    let run = route([0, 0, 0], &targets, |p| p[1] == 0, |_| 1);
    assert!(run.contains(&[3, 0, 0]));
    assert!(!run.contains(&[0, 5, 0]));
}

#[test]
fn a_cable_never_goes_through_what_is_built_or_not_the_colonys() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let at = |x: i32| [x, 62, 0];
    m.containers.insert(at(1), Counts::new());
    block(&mut m, [2, 62, 1], "minecraft:water");
    block(&mut m, at(4), PLANKS);
    m.foreign_storage.push(at(6));
    camp.add_zone(ZoneKind::Restricted, at(8), at(8)).unwrap();
    camp.add_order(planks(&[[0, 0, 0]]), at(10), 0, None)
        .unwrap();
    m.blocks.insert([12, 63, 0], BlockView::Air);
    // A stone wall above ground with a slab on it, which makes its top a "road".
    let wall = [16, 64, 0];
    block(&mut m, wall, "minecraft:stone");
    block(&mut m, [16, 65, 0], "minecraft:stone_slab");
    let ground = Ground::new(&camp, &m, &[]);
    assert!(ground.open(at(14)));
    for (x, why) in [
        (1, "a container"),
        (2, "beside water"),
        (4, "a player's block"),
        (5, "beside another claim"),
        (6, "another claim"),
        (8, "a restricted zone"),
        (10, "a blueprint block"),
        (12, "nothing over it"),
    ] {
        assert!(!ground.open(at(x)), "{why}");
    }
    assert!(!ground.open(wall), "a wall with a slab on it");
    // Under a terminal the floor block itself gives way, but a container never does.
    let ground = Ground::new(&camp, &m, &[at(4), at(1)]);
    assert!(ground.open(at(4)));
    assert!(!ground.open(at(1)));
}

#[test]
fn a_builder_wires_the_road_and_branches_to_the_terminal() {
    let (mut camp, mut m) = wired(20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
    assert_eq!(net_cable::components(&standing(&m)).len(), 1);
    assert_eq!(total(&m, CABLE_BLOCK), 20, "every block came from stock");
    assert!((0..=5).all(|x| m.block(road(x)).id() == Some("minecraft:dirt_path")));
    assert_eq!(
        camp.road_cable.ends,
        vec![CableEnd {
            cell: END,
            was: "minecraft:dirt".into(),
            hut: 1
        }]
    );
    assert!(
        standing(&m)
            .iter()
            .all(|p| camp.road_cable.cells.contains(p))
    );
}

#[test]
fn missing_cable_blocks_the_work_with_a_reason_until_stock_has_it() {
    let (mut camp, mut m) = wired(0);
    let waiting = |c: &Camp| {
        c.rt.backoff.iter().any(|(key, (_, why))| {
            matches!(key, JobKey::Cable { .. }) && *why == Reason::WaitingFor(CABLE_BLOCK.into())
        })
    };
    assert!(run(&mut camp, &mut m, 2000, |c, _| waiting(c)));
    assert!(standing(&m).is_empty());
    assert!(camp.rt.notices.iter().any(|l| l.to_english() == NO_CABLE));
    stock(&mut m, CABLE_BLOCK, 20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
}

#[test]
fn a_cable_job_without_cable_does_not_hold_up_building() {
    let (mut camp, mut m) = wired(0);
    stock(&mut m, PLANKS, 8);
    let order = camp.add_order(planks(&[[0, 0, 0], [1, 0, 0]]), [1, 64, 12], 0, None).unwrap();
    let done = |c: &Camp| c.orders.iter().any(|o| o.id == order && o.done);
    let tried = |c: &Camp| c.rt.backoff.keys().any(|k| matches!(k, JobKey::Cable { .. }));
    assert!(run(&mut camp, &mut m, 2000, |c, _| done(c) || tried(c)));
    assert!(done(&camp) && !tried(&camp), "the planks go in before any cable job is tried");
    assert!(run(&mut camp, &mut m, 2000, |c, _| tried(c)), "with nothing else to do it says what it waits for");
    stock(&mut m, CABLE_BLOCK, 20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
}

#[test]
fn a_cable_job_without_cable_does_not_keep_a_load_in_the_pack() {
    const SAPLING: &str = "minecraft:oak_sapling";
    let (mut camp, mut m) = wired(0);
    let tried = |c: &Camp| c.rt.backoff.keys().any(|k| matches!(k, JobKey::Cable { .. }));
    assert!(run(&mut camp, &mut m, 2000, |c, _| tried(c)));
    camp.rt.backoff.clear();
    m.cargo.entry(camp.colonists[0].id).or_default().insert(SAPLING.into(), 7);
    let stored = |m: &Mock| m.containers.get(&STOCK).and_then(|c| c.get(SAPLING)) == Some(&7);
    assert!(run(&mut camp, &mut m, 2000, |c, m| stored(m) || tried(c)));
    assert!(stored(&m), "the load goes to storage before the cable job is tried again");
}

#[test]
fn the_run_resumes_after_a_reload_and_old_saves_load() {
    let (mut camp, mut m) = wired(20);
    assert!(run(&mut camp, &mut m, 8000, |c, _| c
        .road_cable
        .cells
        .len()
        >= 2));
    let saved = crate::core::camp::encode(&camp);
    let mut old: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert!(old.as_object_mut().unwrap().remove("road_cable").is_some());
    let old = crate::core::camp::decode(&old.to_string()).unwrap();
    assert!(old.road_cable.is_empty());

    let mut back = crate::core::camp::decode(&saved).unwrap();
    assert_eq!(back.road_cable, camp.road_cable);
    back.rt.stockpiles = vec![STOCK];
    raise_terminal(&mut back, &mut m, STATION, TERMINAL);
    assert!(run(&mut back, &mut m, 8000, |_, m| wired_up(m)));
    assert_eq!(total(&m, CABLE_BLOCK), 20, "nothing is doubled or lost");
}

#[test]
fn a_moved_terminal_gets_a_new_branch_and_its_floor_back() {
    let (mut camp, mut m) = wired(20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
    let moved = [2, 63, 8];
    m.blocks.remove(&TERMINAL);
    raise_terminal(&mut camp, &mut m, STATION, [2, 64, 8]);
    assert!(run(&mut camp, &mut m, 8000, |_, m| is_cable(m, moved)
        && m.block(END).id() == Some("minecraft:dirt")));
    assert_eq!(total(&m, CABLE_BLOCK), 20, "the old end goes back to stock");
    assert!(!camp.road_cable.cells.contains(&END));
    assert_eq!(
        camp.road_cable
            .ends
            .iter()
            .map(|e| e.cell)
            .collect::<Vec<_>>(),
        vec![moved]
    );
}

#[test]
fn the_colonys_cable_counts_as_the_blueprints_floor_block() {
    let (mut camp, mut m) = wired(20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
    let order = camp.add_order(planks(&[[0, 0, 0]]), END, 0, None).unwrap();
    let done = |c: &Camp| c.orders.iter().any(|o| o.id == order && o.done);
    assert!(run(&mut camp, &mut m, 400, |c, _| done(c)));
    assert!(is_cable(&m, END));
}

#[test]
fn deconstructing_over_the_cable_gives_it_back() {
    let (mut camp, mut m) = wired(20);
    assert!(run(&mut camp, &mut m, 8000, |_, m| wired_up(m)));
    let origin = [3, 64, 8];
    let order = camp
        .add_order(planks(&[[0, 0, 0], [1, 0, 0]]), origin, 0, None)
        .unwrap();
    block(&mut m, origin, PLANKS);
    block(&mut m, TERMINAL, PLANKS);
    for o in &mut camp.orders {
        if o.id == order {
            o.kind = Kind::Remove;
            o.stage = BuildStage::Remove;
        }
    }
    assert!(run(&mut camp, &mut m, 8000, |_, m| !is_cable(m, END)));
    assert_eq!(total(&m, CABLE_BLOCK), 20, "the cable is carried, not lost");
}

#[test]
fn a_cut_off_terminal_does_not_stop_the_rest() {
    let (mut camp, mut m) = wired(20);
    // A second hut whose terminal sorts first and stands on a floor with water under it.
    let (station, terminal) = ([-20, 64, -20], [-9, 64, 0]);
    let mut second = camp.workplaces[0].clone();
    second.id = 2;
    second.origin = station;
    second.station = station;
    camp.workplaces.push(second);
    raise_terminal(&mut camp, &mut m, station, terminal);
    let end = under(terminal);
    for d in [[2, 0, 0], [-2, 0, 0], [0, 0, 2], [0, 0, -2], [0, -2, 0]] {
        let p = [end[0] + d[0], end[1] + d[1], end[2] + d[2]];
        block(&mut m, p, "minecraft:water");
    }
    assert!(camp.cable_ends()[0] == end);
    assert!(
        run(&mut camp, &mut m, 8000, |_, m| wired_up(m)),
        "the roads and the other hut were not wired: {:?}",
        standing(&m)
    );
}
