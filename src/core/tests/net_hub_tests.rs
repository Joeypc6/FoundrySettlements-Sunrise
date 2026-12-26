//! NET7/NET10: the Network Hub's gates and blueprints, and the building terminals of a networked colony.

use super::*;
use crate::core::blueprint::{self, Blueprint, Part};
use crate::core::camp::{BuildOrder, ZoneKind};
use crate::core::jobs::BlockOrderKind;
use crate::core::net_cable::CABLE_BLOCK;
use crate::core::net_hub::{self, HUB_BLOCK, HutTerminal, TERMINAL_BLOCK, full_block};
use crate::core::permissions::Action;
use crate::core::research_tree::{self, NETWORKED_COLONY};

const HUB_AT: Pos = [16, 65, 16];
const HUT_AT: Pos = [-16, 65, -16];
const MEMBER: u128 = 7;

fn styled(style: &str, id: &str, level: u8) -> Blueprint {
    let root = env!("CARGO_MANIFEST_DIR");
    let path =
        format!("{root}/data/foundry_settlements/foundry_blueprints/{style}/{id}{level}.json");
    let building = crate::core::building::canonical(id).unwrap_or_else(|| id.to_owned());
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    Blueprint::from_import(&format!("{building}_hut_{level}"), style, &text).unwrap()
}

fn oak(id: &str, level: u8) -> Blueprint {
    styled("medievaloak", id, level)
}

fn block(id: &str) -> BlockView {
    BlockView::Block {
        id: id.into(),
        mature: false,
    }
}

/// Stands order `id`'s blocks in the world and finishes it.
fn finish(camp: &mut Camp, m: &mut Mock, id: u32) {
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    for (i, part) in order.blueprint.parts.iter().enumerate() {
        let at = order.part_pos(i);
        m.blocks.insert(at, block(&part.block));
        if let Some((half, _, _)) = blueprint::second_half(&part.block, at, part.facing) {
            m.blocks.insert(half, block(&part.block));
        }
    }
    camp.finish_order(id, 1);
}

/// Orders `bp` at `origin`, stands its blocks in the world and finishes it; the new workplace's id.
fn stand(camp: &mut Camp, m: &mut Mock, bp: Blueprint, origin: Pos) -> u32 {
    let id = camp.add_order(bp, origin, 0, None).unwrap();
    finish(camp, m, id);
    camp.workplaces
        .iter()
        .find(|w| w.origin == origin)
        .unwrap()
        .id
}

fn networked() -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.ae2 = true;
    camp.rt.stockpiles = vec![STOCK];
    camp.research
        .done
        .extend(research_tree::tree().nodes.iter().map(|n| n.id.clone()));
    assert!(camp.research.done.contains(NETWORKED_COLONY));
    (camp, m)
}

/// A networked colony with a builder's hut that stood before the hub came.
pub(super) fn colony() -> (Camp, Mock, u32, u32) {
    let (mut camp, mut m) = networked();
    let hut = stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    let hub = stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    (camp, m, hub, hut)
}

fn station(camp: &Camp, wp: u32) -> Pos {
    camp.workplaces.iter().find(|w| w.id == wp).unwrap().station
}

fn terminal_orders(camp: &Camp) -> Vec<Pos> {
    camp.block_orders
        .iter()
        .filter(|o| matches!(&o.kind, BlockOrderKind::Place { item, .. } if item == TERMINAL_BLOCK))
        .map(|o| o.pos)
        .collect()
}

fn below(p: Pos) -> Pos {
    [p[0], p[1] - 1, p[2]]
}

#[test]
fn the_hub_needs_ae2_and_the_networked_colony() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let refusal = |camp: &mut Camp| {
        camp.add_order(oak("networkhub", 1), HUB_AT, 0, None)
            .map_err(|l| l.key)
    };
    camp.research.done.insert(NETWORKED_COLONY.to_owned());
    assert_eq!(
        refusal(&mut camp),
        Err("error.foundry_settlements.needs_ae2".into())
    );
    camp.rt.ae2 = true;
    camp.research.done.clear();
    assert_eq!(
        refusal(&mut camp),
        Err("error.foundry_settlements.needs_research".into())
    );
    camp.research.done.insert(NETWORKED_COLONY.to_owned());
    assert!(refusal(&mut camp).is_ok());
}

