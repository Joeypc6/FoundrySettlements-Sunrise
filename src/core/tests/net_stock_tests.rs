//! NET11: colonists use the AE2 network as stock through their huts' terminals.

use super::*;
use crate::core::net_cable::CABLE_BLOCK;
use crate::core::power::{BreakBy, PowerGrid, PowerNode};
use crate::core::research_tree::NETWORKED_COLONY;
use crate::core::rules::Rules;
use crate::core::stock::{StorageKind, aggregate};

const HUT: Pos = [20, 64, 20];
const TERMINAL: Pos = [21, 64, 20];
const HUT2: Pos = [30, 64, 20];
const TERMINAL2: Pos = [31, 64, 20];
const BREAD: &str = "minecraft:bread";
const COBBLE: &str = "minecraft:cobblestone";

/// The hut at `station` has a standing terminal at `at`, in a networked colony.
pub(super) fn raise_terminal(camp: &mut Camp, m: &mut Mock, station: Pos, at: Pos) {
    camp.rt.ae2 = true;
    camp.research.grant(NETWORKED_COLONY);
    block(m, at, "foundry_settlements:building_terminal");
    let origin = camp
        .workplaces
        .iter()
        .find(|w| w.station == station)
        .unwrap()
        .origin;
    camp.net.huts.retain(|t| t.hut != origin);
    camp.net.huts.push(crate::core::net_hub::HutTerminal {
        hut: origin,
        at,
        standing: true,
    });
}

fn set_online(camp: &mut Camp, online: bool) {
    camp.rt.net_online = online;
}

fn drop_terminals(camp: &mut Camp) {
    camp.net.huts.clear();
}

/// `hut` has a powered terminal.
fn connect(camp: &mut Camp, m: &mut Mock, hut: Pos, terminal: Pos) {
    raise_terminal(camp, m, hut, terminal);
    set_online(camp, true);
    m.net_up.insert(terminal);
}

fn hut(id: u32, station: Pos) -> Workplace {
    Workplace {
        id,
        work: Work::Build,
        tier: 1,
        origin: station,
        rot: 0,
        station,
        upgrading: None,
        style: None,
        building: String::new(),
    }
}

#[test]
fn preventive_doses_come_from_the_network_too() {
    use crate::core::body::HERBAL_MEDICINE;
    use crate::core::disease_outbreak::DOSE_RESERVE;
    let (mut camp, mut m, _) = networked(&[(HERBAL_MEDICINE, DOSE_RESERVE + 1)]);
    camp.tick(&mut m);
    camp.preventive_doses = true;
    camp.dose_pass(&mut m);
    assert!(camp.colonists[0].body.dosed_left > 0.0);
    assert_eq!(m.net_items[HERBAL_MEDICINE], DOSE_RESERVE);
    camp.colonists[0].body.dosed_left = 0.0;
    camp.dose_pass(&mut m);
    assert_eq!(m.net_items[HERBAL_MEDICINE], DOSE_RESERVE, "the reserve stays");
}

/// One builder hired in a networked hut, an empty stockpile, and `items` in the network.
fn networked(items: &[(&str, u32)]) -> (Camp, Mock, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.workplaces.push(hut(1, HUT));
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    connect(&mut camp, &mut m, HUT, TERMINAL);
    for &(item, n) in items {
        add(&mut m.net_items, item, n);
    }
    (camp, m, id)
}

fn cable_block() -> BlockView {
    BlockView::Block {
        id: CABLE_BLOCK.into(),
        mature: false,
    }
}

/// A run of three cables with the middle one broken, so the builder has a job that needs one cable.
fn cut_cable(camp: &mut Camp, m: &mut Mock) -> Pos {
    let line: [Pos; 3] = [[12, 64, 10], [13, 64, 10], [14, 64, 10]];
    let mut grid = PowerGrid::default();
    for p in line {
        grid.set_node(p, PowerNode::NetworkCable);
    }
    grid.block_broken(line[1], BreakBy::Other, true);
    for p in [line[0], line[2]] {
        m.blocks.insert(p, cable_block());
    }
    camp.sync_power_with_rules(&grid, &Rules::default());
    line[1]
}

