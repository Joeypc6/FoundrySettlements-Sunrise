//! NET5/NET6/NET9: the infrastructure cable's runs and reports, its repair orders, and the networked colony research.

use super::*;
use crate::core::net_cable::{self, CABLE_BLOCK, REPORT_PERIOD};
use crate::core::power::{BreakBy, PowerGrid, PowerNode, PowerRepairKind};
use crate::core::research_tree::{self as rt, NETWORKED_COLONY};
use crate::core::rules::Rules;

const LINE: [Pos; 3] = [[12, 64, 10], [13, 64, 10], [14, 64, 10]];

fn grid_of(cables: &[Pos]) -> PowerGrid {
    let mut grid = PowerGrid::default();
    for &p in cables {
        grid.set_node(p, PowerNode::NetworkCable);
    }
    grid
}

fn runs(grid: &PowerGrid) -> usize {
    net_cable::components(
        &LINE
            .into_iter()
            .filter(|&p| grid.is_network_cable(p))
            .collect(),
    )
    .len()
}

fn repair_jobs(camp: &Camp) -> usize {
    camp.rt
        .board
        .iter()
        .filter(|j| matches!(j.key, JobKey::RepairPower { .. }))
        .count()
}

fn cable_block() -> BlockView {
    BlockView::Block {
        id: CABLE_BLOCK.into(),
        mature: false,
    }
}

#[test]
fn sides_join_cables_and_blocks_that_take_them_on_the_facing_side() {
    // A cable to the east, a block above that takes one from below, a block to the north that takes none from the south.
    let mask = net_cable::sides_mask(
        [0, 64, 0],
        |p| p == [1, 64, 0],
        |p, side| (p == [0, 65, 0] && side == 0) || (p == [0, 64, -1] && side == 2),
    );
    assert_eq!(mask, (1 << 1) | (1 << 5));
}

#[test]
fn a_cut_splits_the_run_and_the_repair_joins_it_again() {
    let mut grid = grid_of(&LINE);
    assert_eq!(runs(&grid), 1);
    // A player's break and an explosion both reach the grid as `BreakBy::Other`.
    grid.block_broken(LINE[1], BreakBy::Other, true);
    assert_eq!(runs(&grid), 2);
    assert_eq!(grid.take_dropped_cables(), vec![LINE[1]]);
    let orders: Vec<_> = grid
        .repairs()
        .iter()
        .map(|r| (r.pos, r.block_id.as_str(), r.kind))
        .collect();
    assert_eq!(
        orders,
        vec![(LINE[1], CABLE_BLOCK, PowerRepairKind::CutCable)]
    );
    grid.set_node(LINE[1], PowerNode::from_block(CABLE_BLOCK, None).unwrap());
    assert_eq!(runs(&grid), 1);
    assert!(grid.repairs().is_empty());
    assert!(grid.take_dropped_cables().is_empty());
}

#[test]
fn a_sneaking_member_and_the_crew_remove_it_and_off_the_claim_nothing_is_ordered() {
    let mut grid = grid_of(&LINE);
    grid.block_broken(LINE[0], BreakBy::SneakingMember, true);
    grid.block_broken(LINE[1], BreakBy::Crew, true);
    grid.block_broken(LINE[2], BreakBy::Other, false);
    assert!(grid.repairs().is_empty());
    assert_eq!(grid.take_dropped_cables(), LINE.to_vec());
    // Sneaking over a cell already on order drops the order.
    grid.set_node(LINE[0], PowerNode::NetworkCable);
    grid.block_broken(LINE[0], BreakBy::Other, true);
    grid.block_broken(LINE[0], BreakBy::SneakingMember, true);
    assert!(grid.repairs().is_empty());
}

#[test]
fn every_cable_is_reported_once_each_period_and_not_all_in_one_tick() {
    let cables: Vec<Pos> = (-30..30).map(|x| [x, 64 - x % 5, x * 7]).collect();
    let grid = grid_of(&cables);
    for start in [0, 12_345] {
        let ticks = start..start + REPORT_PERIOD;
        assert!(
            ticks
                .clone()
                .all(|t| grid.network_cables_due(t).len() < cables.len() / 2)
        );
        let mut due: Vec<Pos> = ticks.flat_map(|t| grid.network_cables_due(t)).collect();
        due.sort_unstable();
        assert_eq!(due, cables);
    }
}

#[test]
fn cables_and_their_repair_orders_survive_save_and_load() {
    let mut grid = grid_of(&LINE);
    grid.block_broken(LINE[1], BreakBy::Other, true);
    let loaded: PowerGrid = serde_json::from_str(&serde_json::to_string(&grid).unwrap()).unwrap();
    assert!(
        loaded.is_network_cable(LINE[0])
            && loaded.is_network_cable(LINE[2])
            && !loaded.is_network_cable(LINE[1])
    );
    assert_eq!(loaded.repairs(), grid.repairs());
    let old: PowerGrid = serde_json::from_str("{}").unwrap();
    assert!(old.repairs().is_empty() && !old.is_network_cable(LINE[0]));
}