#[test]
fn the_build_menu_hides_the_hub_without_ae2_and_locks_it_before_the_research() {
    let entry =
        |camp: &Camp| crate::core::build_menu::find_entry(camp, "hut:networkhub", |_| false);
    let mut camp = Camp::new(MEMBER, "Test", CENTER);
    assert!(entry(&camp).is_none());
    camp.rt.ae2 = true;
    assert!(entry(&camp).expect("listed with AE2").locked.is_some());
    camp.research.done.insert(NETWORKED_COLONY.to_owned());
    assert!(entry(&camp).expect("listed").locked.is_none());
}

#[test]
fn every_hub_level_holds_the_network_blocks_in_the_same_cells() {
    for level in 1..=5u8 {
        let bp = oak("networkhub", level);
        let at = |block: &str| {
            bp.parts
                .iter()
                .filter(|p| p.block == block)
                .map(|p| p.at)
                .collect::<Vec<_>>()
        };
        assert_eq!(at(HUB_BLOCK), [[0, 0, 0]], "level {level}");
        assert_eq!(at("ae2:controller"), [[0, 0, 1]], "level {level}");
        assert_eq!(at("ae2:energy_acceptor"), [[0, 1, 1]], "level {level}");
        assert_eq!(at(TERMINAL_BLOCK), [[1, 0, 1]], "level {level}");
        assert_eq!(at("ae2:drive").len(), usize::from(level), "a drive a level");
        let floor = bp
            .parts
            .iter()
            .find(|p| p.at == [1, -1, 1])
            .expect("floor under the terminal");
        assert!(full_block(&floor.block), "level {level}: {}", floor.block);
    }
}

#[test]
fn every_hut_of_the_fallback_style_has_a_terminal_cell() {
    let root = env!("CARGO_MANIFEST_DIR");
    let text = std::fs::read_to_string(format!(
        "{root}/data/foundry_settlements/foundry_blueprints/styles.json"
    ))
    .unwrap();
    let styles: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut checked = 0;
    for (id, levels) in styles["styles"]["medievaloak"].as_object().unwrap() {
        if id == "networkhub" || crate::core::building::work_of(id).is_none() {
            continue;
        }
        let Some(levels) = levels.as_array().filter(|a| a.iter().all(|l| l.is_u64())) else {
            continue;
        };
        for level in levels.iter().filter_map(|l| l.as_u64()) {
            let (mut camp, mut m) = networked();
            stand(&mut camp, &mut m, oak(id, level as u8), [-24, 65, -24]);
            stand(&mut camp, &mut m, oak("networkhub", 1), [32, 65, 32]);
            camp.plan_net(&m);
            let entry = camp
                .net
                .huts
                .iter()
                .find(|t| t.hut == [-24, 65, -24])
                .unwrap_or_else(|| panic!("{id}{level}: no cell"));
            assert_eq!(m.block(entry.at), BlockView::Air, "{id}{level}");
            assert!(
                full_block(m.block(below(entry.at)).id().unwrap_or("")),
                "{id}{level}"
            );
            checked += 1;
        }
    }
    assert!(checked > 150, "{checked}");
}

#[test]
fn a_builder_sets_a_terminal_on_the_hut_floor_and_the_hut_finds_it() {
    let (mut camp, mut m, _, hut) = colony();
    stock(&mut m, TERMINAL_BLOCK, 1);
    camp.plan_net(&m);
    let orders = terminal_orders(&camp);
    assert_eq!(
        orders.len(),
        1,
        "the hut only: the hub's terminal is in its blueprint"
    );
    let at = orders[0];
    assert!(
        (at[0] - HUT_AT[0]).abs() <= net_hub::REACH && (at[2] - HUT_AT[2]).abs() <= net_hub::REACH
    );
    assert!(
        full_block(m.block(below(at)).id().unwrap()),
        "a floor the cable can take"
    );
    assert_eq!(
        camp.network_terminal(station(&camp, hut)),
        None,
        "not standing yet"
    );
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    let placed = run(&mut camp, &mut m, 4000, |c, _| {
        c.network_terminal(station(c, hut)).is_some()
    });
    assert!(placed, "{}", camp.colonists[0].status);
    assert_eq!(m.block(at), block(TERMINAL_BLOCK));
    assert_eq!(camp.network_terminal(station(&camp, hut)), Some(at));
    assert_eq!(
        m.containers[&STOCK]
            .get(TERMINAL_BLOCK)
            .copied()
            .unwrap_or(0),
        0
    );
}