#[test]
fn a_networked_builder_builds_with_a_cable_from_the_network() {
    let (mut camp, mut m, _) = networked(&[(CABLE_BLOCK, 2)]);
    let gap = cut_cable(&mut camp, &mut m);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.blocks.get(&gap)
        == Some(&cable_block())));
    assert_eq!(m.net_items.get(CABLE_BLOCK), Some(&1));
    assert!(m.containers[&STOCK].is_empty());
}

#[test]
fn what_a_player_takes_first_is_not_made_up() {
    let (mut camp, mut m, _) = networked(&[(CABLE_BLOCK, 1)]);
    let gap = cut_cable(&mut camp, &mut m);
    let mending = |c: &Camp| {
        matches!(
            c.colonists[0].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(JobKey::RepairPower { .. }))
        )
    };
    assert!(run(&mut camp, &mut m, 200, |c, _| mending(c)));
    assert_eq!(
        total(&m, CABLE_BLOCK),
        2,
        "only the two standing cables: nothing is in hand yet"
    );
    m.net_items.clear();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(total(&m, CABLE_BLOCK), 2);
    assert_ne!(m.blocks.get(&gap), Some(&cable_block()));
}

#[test]
fn a_networked_worker_stores_into_its_hut_terminal() {
    let (mut camp, mut m, id) = networked(&[]);
    m.cargo.entry(id).or_default().insert(COBBLE.into(), 10);
    assert!(run(&mut camp, &mut m, 1000, |_, m| m.net_items.get(COBBLE)
        == Some(&10)));
    assert!(m.containers[&STOCK].is_empty());
    assert_eq!(camp.product_store(&m, id, BREAD, STOCK), Some(TERMINAL));
}

#[test]
fn what_was_made_goes_past_a_full_chest_to_one_with_room() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let far: Pos = [STOCK[0] + 4, STOCK[1], STOCK[2]];
    camp.rt.stockpiles = vec![STOCK, far];
    let id = camp.colonists[0].id;
    m.full.push(STOCK);
    assert_eq!(camp.product_store(&m, id, BREAD, STOCK), Some(far));
    m.full.push(far);
    assert_eq!(camp.product_store(&m, id, BREAD, STOCK), Some(STOCK), "all full: the nearest, as before");
}

#[test]
fn what_was_made_goes_only_to_a_chest_it_may_be_put_in() {
    // A full near chest, a second one that may not take it, a third that may.
    let (near, second, third) = (STOCK, [STOCK[0] + 2, STOCK[1], STOCK[2]], [STOCK[0] + 4, STOCK[1], STOCK[2]]);
    for barred in ["a filter", "another claim", "no way there"] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.rt.stockpiles = vec![near, second, third];
        let id = camp.colonists[0].id;
        camp.rt.acting = Some(id);
        m.full.push(near);
        let mut item = COBBLE;
        match barred {
            // Only a freezer takes a corpse.
            "a filter" => {
                item = "foundry_settlements:corpse";
                camp.freezer.boxes.push(crate::core::icebox::IceBox { pos: third, kind: Some(crate::core::icebox::IceKind::Packed), left: 10_000, queued: 0 });
            }
            "another claim" => {
                m.blocks.insert(second, BlockView::Block { id: "minecraft:chest".into(), mature: false });
                m.foreign_storage.push(second);
            }
            _ => {
                camp.rt.no_path.insert((id, second), m.time + 100);
            }
        }
        assert_eq!(camp.product_store(&m, id, item, near), Some(third), "{barred}");
    }
}

#[test]
fn a_full_network_leaves_the_rest_to_the_stockpile() {
    let (mut camp, mut m, id) = networked(&[]);
    m.net_room = Some(4);
    m.cargo.entry(id).or_default().insert(COBBLE.into(), 10);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.containers[&STOCK]
        .get(COBBLE)
        == Some(&6)));
    assert_eq!(m.net_items.get(COBBLE), Some(&4));
    assert_eq!(total(&m, COBBLE), 6, "nothing is doubled or lost");
}

