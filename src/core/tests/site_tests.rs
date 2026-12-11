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

#[test]
fn a_high_building_fills_hollow_ground_before_placing_parts() {
    use crate::core::blueprint::{Part, Volume};
    use crate::core::construction::Stage;
    let bp = Blueprint {
        name: "pier".into(),
        parts: vec![Part { at: [0, 1, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() }],
        style: None,
        graves: Vec::new(),
        // 2x2x1 box at min [0, -1, 0]: y=-1 has 2 solid-ground cells (kind 2), y=0 has 2 solid-ground cells (kind 2).
        volume: Some(Volume { min: [0, -1, 0], size: [2, 2, 1], runs: vec![(4 << 2) | 2] }),
    };
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.insert(STOCK, Counts::from([("minecraft:oak_planks".into(), 4), (DIRT.into(), 10)]));
    // Placed at y=66: y=65 and y=66 are air in Mock (dirt is below y=64). Put one existing solid stone at [21, 65, 0].
    m.blocks.insert([21, 65, 0], block(STONE));
    let id = camp.add_order(bp, [20, 66, 0], 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    let survey = camp.survey(&order, &m);
    assert_eq!(survey.fill, vec![[20, 65, 0], [20, 66, 0]], "bottom-up, only under the part, skipping existing stone");
    camp.tick(&mut m);
    let o = camp.orders.iter().find(|o| o.id == id).unwrap();
    assert_eq!(o.stage, Stage::Fill);
    assert!(camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Fill { order, .. } if order == id)));
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Place { order, .. } if order == id)));
    let part_pos = order.part_pos(0);
    assert!(run(&mut camp, &mut m, 40_000, |_, m| m.block(part_pos).id() == Some("minecraft:oak_planks")), "part was never placed");
    for p in &survey.fill {
        assert_eq!(m.block(*p).id(), Some(DIRT), "fill cell {p:?} should be dirt");
    }
    assert_eq!(m.block([21, 65, 0]).id(), Some(STONE), "existing solid ground untouched");
}

#[test]
fn clearing_shows_in_work_order_progress_and_activity_tab() {
    use crate::core::construction::Stage;
    use crate::core::screens::Live;
    use crate::core::ui::{activity, lane_c::Ext, orders};
    let (mut camp, mut m, order) = sunk();
    let dig_total = camp.survey(&order, &m).dig.len() as u32;
    let parts_total = order.blueprint.parts.len() as u32;
    assert!(dig_total > 0);
    camp.tick(&mut m);
    let o = camp.orders.iter().find(|o| o.id == order.id).unwrap();
    assert_eq!(o.stage, Stage::Clear);
    assert_eq!(camp.order_progress(o, &m), (0, dig_total + parts_total));
    // Digging one block advances the order's progress while still in Clearing.
    let first = camp.survey(o, &m).dig[0];
    m.blocks.insert(first, BlockView::Air);
    let (done, total) = camp.order_progress(o, &m);
    assert_eq!((done, total), (1, dig_total + parts_total));
    let mut live = Live::default();
    live.orders.push((o.id, done, total));
    let view = orders::orders(&camp, &live, &mut Ext::default());
    assert_eq!(view.rows[0].placed, 1);
    assert_eq!(view.rows[0].total, dig_total + parts_total);
    assert!(format!("{:?}", view.rows[0].what).contains("order.stage.clear"), "{:?}", view.rows[0].what);
    // Activity tab shows the builder's clearing step.
    assert!(run(&mut camp, &mut m, 50, |c, _| matches!(c.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Clear { .. })))));
    let phrase = activity::activity_phrase(&camp, &camp.colonists[0]);
    assert!(matches!(&phrase, crate::core::ui::view::Txt::Key { key, .. } if key == "job.foundry_settlements.clear"), "activity phrase should show clearing: {phrase:?}");
}

fn part(at: Pos, id: &str) -> blueprint::Part {
    blueprint::Part { at, block: id.into(), item: id.into(), facing: None, props: Vec::new() }
}