#[test]
fn the_hubs_terminal_stands_over_a_floor_block_and_a_broken_terminal_returns_to_its_cell() {
    let (mut camp, mut m, hub, hut) = colony();
    camp.plan_net(&m);
    let own = camp
        .network_terminal(station(&camp, hub))
        .expect("the hub's terminal stands");
    assert_eq!(own, [HUB_AT[0] + 1, HUB_AT[1], HUB_AT[2] + 1]);
    assert!(full_block(m.block(below(own)).id().unwrap()));
    assert_eq!(camp.hub_terminal(), Some(own));
    let cell = terminal_orders(&camp)[0];
    m.blocks.insert(cell, block(TERMINAL_BLOCK));
    camp.plan_net(&m);
    camp.block_orders.clear();
    // The cable now lies under it, and a player breaks it.
    m.blocks.insert(below(cell), block(CABLE_BLOCK));
    m.blocks.remove(&cell);
    camp.plan_net(&m);
    assert_eq!(camp.network_terminal(station(&camp, hut)), None);
    assert_eq!(terminal_orders(&camp), [cell], "the same cell again");
}

#[test]
fn another_block_in_the_cell_moves_the_terminal() {
    let (mut camp, mut m, _, _) = colony();
    camp.plan_net(&m);
    let first = terminal_orders(&camp)[0];
    m.blocks.insert(first, block("minecraft:stone"));
    camp.block_orders.clear();
    camp.plan_net(&m);
    let second = terminal_orders(&camp);
    assert_eq!(second.len(), 1);
    assert_ne!(second[0], first);
}

#[test]
fn without_ae2_nothing_is_ordered_and_waiting_orders_are_dropped() {
    let (mut camp, m, hub, _) = colony();
    camp.plan_net(&m);
    camp.rt.net_online = true;
    assert!(camp.network_online());
    assert_eq!(terminal_orders(&camp).len(), 1);
    camp.rt.ae2 = false;
    camp.plan_net(&m);
    assert!(terminal_orders(&camp).is_empty());
    assert_eq!(camp.network_terminal(station(&camp, hub)), None);
    assert!(!camp.network_online());
    assert!(
        camp.workplaces.iter().any(|w| w.id == hub),
        "the hub is kept"
    );
}

#[test]
fn a_colony_without_a_hub_gets_no_terminals() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    camp.plan_net(&m);
    assert!(terminal_orders(&camp).is_empty() && camp.net.huts.is_empty());
}

#[test]
fn an_upgrade_does_not_dig_the_terminal_out() {
    let (mut camp, mut m, _, hut) = colony();
    let upgrade = camp
        .upgrade(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    let order = camp
        .orders
        .iter()
        .find(|o| o.id == upgrade)
        .unwrap()
        .clone();
    let parts: Vec<Pos> = (0..order.blueprint.parts.len())
        .map(|i| order.part_pos(i))
        .collect();
    // A cell the next level wants empty.
    let cell = order
        .blueprint
        .volume
        .as_ref()
        .unwrap()
        .air()
        .map(|a| order.at(a))
        .find(|&p| {
            !parts.contains(&p) && !parts.contains(&below(p)) && m.block(p) == BlockView::Air
        })
        .unwrap();
    m.blocks.insert(cell, block(TERMINAL_BLOCK));
    camp.net.huts.push(HutTerminal {
        hut: HUT_AT,
        at: cell,
        standing: true,
    });
    assert!(!camp.survey(&order, &m).dig.contains(&cell));
    camp.net = Default::default();
    assert!(camp.survey(&order, &m).dig.contains(&cell));
}

#[test]
fn only_members_of_a_networked_colony_may_use_a_terminal() {
    let (camp, _) = networked();
    let mut camps = vec![camp];
    let at = [3, 65, 3];
    assert!(camps[0].can(MEMBER, Action::OpenContainer));
    let refused =
        |camps: &mut [Camp], who, pos| net_hub::use_terminal(camps, who, pos).map_err(|l| l.key);
    assert_eq!(
        refused(&mut camps, 99, at),
        Err("message.foundry_settlements.net_no_access".into())
    );
    assert_eq!(
        refused(&mut camps, MEMBER, [100_000, 65, 0]),
        Err("message.foundry_settlements.net_off_land".into())
    );
    camps[0].research.done.clear();
    assert_eq!(
        refused(&mut camps, MEMBER, at),
        Err("message.foundry_settlements.net_not_networked".into())
    );
    assert!(camps[0].net.loose.is_empty());
    camps[0].research.done.insert(NETWORKED_COLONY.to_owned());
    assert_eq!(refused(&mut camps, MEMBER, at), Ok(()));
    assert_eq!(
        camps[0].net.loose,
        [at],
        "a player's own terminal joins the network"
    );
    assert_eq!(camps[0].terminals().collect::<Vec<_>>(), [at]);
}

#[test]
fn a_players_terminal_leaves_the_network_when_its_block_is_gone() {
    let (mut camp, mut m) = networked();
    let at = [3, 65, 3];
    m.blocks.insert(at, block(TERMINAL_BLOCK));
    camp.track_terminal(at);
    camp.plan_net(&m);
    assert_eq!(camp.net.loose, [at]);
    m.blocks.remove(&at);
    camp.plan_net(&m);
    assert!(camp.net.loose.is_empty());
}

#[test]
fn terminals_survive_save_and_load_and_old_saves_have_none() {
    let (mut camp, m, _, _) = colony();
    camp.plan_net(&m);
    camp.track_terminal([3, 65, 3]);
    let loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert_eq!(loaded.net, camp.net);
    assert!(!loaded.net.is_empty());
    let old = camp::encode(&Camp::new(MEMBER, "t", [0, 64, 0]));
    assert!(!old.contains("\"net\""));
    assert!(camp::decode(&old).unwrap().net.is_empty());
}

#[test]
fn the_hub_and_terminal_drop_themselves_and_are_crafted_only_with_ae2() {
    let read = |rel: String| -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&rel);
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{rel}: {e}"));
        serde_json::from_str(&text).unwrap()
    };
    for block in [HUB_BLOCK, TERMINAL_BLOCK] {
        let path = block.strip_prefix("foundry_settlements:").unwrap();
        let recipe = read(format!("data/foundry_settlements/recipe/{path}.json"));
        assert_eq!(
            recipe["neoforge:conditions"][0]["type"],
            "neoforge:mod_loaded"
        );
        assert_eq!(recipe["neoforge:conditions"][0]["modid"], "ae2");
        assert_eq!(recipe["result"]["id"], block);
        let loot = read(format!(
            "data/foundry_settlements/loot_table/blocks/{path}.json"
        ));
        assert_eq!(loot["pools"][0]["entries"][0]["name"], block);
    }
}