#[test]
fn two_terminals_count_the_network_once_and_share_reservations() {
    let (mut camp, mut m, _) = networked(&[(BREAD, 5)]);
    camp.workplaces.push(hut(2, HUT2));
    connect(&mut camp, &mut m, HUT2, TERMINAL2);
    camp.tick(&mut m);
    camp.rt.reserved.clear();
    assert_eq!(camp.stock(&m, BREAD), 5);
    let entries = aggregate(&camp, &m, false);
    let bread = entries.iter().find(|e| e.item == BREAD).expect("listed");
    assert_eq!(bread.count, 5);
    assert_eq!(
        bread
            .locations
            .iter()
            .map(|l| (l.kind.clone(), l.count))
            .collect::<Vec<_>>(),
        vec![(StorageKind::Network, 5)]
    );
    camp.reserve(TERMINAL, BREAD, 3);
    assert_eq!(camp.available(&m, TERMINAL2, BREAD), 2);
    assert_eq!(camp.stock(&m, BREAD), 2);
    camp.unreserve(TERMINAL2, BREAD, 3);
    assert_eq!(camp.available(&m, TERMINAL, BREAD), 5);
}

#[test]
fn the_network_is_used_before_a_nearer_chest() {
    let (mut camp, mut m, _) = networked(&[(BREAD, 1)]);
    m.containers
        .get_mut(&STOCK)
        .unwrap()
        .insert(BREAD.into(), 1);
    camp.tick(&mut m);
    camp.rt.reserved.clear();
    assert_eq!(camp.source(&m, BREAD, STOCK, &[]), Some((TERMINAL, 1)));
}

#[test]
fn a_network_that_is_down_or_not_the_colonys_is_not_used() {
    let (mut camp, mut m, _) = networked(&[(BREAD, 5)]);
    m.net_up.clear();
    camp.tick(&mut m);
    assert_eq!(camp.stock(&m, BREAD), 0);
    assert_eq!(camp.source(&m, BREAD, STOCK, &[]), None);

    let (mut camp, mut m, _) = networked(&[(BREAD, 5)]);
    set_online(&mut camp, false);
    run(&mut camp, &mut m, 60, |_, _| false);
    assert_eq!(m.net_reads, 0);
    assert_eq!(camp.stock(&m, BREAD), 0);
}

#[test]
fn the_network_list_is_read_at_most_once_a_second() {
    let (mut camp, mut m, _) = networked(&[(BREAD, 5)]);
    run(&mut camp, &mut m, 100, |_, _| false);
    assert!(
        (1..=5).contains(&m.net_reads),
        "{} reads in 100 ticks",
        m.net_reads
    );
}

#[test]
fn a_networked_huts_order_gets_no_hauler_deliveries() {
    let (mut camp, mut m, id) = networked(&[]);
    let part = |x: i32, block: &str| blueprint::Part {
        at: [x, 0, 0],
        block: block.into(),
        item: block.into(),
        facing: None,
        props: Vec::new(),
    };
    let bp = Blueprint {
        name: "mix".into(),
        parts: vec![part(0, "minecraft:oak_planks"), part(1, COBBLE)],
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    stock(&mut m, "minecraft:oak_planks", 1);
    stock(&mut m, COBBLE, 1);
    m.containers.insert(STAGING, Counts::new());
    camp.add_order(bp, [0, 64, -10], 0, Some(STAGING)).unwrap();
    camp.refresh_network(&mut m, 0);
    camp.orders[0].claimed_by = Some(id);
    camp.orders[0].claimed_hut = camp.colonists[0].workplace;
    let deliveries = |camp: &Camp| {
        camp.rt
            .board
            .iter()
            .filter(|j| matches!(j.key, JobKey::Deliver { .. }))
            .count()
    };
    camp.plan(&m);
    assert_eq!(deliveries(&camp), 0);
    drop_terminals(&mut camp);
    camp.plan(&m);
    assert!(deliveries(&camp) > 0);
}

#[test]
fn a_huts_keep_minimum_counts_network_items() {
    let (mut camp, mut m, _) = networked(&[("minecraft:wheat", 4)]);
    camp.workplaces.push(Workplace {
        work: Work::Cook,
        ..hut(2, HUT2)
    });
    camp.refresh_network(&mut m, 0);
    crate::core::modules::tick(&mut camp, &m, 0);
    assert_eq!(camp.modules.board.open_count(), 0);
    m.net_items.clear();
    camp.refresh_network(&mut m, 20);
    crate::core::modules::tick(&mut camp, &m, 20);
    assert_eq!(camp.modules.board.open_count(), 1);
}

#[test]
fn a_reload_between_taking_and_placing_loses_and_doubles_nothing() {
    let (mut camp, mut m, _) = networked(&[(CABLE_BLOCK, 2)]);
    let gap = cut_cable(&mut camp, &mut m);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m
        .cargo
        .values()
        .any(|c| c.contains_key(CABLE_BLOCK))));
    let saved = crate::core::camp::encode(&camp);
    let mut back = crate::core::camp::decode(&saved).unwrap();
    back.rt.stockpiles = vec![STOCK];
    connect(&mut back, &mut m, HUT, TERMINAL);
    cut_cable(&mut back, &mut m);
    assert!(run(&mut back, &mut m, 2000, |_, m| m.blocks.get(&gap)
        == Some(&cable_block())));
    let left = m.net_items.get(CABLE_BLOCK).copied().unwrap_or(0);
    assert_eq!(total(&m, CABLE_BLOCK) + left, 4);
}

