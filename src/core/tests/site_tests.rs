//! Issue #213: builders clear the footprint, excavate a sunk building and never dig protected blocks.

use super::*;
use crate::core::jobs::Detail;

const STONE: &str = "minecraft:stone";
const DIRT: &str = "minecraft:dirt";

fn block(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

/// A workshop ordered 3 blocks into the ground (the mock is dirt below y 64).
fn sunk() -> (Camp, Mock, BuildOrder) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.insert(STOCK, blueprint::workshop().bill());
    let id = camp.add_order(blueprint::workshop(), [20, 61, 0], 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    (camp, m, order)
}

/// Every cell the blueprint wants as air.
fn air(order: &BuildOrder) -> Vec<Pos> {
    order.blueprint.volume.as_ref().unwrap().air().map(|p| order.at(p)).collect()
}

fn mine(camp: &Camp, order: u32) -> usize {
    camp.rt.board.iter().filter(|j| matches!(&j.key, JobKey::Place { order: o, .. } | JobKey::Clear { order: o, .. } if *o == order)).count()
}

#[test]
fn a_sunk_building_digs_every_solid_block_in_its_air_before_any_block_goes_up() {
    let (mut camp, mut m, order) = sunk();
    let inside: Vec<Pos> = air(&order).into_iter().filter(|p| m.block(*p) != BlockView::Air).collect();
    assert!(!inside.is_empty());
    let survey = camp.survey(&order, &m);
    assert!(inside.iter().all(|p| survey.dig.contains(p)), "{survey:?}");
    assert!(survey.dig.windows(2).all(|w| w[0][1] >= w[1][1]), "top-down");
    camp.tick(&mut m);
    assert!(mine(&camp, order.id) > 0);
    assert!(!camp.rt.board.iter().any(|j| matches!(j.detail, Detail::Place { .. })));
    let placed = |m: &Mock| (0..order.blueprint.parts.len()).any(|i| m.block(order.part_pos(i)).id() == Some(order.blueprint.parts[i].block.as_str()));
    assert!(run(&mut camp, &mut m, 40_000, |_, m| placed(m)), "nothing was placed");
    assert!(survey.dig.iter().all(|p| m.broken.contains(p)), "placed before the site was clear");
    let kept: u32 = m.containers.values().chain(m.cargo.values()).filter_map(|c| c.get(DIRT)).sum();
    assert!(kept > 0, "the dug dirt is kept");
}

#[test]
fn a_protected_block_stops_the_plan_until_it_is_gone() {
    for (id, chest) in [("minecraft:chest", true), ("foundry_settlements:town_hall", false), ("foundry_settlements:hut_farm", false), ("minecraft:bedrock", false)] {
        let (mut camp, mut m, order) = sunk();
        let at = air(&order)[0];
        m.blocks.insert(at, block(id));
        if chest {
            m.containers.insert(at, Counts::new());
        }
        assert_eq!(camp.survey(&order, &m).blocked, Some((at, id.to_owned())), "{id}");
        run(&mut camp, &mut m, 200, |_, _| false);
        assert_eq!(mine(&camp, order.id), 0, "{id}");
        assert!(m.broken.is_empty(), "{id}");
        assert!(camp.rt.notices.len() == 1 && camp.rt.notices[0].to_english().contains("is paused"), "told once: {id}");
        m.blocks.insert(at, BlockView::Air);
        m.containers.remove(&at);
        assert!(run(&mut camp, &mut m, 200, |c, _| mine(c, order.id) > 0), "{id}");
    }
}

#[test]
fn an_upgrade_takes_its_empty_chest_and_stops_at_a_full_one() {
    let (camp, mut m, mut order) = sunk();
    order.clear = true;
    let at = air(&order)[0];
    m.blocks.insert(at, block("minecraft:chest"));
    m.containers.insert(at, Counts::new());
    assert!(camp.survey(&order, &m).dig.contains(&at));
    m.containers.insert(at, Counts::from([(STONE.to_owned(), 1)]));
    assert!(camp.survey(&order, &m).blocked.is_some());
}

#[test]
fn rock_is_dug_with_a_pickaxe_so_it_drops() {
    let (mut camp, mut m, order) = sunk();
    let at = camp.survey(&order, &m).dig[0];
    m.blocks.insert(at, block(STONE));
    camp.tick(&mut m);
    let job = camp.rt.board.iter().find(|j| j.at == at).map(|j| j.detail.clone());
    assert!(matches!(job, Some(Detail::Clear { tool: Some(ToolKind::Pickaxe) })), "{job:?}");
}

#[test]
fn a_repair_clears_no_room() {
    let (camp, m, mut order) = sunk();
    let rooms = air(&order);
    order.kind = crate::core::construction::Kind::Repair;
    let survey = camp.survey(&order, &m);
    let door_top = [order.origin[0], order.origin[1] + 2, order.origin[2] + 2];
    assert!(survey.dig.iter().all(|p| *p == door_top || !rooms.contains(p)), "{survey:?}");
}

#[test]
fn imported_buildings_carry_their_air_cells() {
    let text = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json");
    let bp = Blueprint::from_import("residence_1", "medievaloak", text).unwrap();
    let volume = bp.volume.as_ref().unwrap();
    assert_eq!((volume.min, volume.size), ([-2, -2, -5], [14, 19, 15]));
    let air: std::collections::HashSet<Pos> = volume.air().collect();
    assert!(air.contains(&[0, 10, 0]) && !air.is_empty());
    assert!(air.iter().all(|p| p[1] > volume.min[1]), "the bottom layer is ground, never dug for room");
}