/// Every shipped hut: a cable can leave the building from under its terminal.
#[test]
fn a_cable_gets_out_from_under_every_fallback_hut() {
    use crate::core::net_road::{Ground, route};
    let root = env!("CARGO_MANIFEST_DIR");
    let text = std::fs::read_to_string(format!(
        "{root}/data/foundry_settlements/foundry_blueprints/styles.json"
    ))
    .unwrap();
    let styles: serde_json::Value = serde_json::from_str(&text).unwrap();
    let (mut checked, mut shut) = (0, Vec::new());
    for (id, levels) in styles["styles"]["medievaloak"].as_object().unwrap() {
        if id == "networkhub" || crate::core::building::work_of(id).is_none() {
            continue;
        }
        let Some(levels) = levels.as_array().filter(|a| a.iter().all(|l| l.is_u64())) else {
            continue;
        };
        for (level, hub_first) in levels
            .iter()
            .filter_map(|l| l.as_u64())
            .flat_map(|l| [(l, false), (l, true)])
        {
            let (mut camp, mut m) = networked();
            let mut huts = [
                ("networkhub", 1, [32, 64, 32]),
                (id.as_str(), level as u8, [-24, 64, -24]),
            ];
            if !hub_first {
                huts.reverse();
            }
            for (building, tier, at) in huts {
                stand(&mut camp, &mut m, oak(building, tier), at);
            }
            camp.plan_net(&m);
            let Some(entry) = camp.net.huts.iter().find(|t| t.hut == [-24, 64, -24]) else {
                shut.push(format!("{id}{level}: no cell"));
                continue;
            };
            let end = below(entry.at);
            let ground = Ground::new(&camp, &m, &[end]);
            // Natural ground just outside the building.
            let hut = camp
                .orders
                .iter()
                .find(|o| o.origin == [-24, 64, -24])
                .unwrap();
            let goal = [hut.plot().0[0] - 2, 61, end[2]];
            let targets = std::collections::BTreeSet::from([goal]);
            if !ground.open(end)
                || !route(end, &targets, |p| p[1] > 50 && ground.open(p), |_| 1).contains(&goal)
            {
                shut.push(format!("{id}{level}: {:?}", entry.at));
            }
            checked += 1;
        }
    }
    assert!(checked > 300, "{checked}");
    assert!(shut.is_empty(), "{} of {checked}: {shut:?}", shut.len());
}