#[test]
fn dug_stone_fills_the_ground_when_dirt_is_short() {
    use crate::core::blueprint::Volume;
    let bp = Blueprint {
        name: "pier".into(),
        parts: vec![part([0, 1, 0], "minecraft:oak_planks")],
        style: None,
        graves: Vec::new(),
        volume: Some(Volume { min: [0, -1, 0], size: [2, 2, 1], runs: vec![(4 << 2) | 2] }),
    };
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.insert(STOCK, Counts::from([("minecraft:oak_planks".into(), 4), (site::FILL_STONE.into(), 10)]));
    let id = camp.add_order(bp, [20, 66, 0], 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    let cells = camp.survey(&order, &m).fill;
    assert_eq!(cells.len(), 2);
    camp.tick(&mut m);
    let fills: Vec<&str> = camp.rt.board.iter().filter_map(|j| match &j.detail { Detail::Place { item, .. } if matches!(j.key, JobKey::Fill { .. }) => Some(item.as_str()), _ => None }).collect();
    assert_eq!(fills, vec![site::FILL_STONE; 2], "cobblestone fills what dirt cannot");
    assert!(camp.rt.build_supply.order_missing(id).is_empty(), "nothing is missing");
    assert!(run(&mut camp, &mut m, 40_000, |_, m| m.block(order.part_pos(0)).id() == Some("minecraft:oak_planks")));
    for p in &cells {
        assert_eq!(m.block(*p).id(), Some(site::FILL_STONE));
    }
}

#[test]
fn a_wall_is_held_back_while_its_door_cannot_be_finished() {
    let bp = Blueprint {
        name: "hut".into(),
        parts: vec![
            part([0, 0, 0], "minecraft:oak_planks"),
            part([1, 1, 0], "minecraft:stone"),
            part([1, 2, 0], "minecraft:stone"),
            part([2, 1, 0], "minecraft:oak_door"),
            part([3, 3, 0], "minecraft:oak_planks"),
        ],
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap();
    let open: Vec<usize> = (0..5).collect();
    let door = vec![("minecraft:oak_door".to_owned(), 1)];
    assert_eq!(construction::wall_holds(order, &open, &door, false), vec![1, 2], "walls at door height wait, floor and roof do not");
    assert!(construction::wall_holds(order, &open, &[], false).is_empty(), "nothing short, nothing held");
    assert!(construction::wall_holds(order, &open, &door, true).is_empty(), "manual mode places as told");
    let wall = vec![("minecraft:stone".to_owned(), 1)];
    assert!(construction::wall_holds(order, &open, &wall, false).is_empty(), "the short wall block is itself not held, and no other solid shares its layer");
}

#[test]
fn the_first_loads_reach_the_staging_chest_before_the_first_block() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[1].priorities.set(Work::Haul, 1);
    camp.colonists[0].priorities.set(Work::Haul, 0);
    m.containers.insert(STOCK, Counts::from([("minecraft:oak_planks".into(), 4)]));
    m.containers.insert(STAGING, Counts::new());
    let bp = Blueprint { name: "slab".into(), parts: vec![part([0, 0, 0], "minecraft:oak_planks")], style: None, graves: Vec::new(), volume: None };
    let id = camp.add_order(bp, [0, 64, 0], 0, Some(STAGING)).unwrap();
    camp.tick(&mut m);
    let mine = |camp: &Camp, f: fn(&JobKey) -> bool| camp.rt.board.iter().filter(|j| f(&j.key)).count();
    assert_eq!(mine(&camp, |k| matches!(k, JobKey::Place { .. })), 0, "no block before the first load is staged");
    assert!(mine(&camp, |k| matches!(k, JobKey::Deliver { .. })) > 0, "a hauler is sent");
    m.containers.insert(STAGING, Counts::from([("minecraft:oak_planks".into(), 1)]));
    let at = camp.orders.iter().find(|o| o.id == id).unwrap().part_pos(0);
    assert!(run(&mut camp, &mut m, 5_000, |_, m| m.block(at).id() == Some("minecraft:oak_planks")), "the builder starts once it is staged");
}