#[test]
fn a_chest_where_a_terminal_stood_is_a_chest_again() {
    let (mut camp, mut m, _) = networked(&[("minecraft:oak_planks", 10)]);
    camp.refresh_network(&mut m, 0);
    let at = camp.rt.net.ready[0];
    assert!(camp.is_terminal(at));
    camp.reserve(at, "minecraft:oak_planks", 4);
    drop_terminals(&mut camp);
    block(&mut m, at, "minecraft:chest");
    camp.refresh_network(&mut m, 1000);
    assert!(!camp.is_terminal(at));
    camp.unreserve(at, "minecraft:oak_planks", 4);
    assert!(camp.rt.reserved.is_empty(), "{:?}", camp.rt.reserved);
}

#[test]
fn camp_payments_use_the_network_once_and_leave_reserved_goods() {
    let (mut camp, mut m, _) = networked(&[(BREAD, 10)]);
    stock(&mut m, BREAD, 5);
    camp.refresh_network(&mut m, 0);
    let at = camp.rt.net.ready[0];
    camp.reserve(at, BREAD, 4);
    assert_eq!(camp.spend_stock(&mut m, BREAD, 99), 11);
    assert_eq!((m.net_items[BREAD], camp.rt.net.items[BREAD]), (4, 4));
    assert_eq!(m.containers[&STOCK].get(BREAD).copied().unwrap_or(0), 0);

    camp.rt.stockpiles.clear();
    m.net_room = Some(7);
    assert_eq!(camp.store_stock(&mut m, BREAD, 20), 7, "the rest is not lost: the caller keeps it");
    assert_eq!((m.net_items[BREAD], camp.rt.net.items[BREAD]), (11, 11));
}

#[test]
fn a_party_comes_home_to_a_network_without_chests() {
    use crate::core::caravan::{CaravanDraft, CaravanState, Purpose};
    use crate::core::caravan_travel::{self, UNLOAD_RETRY};
    for cancelled in [true, false] {
        let (mut camp, mut m, id) = networked(&[]);
        camp.rt.stockpiles.clear();
        camp.refresh_network(&mut m, 0);
        let mut destination = camp.center;
        destination[0] += 600;
        let draft = CaravanDraft { purpose: Purpose::Delivery { quest: 1 }, destination, members: vec![id], ..CaravanDraft::default() };
        let caravan = camp.form_caravan(Some(&m), draft, 0).unwrap();
        caravan_travel::stow(camp.caravan_mut(caravan).unwrap(), BREAD, 10, 0);
        if cancelled {
            camp.cancel_caravan(caravan, 1).unwrap();
        } else {
            let c = camp.caravan_mut(caravan).unwrap();
            (c.state, c.eta_tick) = (CaravanState::Returning, 1);
            caravan_travel::tick(&mut camp, &m, 10);
        }
        assert_eq!(camp.caravan(caravan).unwrap().state, CaravanState::Returned);
        assert!(camp.colonists[0].on_caravan.is_none());
        m.net_room = Some(4);
        caravan_travel::lead(&mut camp, &mut m, 20);
        assert_eq!((m.net_items[BREAD], camp.caravan(caravan).unwrap().cargo[BREAD]), (4, 6));
        assert!(camp.rt.drops_landed);
        m.net_room = None;
        caravan_travel::lead(&mut camp, &mut m, 20 + UNLOAD_RETRY);
        assert_eq!(m.net_items[BREAD], 10);
        assert!(camp.caravan(caravan).is_none_or(|c| !cancelled && !c.trip.unload && c.cargo.is_empty()));
    }
}