#[test]
fn a_cable_fits_in_nether_foundations_but_not_in_stairs() {
    for id in ["netherrack", "nether_wart_block", "warped_wart_block"] {
        assert!(full_block(&format!("minecraft:{id}")), "{id}");
    }
    assert!(!full_block("minecraft:nether_brick_stairs"));
}

fn order(camp: &Camp, id: u32) -> &BuildOrder {
    camp.orders.iter().find(|o| o.id == id).unwrap()
}

/// Where order `id` wants terminals.
fn wanted(camp: &Camp, id: u32) -> Vec<Pos> {
    let o = order(camp, id);
    (0..o.blueprint.parts.len())
        .filter(|&i| o.blueprint.parts[i].block == TERMINAL_BLOCK)
        .map(|i| o.part_pos(i))
        .collect()
}

/// A builder's hut small enough for a builder to finish in a test: a floor and the workstation.
fn small_hut() -> Blueprint {
    let part = |at: Pos, id: &str| Part {
        at,
        block: id.to_owned(),
        item: id.to_owned(),
        facing: None,
        props: Vec::new(),
    };
    let mut parts: Vec<Part> = (-1..=1)
        .flat_map(|x| (-1..=1).map(move |z| [x, 0, z]))
        .map(|at| part(at, "minecraft:cobblestone"))
        .collect();
    parts.push(part([0, 1, 0], "minecraft:crafting_table"));
    Blueprint {
        name: "build_hut_1".into(),
        parts,
        style: None,
        graves: Vec::new(),
        volume: None,
    }
}

