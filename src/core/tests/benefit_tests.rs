use super::*;
use crate::core::jobs::{Job, JobKey};
use crate::core::power_machines::ELECTRIC_FURNACE;

const GLASS: &str = "minecraft:glass";
const LOG: &str = "minecraft:oak_log";
const MACHINE: Pos = [9, 64, 8];

/// Has the colonist run the unload job for a furnace of `block` holding glass.
fn unload(block: &str) -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Smith, 1);
    for x in 0..=20 {
        for z in 0..=20 {
            m.blocks.insert(
                [x, 63, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.smelters = vec![MACHINE];
    camp.rt.powered_furnaces = vec![MACHINE];
    m.blocks.insert(
        MACHINE,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers
        .insert(MACHINE, Counts::from([(GLASS.into(), 8)]));
    let mut board: Vec<Job> = Vec::new();
    camp.plan_professions(&m, &mut board);
    let job = board
        .iter()
        .find(|j| matches!(j.key, JobKey::SmeltUnload { .. }))
        .unwrap()
        .clone();
    let task = camp.stage_job(0, &job, &m, 0).unwrap();
    camp.colonists[0].task = Some(task);
    assert!(
        camp.recent.collected.is_none(),
        "planning is not collecting"
    );
    assert!(run(&mut camp, &mut m, 1000, |_, m| m.containers[&MACHINE]
        .get(GLASS)
        .copied()
        .unwrap_or(0)
        == 0));
    (camp, m)
}

#[test]
fn the_collector_of_an_electric_furnace_output_is_reported() {
    let (camp, _) = unload(ELECTRIC_FURNACE);
    let seen = camp.recent.collected.as_ref().unwrap();
    assert_eq!(
        (seen.by.as_str(), seen.item.as_str(), seen.pos),
        (camp.colonists[0].name.as_str(), GLASS, MACHINE)
    );
}

#[test]
fn an_ordinary_furnace_output_is_not_reported() {
    let (camp, _) = unload("minecraft:furnace");
    assert!(camp.recent.collected.is_none());
}

fn haul_fixture(walled: bool) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.walk_grid = true;
    m.containers.remove(&STOCK);
    for p in [[4, 64, 0], [-8, 64, 0]] {
        m.containers.insert(p, Counts::new());
        camp.add_zone(ZoneKind::Stockpile, p, p).unwrap();
    }
    if walled {
        for z in -7..=7 {
            for y in 64..=66 {
                m.blocks.insert(
                    [2, y, z],
                    BlockView::Block {
                        id: "minecraft:stone".into(),
                        mature: false,
                    },
                );
            }
        }
    }
    add(m.cargo.entry(id).or_default(), LOG, 3);
    camp.plan(&m);
    (m, camp)
}

#[test]
fn only_a_haul_that_beat_the_nearest_store_is_reported() {
    let (mut m, mut camp) = haul_fixture(true);
    let name = camp.colonists[0].name.clone();
    assert!(camp.recent.haul.is_none(), "nothing is stored yet");
    assert!(run(&mut camp, &mut m, 1000, |c, _| c.recent.haul.is_some()));
    let haul = camp.recent.haul.as_ref().unwrap();
    assert_eq!(
        (haul.by.as_str(), haul.item.as_str(), haul.pos),
        (name.as_str(), LOG, [-8, 64, 0])
    );

    let (mut m, mut camp) = haul_fixture(false);
    assert!(run(&mut camp, &mut m, 1000, |_, m| total(m, LOG) == 3
        && m.containers[&[4, 64, 0]].get(LOG) == Some(&3)));
    assert!(camp.recent.haul.is_none());
}

const SAND: &str = "minecraft:sand";
const CROP: Pos = [3, 64, 12];

/// A smith who also farms, an order for eight glass, and a ripe crop that appears once the smelting job is taken.
fn glass_order(powered: bool) -> (Camp, Mock) {
    use crate::core::blueprint::{Blueprint, Part};
    use crate::core::craft_permission::{Answer, Candidate, Station};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for work in Work::ALL {
        camp.colonists[0].priorities.set(work, 0);
    }
    camp.colonists[0].priorities.set(Work::Smith, 1);
    camp.colonists[0].priorities.set(Work::Farm, 2);
    camp.colonists[0].priorities.set(Work::Build, 3);
    camp.research.grant("Metallurgy");
    for x in 0..=20 {
        for z in 0..=20 {
            m.blocks.insert([x, 63, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    m.blocks.insert(MACHINE, BlockView::Block { id: ELECTRIC_FURNACE.into(), mature: false });
    m.containers.insert(MACHINE, Counts::new());
    stock(&mut m, SAND, 8);
    let recipe = Recipe { inputs: vec![(SAND.into(), 1)], output: GLASS.into(), count: 1, execution: None };
    m.making = vec![Candidate { recipe, station: Station::Furnace }];
    let parts = (0..8).map(|x| Part { at: [x, 0, 0], block: GLASS.into(), item: GLASS.into(), facing: None, props: Vec::new() }).collect();
    let wall = Blueprint { name: "wall".into(), parts, style: None, graves: Vec::new(), volume: None };
    camp.place_order(wall, [4, 64, 4], 0, None, &[], None).unwrap();
    camp.tick(&mut m);
    camp.answer_craft(GLASS, Some(Answer::Allowed));
    if powered {
        camp.rt.powered_furnaces = vec![MACHINE];
    }
    assert!(run(&mut camp, &mut m, 1000, |c, _| smelting(c)), "{}", camp.colonists[0].status);
    assert_eq!(camp.rt.reserved.get(&(STOCK, SAND.to_owned())), Some(&8));
    m.blocks.insert([CROP[0], 63, CROP[2]], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    m.blocks.insert(CROP, BlockView::Block { id: "minecraft:wheat".into(), mature: true });
    camp.add_zone(ZoneKind::Farm, [CROP[0], 63, CROP[2]], CROP).unwrap();
    (camp, m)
}

fn smelting(camp: &Camp) -> bool {
    camp.colonists[0].task.as_ref().is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Craft { .. })))
}

fn harvested(m: &Mock) -> bool {
    !matches!(m.blocks.get(&CROP), Some(BlockView::Block { mature: true, .. }))
}

/// The engine's electric furnace over the mock container.
fn smelt(m: &mut Mock, items: u32) {
    let inside = m.containers.get_mut(&MACHINE).unwrap();
    let moved = sub(inside, SAND, items);
    add(inside, GLASS, moved);
}

#[test]
fn without_a_machine_the_worker_smelts_the_whole_order_before_the_next_job() {
    let (mut camp, mut m) = glass_order(false);
    assert!(run(&mut camp, &mut m, 3000, |_, m| in_stock(m, GLASS) == 8), "{}", camp.colonists[0].status);
    assert!(!harvested(&m), "the worker was busy at the furnace");
    assert!(run(&mut camp, &mut m, 2000, |_, m| harvested(m)), "{}", camp.colonists[0].status);
    assert_eq!((total(&m, SAND), total(&m, GLASS)), (0, 8));
    assert!(camp.recent.switched.is_none() && camp.recent.collected.is_none());
}

#[test]
fn a_machine_frees_the_worker_who_farms_through_an_outage_and_the_order_completes_once() {
    let (mut camp, mut m) = glass_order(true);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.containers[&MACHINE].get(SAND) == Some(&8)), "{}", camp.colonists[0].status);
    assert!(!camp.rt.reserved.contains_key(&(STOCK, SAND.to_owned())));
    smelt(&mut m, 3);
    camp.rt.powered_furnaces.clear();
    assert!(run(&mut camp, &mut m, 3000, |c, m| harvested(m) && c.recent.switched.is_some()), "{}", camp.colonists[0].status);
    let switched = camp.recent.switched.clone().unwrap();
    assert_eq!(
        (switched.by.as_str(), switched.work, switched.item.as_str(), switched.pos),
        (camp.colonists[0].name.as_str(), Work::Farm, GLASS, MACHINE)
    );
    // No power: the input waits in the machine, nobody redoes the craft by hand.
    assert!(!run(&mut camp, &mut m, 600, |c, _| smelting(c)));
    assert_eq!(m.containers[&MACHINE], Counts::from([(SAND.into(), 5), (GLASS.into(), 3)]));

    camp.rt.powered_furnaces = vec![MACHINE];
    smelt(&mut m, 5);
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&MACHINE].is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(camp.recent.collected.as_ref().map(|c| c.pos), Some(MACHINE));
    assert!(!run(&mut camp, &mut m, 600, |c, _| smelting(c)));
    assert_eq!((total(&m, SAND), total(&m, GLASS)), (0, 8));
}