#[test]
fn a_hired_builder_replaces_a_broken_cable_from_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    m.containers
        .get_mut(&STOCK)
        .unwrap()
        .insert(CABLE_BLOCK.into(), 2);
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Build,
        tier: 1,
        origin: [20, 64, 20],
        rot: 0,
        station: [20, 64, 20],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    let mut grid = grid_of(&LINE);
    grid.block_broken(LINE[1], BreakBy::Other, true);
    for p in [LINE[0], LINE[2]] {
        m.blocks.insert(p, cable_block());
    }
    camp.sync_power_with_rules(&grid, &Rules::default());
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.blocks.get(&LINE[1])
        == Some(&cable_block())));
    assert_eq!(m.containers[&STOCK].get(CABLE_BLOCK), Some(&1));
}

#[test]
fn an_order_that_cannot_be_carried_out_makes_no_job() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let mut grid = grid_of(&LINE);
    grid.block_broken(LINE[1], BreakBy::Other, true);
    camp.sync_power_with_rules(&grid, &Rules::default());
    camp.plan(&m);
    assert_eq!(repair_jobs(&camp), 0, "no cable in stock");
    m.containers
        .get_mut(&STOCK)
        .unwrap()
        .insert(CABLE_BLOCK.into(), 1);
    camp.plan(&m);
    assert_eq!(repair_jobs(&camp), 1);
    m.blocks.insert(
        LINE[1],
        BlockView::Block {
            id: "minecraft:stone".into(),
            mature: false,
        },
    );
    camp.plan(&m);
    assert_eq!(repair_jobs(&camp), 0, "something else was built there");
    m.blocks.remove(&LINE[1]);
    grid.set_node(LINE[1], PowerNode::NetworkCable);
    camp.sync_power_with_rules(&grid, &Rules::default());
    camp.plan(&m);
    assert_eq!(repair_jobs(&camp), 0, "the cable is back");
}

/// A camp with all the networked colony needs except AE2.
fn researching_camp() -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.workplaces.push(Workplace {
        id: 90,
        work: Work::Research,
        tier: 3,
        origin: [40, 64, 0],
        rot: 0,
        station: [40, 64, 0],
        upgrading: None,
        style: None,
        building: "university".to_owned(),
    });
    camp.research.grant("foundry/logistics");
    camp.research.grant("foundry/masonry");
    let stock = m.containers.get_mut(&STOCK).unwrap();
    stock.insert("ae2:controller".into(), 1);
    stock.insert("ae2:fluix_crystal".into(), 16);
    (camp, m)
}

#[test]
fn the_networked_colony_is_neither_listed_nor_startable_without_ae2() {
    let (mut camp, mut m) = researching_camp();
    let node = rt::find(NETWORKED_COLONY).unwrap();
    assert!(rt::hidden(&camp, node));
    assert_eq!(
        rt::start(&mut camp, &mut m, NETWORKED_COLONY, 0)
            .unwrap_err()
            .to_english(),
        "Needs the AE2 mod"
    );
    assert_eq!(
        crate::core::research_queue::add(&mut camp, NETWORKED_COLONY)
            .unwrap_err()
            .to_english(),
        "Needs the AE2 mod"
    );
    assert_eq!(
        m.containers[&STOCK].get("ae2:controller"),
        Some(&1),
        "nothing was paid"
    );

    camp.rt.ae2 = true;
    assert!(!rt::hidden(&camp, node));
    rt::start(&mut camp, &mut m, NETWORKED_COLONY, 0).unwrap();
    assert!(!rt::networked_unlocked(&camp), "still running");

    // AE2 removed while it runs: it stays listed for cancelling and makes no progress.
    camp.rt.ae2 = false;
    assert!(!rt::hidden(&camp, node));
    assert!(rt::advance(&mut camp, 4, u32::MAX).is_empty());
    camp.rt.ae2 = true;
    assert_eq!(
        rt::advance(&mut camp, 4, u32::MAX),
        vec![NETWORKED_COLONY.to_owned()]
    );
}

#[test]
fn a_finished_networked_colony_survives_ae2_leaving_and_returning() {
    let (mut camp, _) = researching_camp();
    camp.research.grant(NETWORKED_COLONY);
    camp.rt.ae2 = true;
    assert!(rt::networked_unlocked(&camp));
    // Saved and loaded in a game without AE2, then in one with it again.
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(!rt::networked_unlocked(&camp));
    assert!(rt::hidden(&camp, rt::find(NETWORKED_COLONY).unwrap()));
    camp.rt.ae2 = true;
    assert!(rt::networked_unlocked(&camp));
}

#[test]
fn the_cable_drops_itself_and_is_crafted_only_with_ae2() {
    let read = |rel: &str| -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
                .unwrap(),
        )
        .unwrap()
    };
    let recipe = read("data/foundry_settlements/recipe/infrastructure_cable.json");
    assert_eq!(
        recipe["neoforge:conditions"][0]["type"],
        "neoforge:mod_loaded"
    );
    assert_eq!(recipe["neoforge:conditions"][0]["modid"], "ae2");
    assert_eq!(recipe["result"]["id"], CABLE_BLOCK);
    let loot = read("data/foundry_settlements/loot_table/blocks/infrastructure_cable.json");
    assert_eq!(loot["pools"][0]["entries"][0]["name"], CABLE_BLOCK);
}
