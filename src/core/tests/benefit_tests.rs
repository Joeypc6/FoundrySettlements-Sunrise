use super::*;
use crate::core::craft_permission::{Answer, Candidate, Station};
use crate::core::jobs::Job;
use crate::core::power_machines::ELECTRIC_FURNACE;

const SAND: &str = "minecraft:sand";
const GLASS: &str = "minecraft:glass";
const LOG: &str = "minecraft:oak_log";
const MACHINE: Pos = [9, 64, 8];

fn floor(m: &mut Mock) {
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
}

#[test]
fn a_machine_order_is_reported_only_once_its_output_is_collected() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    let name = camp.colonists[0].name.clone();
    floor(&mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), SAND, 8);
    m.making = vec![Candidate {
        recipe: Recipe {
            inputs: vec![(SAND.into(), 1)],
            output: GLASS.into(),
            count: 1,
            execution: None,
        },
        station: Station::Furnace,
    }];
    let part = crate::core::blueprint::Part {
        at: [0, 0, 0],
        block: GLASS.into(),
        item: GLASS.into(),
        facing: None,
        props: Vec::new(),
    };
    let parts = (0..8)
        .map(|x| crate::core::blueprint::Part {
            at: [x, 0, 0],
            ..part.clone()
        })
        .collect();
    let wall = crate::core::blueprint::Blueprint {
        name: "wall".into(),
        parts,
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    camp.place_order(wall, [4, 64, 4], 0, None, &[], None)
        .unwrap();
    camp.tick(&mut m);
    camp.answer_craft(GLASS, Some(Answer::Allowed));
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.smelters = vec![MACHINE];
    camp.rt.powered_furnaces = vec![MACHINE];
    m.blocks.insert(
        MACHINE,
        BlockView::Block {
            id: ELECTRIC_FURNACE.into(),
            mature: false,
        },
    );
    m.containers.insert(MACHINE, Counts::new());

    let mut board: Vec<Job> = Vec::new();
    camp.plan_permitted_crafts(&m, &mut board);
    let job = board.remove(0);
    let task = camp.stage_job(0, &job, &m, 0).unwrap();
    camp.colonists[0].task = Some(task);
    assert!(run(&mut camp, &mut m, 1000, |c, _| !c
        .recent
        .handed
        .is_empty()));
    assert!(camp.recent.automated.is_none() && !camp.recent.has_completed());

    m.containers
        .insert(MACHINE, Counts::from([(GLASS.into(), 8)]));
    assert!(run(&mut camp, &mut m, 2000, |c, _| c
        .recent
        .automated
        .is_some()));
    let done = camp.recent.automated.as_ref().unwrap();
    assert_eq!(
        (done.by.as_str(), done.item.as_str(), done.pos),
        (name.as_str(), GLASS, MACHINE)
    );
    assert!(camp.recent.handed.is_empty());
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