#[test]
fn a_hut_ordered_under_a_hub_holds_its_terminal_in_every_style() {
    let root = env!("CARGO_MANIFEST_DIR");
    let text = std::fs::read_to_string(format!(
        "{root}/data/foundry_settlements/foundry_blueprints/styles.json"
    ))
    .unwrap();
    let styles: serde_json::Value = serde_json::from_str(&text).unwrap();
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let origin = [-24, 65, -24];
    let mut checked = 0;
    for (style, buildings) in styles["styles"].as_object().unwrap() {
        for (id, levels) in buildings.as_object().unwrap() {
            if id == "networkhub" || crate::core::building::work_of(id).is_none() {
                continue;
            }
            let Some(levels) = levels.as_array().filter(|a| a.iter().all(|l| l.is_u64())) else {
                continue;
            };
            let ends = [levels.first(), levels.last()];
            for level in ends.into_iter().flatten().filter_map(|l| l.as_u64()) {
                let mut bp = styled(style, id, level as u8);
                let before = bp.parts.len();
                camp.fit_terminal(&mut bp, origin, 1);
                let what = format!("{style}/{id}{level}");
                assert_eq!(bp.parts.len(), before + 1, "{what}");
                let terminal = bp.parts.last().unwrap();
                assert_eq!(terminal.item, TERMINAL_BLOCK, "{what}");
                assert_eq!(bp.bill().get(TERMINAL_BLOCK), Some(&1), "{what}");
                assert!(
                    bp.parts[..before].iter().all(|p| p.at != terminal.at),
                    "{what}: the terminal is in a part's cell"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 1500, "{checked}");
}

#[test]
fn a_hut_is_not_finished_until_the_builder_has_placed_its_terminal() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    let new = camp.add_order(small_hut(), [-32, 64, 32], 0, None).unwrap();
    let cell = wanted(&camp, new);
    assert_eq!(cell.len(), 1);
    stock(&mut m, "minecraft:cobblestone", 9);
    stock(&mut m, "minecraft:crafting_table", 1);
    let done = |c: &Camp| c.orders.iter().any(|o| o.id == new && o.done);
    assert!(!run(&mut camp, &mut m, 4000, |c, _| done(c)));
    assert_eq!(
        m.block([-32, 64, 32]),
        block("minecraft:cobblestone"),
        "{}",
        camp.colonists[0].status
    );
    // One for this hut, one for the older hut's own order.
    stock(&mut m, TERMINAL_BLOCK, 2);
    assert!(
        run(&mut camp, &mut m, 6000, |c, _| done(c)),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(m.block(cell[0]), block(TERMINAL_BLOCK));
    camp.plan_net(&m);
    let wp = camp
        .workplaces
        .iter()
        .find(|w| w.origin == [-32, 64, 32])
        .unwrap();
    assert_eq!(camp.network_terminal(wp.station), Some(cell[0]));
    assert!(
        !terminal_orders(&camp).contains(&cell[0]),
        "no second order"
    );
}

#[test]
fn an_upgrade_and_a_repair_keep_the_terminal_in_the_order() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let hut = stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    camp.plan_net(&m);
    let first = camp
        .network_terminal(station(&camp, hut))
        .expect("built with the hut");
    let up = camp
        .upgrade(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    let cell = wanted(&camp, up);
    assert_eq!(cell.len(), 1);
    let o = order(&camp, up);
    let free = (0..o.blueprint.parts.len() - 1).all(|i| {
        let part = &o.blueprint.parts[i];
        let at = o.part_pos(i);
        let upper = blueprint::second_half(&part.block, at, part.facing);
        at != first && upper.is_none_or(|half| half.0 != first)
    });
    if free {
        assert_eq!(
            cell[0], first,
            "the same cell while the level leaves it free"
        );
    }
    finish(&mut camp, &mut m, up);
    camp.plan_net(&m);
    assert_eq!(camp.network_terminal(station(&camp, hut)), Some(cell[0]));
    let repair = camp
        .repair(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    assert_eq!(wanted(&camp, repair), cell);
    assert!(terminal_orders(&camp).is_empty());
}

#[test]
fn repairing_an_older_hut_under_a_hub_takes_in_its_terminal() {
    let (mut camp, mut m, _, hut) = colony();
    camp.plan_net(&m);
    let at = terminal_orders(&camp)[0];
    let repair = camp
        .repair(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    assert_eq!(wanted(&camp, repair), [at]);
}

#[test]
fn without_ae2_or_a_hub_an_order_holds_no_terminal() {
    let (mut camp, mut m) = networked();
    let lone = camp.add_order(oak("build", 1), HUT_AT, 0, None).unwrap();
    assert!(wanted(&camp, lone).is_empty(), "no hub");
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    camp.rt.ae2 = false;
    let bare = camp.add_order(small_hut(), [-32, 64, 32], 0, None).unwrap();
    assert!(wanted(&camp, bare).is_empty(), "no AE2");
    camp.drop_terminal_parts(&m);
    assert_eq!(order(&camp, bare).blueprint, small_hut());
}

#[test]
fn losing_the_hub_in_the_middle_of_a_build_drops_the_terminal() {
    let (mut camp, mut m) = networked();
    let hub = stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let new = camp.add_order(small_hut(), [-32, 64, 32], 0, None).unwrap();
    let cell = wanted(&camp, new)[0];
    camp.drop_terminal_parts(&m);
    assert_eq!(wanted(&camp, new), [cell], "kept while the hub stands");
    camp.workplaces.retain(|w| w.id != hub);
    camp.tick(&mut m);
    assert!(wanted(&camp, new).is_empty());
    assert_eq!(order(&camp, new).blueprint, small_hut());
}

#[test]
fn a_terminal_that_already_stands_stays_in_the_order_without_a_hub() {
    let (mut camp, mut m) = networked();
    let hub = stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let new = camp.add_order(small_hut(), [-32, 64, 32], 0, None).unwrap();
    let cell = wanted(&camp, new)[0];
    m.blocks.insert(cell, block(TERMINAL_BLOCK));
    camp.workplaces.retain(|w| w.id != hub);
    camp.drop_terminal_parts(&m);
    assert_eq!(wanted(&camp, new), [cell]);
}

#[test]
fn an_older_hut_with_no_free_cell_says_why_and_is_tried_again() {
    let (mut camp, mut m, _, hut) = colony();
    let around = |d: i32| [HUT_AT[0] + d, HUT_AT[1] + d.signum() * 2, HUT_AT[2] + d];
    let zone = camp
        .add_zone(
            ZoneKind::Restricted,
            around(-net_hub::REACH),
            around(net_hub::REACH),
        )
        .unwrap();
    camp.plan_net(&m);
    assert!(terminal_orders(&camp).is_empty());
    let why = camp.rt.net_why.get(&HUT_AT).map(|l| l.key);
    assert_eq!(
        why,
        Some("message.foundry_settlements.net_terminal_no_cell")
    );
    let page = crate::core::ui::hut::view(
        &camp,
        crate::core::screens::Screen::Hut(hut),
        MEMBER,
        &Default::default(),
        0,
    );
    assert!(format!("{:?}", page.unwrap().0).contains("net_terminal_no_cell"));
    camp.remove_zone(zone);
    m.time += 1200;
    camp.plan_net(&m);
    assert_eq!(terminal_orders(&camp).len(), 1);
    assert!(camp.rt.net_why.is_empty());
}

#[test]
fn a_refused_terminal_order_says_why() {
    let (mut camp, m, _, _) = colony();
    camp.plan_net(&m);
    let at = terminal_orders(&camp)[0];
    camp.block_orders.clear();
    camp.add_zone(ZoneKind::Restricted, at, at).unwrap();
    camp.plan_net(&m);
    assert!(terminal_orders(&camp).is_empty());
    let why = camp.rt.net_why.get(&HUT_AT).map(|l| l.key);
    assert_eq!(
        why,
        Some("message.foundry_settlements.net_terminal_refused")
    );
}

/// A hut older than the hub whose standing terminal a neighbour's plot has since taken in.
fn crowded_hut() -> (Camp, Mock, u32, Pos) {
    let (mut camp, mut m, _, hut) = colony();
    let levels = [oak("build", 2)];
    let (_, max) = crate::core::placement::footprint(&oak("build", 1), HUT_AT, 0, &levels);
    let at = [max[0] + 1, HUT_AT[1], HUT_AT[2]];
    let mut neighbour = small_hut();
    neighbour.name = "shed".into();
    neighbour.parts.retain(|p| p.at == [0, 0, 0]);
    camp.add_order(neighbour, at, 0, None).unwrap();
    m.blocks.insert(at, block(TERMINAL_BLOCK));
    camp.net.huts.push(HutTerminal {
        hut: HUT_AT,
        at,
        standing: true,
    });
    (camp, m, hut, at)
}

#[test]
fn a_terminal_in_a_neighbours_plot_refuses_no_repair_or_upgrade() {
    let (mut camp, _, hut, at) = crowded_hut();
    let repair = camp
        .repair(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    assert_eq!(wanted(&camp, repair), [at]);
    let (mut camp, _, hut, at) = crowded_hut();
    let up = camp
        .upgrade(hut, None, |_, _, level| Some(oak("build", level)))
        .unwrap();
    assert_eq!(wanted(&camp, up), [at]);
}

#[test]
fn a_terminal_beside_its_hut_is_outside_the_plot_and_still_covered() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let origin = [-24, 64, -24];
    let mut table = small_hut();
    table
        .parts
        .retain(|p| p.block == "minecraft:crafting_table");
    let id = camp.add_order(table, origin, 0, None).unwrap();
    let cell = wanted(&camp, id)[0];
    let table_at = [origin[0], origin[1] + 1, origin[2]];
    assert_eq!(order(&camp, id).plot(), (table_at, table_at));
    let mut shed = small_hut();
    shed.name = "shed".into();
    shed.parts.retain(|p| p.at == [0, 0, 0]);
    assert_eq!(
        camp.add_order(shed, cell, 0, None).map_err(|l| l.key),
        Err("error.foundry_settlements.overlaps_building".into())
    );
    let claim = crate::core::claims::Claim::of(&camp);
    assert!(crate::core::preview::check_plot(&camp, &claim, (cell, cell)).is_err());
    // Another hut that had the cell on record is given a different one.
    let other = [-24, 64, -12];
    camp.net.huts.push(HutTerminal {
        hut: other,
        at: cell,
        standing: false,
    });
    let mut bp = small_hut();
    camp.fit_terminal(&mut bp, other, 0);
    let terminal = bp.parts.iter().find(|p| p.block == TERMINAL_BLOCK).unwrap();
    assert_ne!(
        [
            other[0] + terminal.at[0],
            other[1] + terminal.at[1],
            other[2] + terminal.at[2]
        ],
        cell
    );
    // Removing the hut lifts the cable under its terminal too.
    finish(&mut camp, &mut m, id);
    camp.road_cable.cells.insert(below(cell));
    m.blocks.insert(below(cell), block(CABLE_BLOCK));
    let wp = camp.workplaces.iter().find(|w| w.origin == origin).unwrap();
    let remove = camp.remove_building(wp.id, None, |_, _, _| None).unwrap();
    let o = camp.orders.iter().position(|o| o.id == remove).unwrap();
    let mut board = Vec::new();
    camp.plan_remove(o, &m, &mut board, 1);
    assert!(board.iter().any(|job| job.at == below(cell)));
}

#[test]
fn a_missing_terminal_holds_back_no_other_block() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Build).unwrap();
    let mut bp = small_hut();
    for at in [[-1, 1, -1], [1, 1, 1]] {
        let mut wall = bp.parts[0].clone();
        wall.at = at;
        bp.parts.push(wall);
    }
    let new = camp.add_order(bp, [-32, 64, 32], 0, None).unwrap();
    let cell = wanted(&camp, new)[0];
    let o = order(&camp, new);
    let rest: Vec<(Pos, BlockView)> = (0..o.blueprint.parts.len())
        .filter(|&i| o.blueprint.parts[i].block != TERMINAL_BLOCK)
        .map(|i| (o.part_pos(i), block(&o.blueprint.parts[i].block)))
        .collect();
    stock(&mut m, "minecraft:cobblestone", 11);
    stock(&mut m, "minecraft:crafting_table", 1);
    let built = |_: &Camp, m: &Mock| rest.iter().all(|(at, want)| m.block(*at) == *want);
    assert!(
        run(&mut camp, &mut m, 6000, built),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(m.block(cell), BlockView::Air);
}

#[test]
fn a_recorded_cell_over_a_fitting_is_not_kept() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let origin = [-24, 64, -24];
    camp.net.huts.push(HutTerminal {
        hut: origin,
        at: [origin[0], origin[1] + 2, origin[2]],
        standing: false,
    });
    let mut bp = small_hut();
    camp.fit_terminal(&mut bp, origin, 0);
    let terminal = bp.parts.iter().find(|p| p.block == TERMINAL_BLOCK).unwrap();
    assert_ne!(terminal.at, [0, 2, 0], "the crafting table is under it");
}

#[test]
fn losing_the_hub_withdraws_terminal_orders_and_no_other() {
    let (mut camp, mut m) = networked();
    let second = [-16, 65, 16];
    stand(&mut camp, &mut m, oak("build", 1), HUT_AT);
    stand(&mut camp, &mut m, oak("build", 1), second);
    let (torch_at, terminal_at) = ([3, 64, 3], [5, 64, 3]);
    for (hut, at, id) in [
        (HUT_AT, torch_at, "minecraft:torch"),
        (second, terminal_at, TERMINAL_BLOCK),
    ] {
        camp.net.huts.push(HutTerminal {
            hut,
            at,
            standing: false,
        });
        let place = BlockOrderKind::Place {
            item: id.into(),
            block: id.into(),
        };
        camp.add_block_order(&m, camp.owner, at, place).unwrap();
    }
    camp.plan_net(&m);
    let left: Vec<Pos> = camp.block_orders.iter().map(|o| o.pos).collect();
    assert_eq!(left, [torch_at]);
}

#[test]
fn waiting_terminals_gather_the_held_ground_once_a_pass() {
    let (mut camp, mut m) = networked();
    for i in 0..50 {
        let origin = [-56 + 6 * (i % 10), 64, -56 + 8 * (i / 10)];
        stand(&mut camp, &mut m, small_hut(), origin);
    }
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    for _ in 0..2 {
        net_hub::HELD_SCANS.set(0);
        camp.plan_net(&m);
        assert_eq!(net_hub::HELD_SCANS.get(), 1);
        assert_eq!(camp.net.huts.iter().filter(|t| !t.standing).count(), 50);
    }
}

#[test]
fn an_upgrade_does_not_clear_an_unfinished_huts_outside_terminal() {
    let (mut camp, mut m) = networked();
    stand(&mut camp, &mut m, oak("networkhub", 1), HUB_AT);
    let origin = [-24, 64, -24];
    let mut table = small_hut();
    table
        .parts
        .retain(|p| p.block == "minecraft:crafting_table");
    let id = camp.add_order(table, origin, 0, None).unwrap();
    let cell = wanted(&camp, id)[0];
    m.blocks.insert(cell, block(TERMINAL_BLOCK));
    // A neighbour one cell further out whose room to clear is that cell.
    let at = [2 * cell[0] - origin[0], cell[1], 2 * cell[2] - origin[2]];
    let mut shed = small_hut();
    shed.name = "shed".into();
    shed.parts.retain(|p| p.at == [0, 0, 0]);
    shed.volume = Some(blueprint::Volume {
        min: [cell[0] - at[0], 0, cell[2] - at[2]],
        size: [1, 1, 1],
        runs: vec![(1 << 2) | 1],
    });
    let shed = camp.add_order(shed, at, 0, None).unwrap();
    assert!(!camp.survey(order(&camp, shed), &m).dig.contains(&cell));
    camp.orders.retain(|o| o.id != id);
    assert!(camp.survey(order(&camp, shed), &m).dig.contains(&cell));
}
