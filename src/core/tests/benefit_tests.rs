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
