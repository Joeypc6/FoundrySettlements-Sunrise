//! REPAIR-RP4: ghosts become builder work.

use super::super::blueprint::{self, Blueprint, Part};
use super::super::construction::Kind;
use super::super::damage::Cause;
use super::super::damage_repair::{Ordered, priority};
use super::super::fire;
use super::super::jobs::Detail;
use super::*;

const ORIGIN: Pos = [0, 64, 0];
const PLANKS: &str = "minecraft:oak_planks";
const LOG: &str = "minecraft:oak_log";
const DOOR: &str = "minecraft:oak_door";

fn part(at: Pos, block: &str, facing: Option<u8>, props: &[(&str, &str)]) -> Part {
    Part { at, block: block.to_owned(), item: block.to_owned(), facing, props: props.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

fn stand(m: &mut Mock, pos: Pos, block: &str, props: &[(&str, &str)]) {
    m.blocks.insert(pos, BlockView::Block { id: block.to_owned(), mature: false });
    m.props.retain(|k, _| k.0 != pos);
    for (k, v) in props {
        m.props.insert((pos, (*k).to_owned()), (*v).to_owned());
    }
}

/// A camp of one builder with a standing building of a log, two planks and a door.
fn built() -> (Camp, Mock) {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    let parts = vec![
        part([0, 0, 0], LOG, None, &[("axis", "y")]),
        part([1, 0, 0], PLANKS, None, &[]),
        part([2, 0, 0], PLANKS, None, &[]),
        part([3, 0, 0], DOOR, Some(0), &[]),
    ];
    let id = camp.add_order(Blueprint { name: "residence_1".into(), parts, style: None, graves: Vec::new(), volume: None }, ORIGIN, 0, None).unwrap();
    stand(&mut m, at(0), LOG, &[("axis", "y")]);
    stand(&mut m, at(1), PLANKS, &[]);
    stand(&mut m, at(2), PLANKS, &[]);
    stand(&mut m, at(3), DOOR, &[("half", "lower"), ("facing", "south")]);
    stand(&mut m, [3, 65, 0], DOOR, &[("half", "upper"), ("facing", "south")]);
    assert!(camp.finish_order(id, 0));
    camp.rt.damage.settings.delay = 0;
    (camp, m)
}

fn at(x: i32) -> Pos {
    [x, 64, 0]
}

fn lose(camp: &mut Camp, m: &mut Mock, pos: Pos) {
    assert!(camp.damage(m, pos, Cause::Other), "{pos:?}");
    m.blocks.insert(pos, BlockView::Air);
    m.props.retain(|k, _| k.0 != pos);
}

fn stock(m: &mut Mock, item: &str, n: u32) {
    add(m.containers.get_mut(&STOCK).unwrap(), item, n);
}

fn ghost_orders(camp: &Camp) -> Vec<&BuildOrder> {
    camp.orders.iter().filter(|o| o.ghosts).collect()
}

fn repair_jobs(camp: &Camp) -> usize {
    camp.rt.board.iter().filter(|j| matches!(j.detail, Detail::Place { .. } | Detail::Turn { .. })).count()
}

fn light(camp: &mut Camp, pos: Pos) {
    camp.fires.fires.push(fire::Fire { at: pos, block: PLANKS.into(), size: 0.5, hp: 100.0, flam: 1.0, cause: fire::Cause::Debug, next: u64::MAX, visual: None, incident: 0 });
}

#[test]
fn the_order_waits_for_the_quiet_delay() {
    let (mut camp, mut m) = built();
    camp.rt.damage.settings.delay = 100;
    m.time = 1000;
    lose(&mut camp, &mut m, at(1));
    camp.repair_tick(1099);
    assert!(ghost_orders(&camp).is_empty());
    camp.repair_tick(1120);
    let o = ghost_orders(&camp)[0];
    assert_eq!((o.kind, o.origin, o.rot, o.staging, o.priority, o.blueprint.name.as_str()), (Kind::Repair, ORIGIN, 0, None, 5, "residence_1"));
    assert_eq!(o.part_pos(0), at(1));
}

#[test]
fn without_auto_only_repair_now_orders_and_lifts_a_pause() {
    let (mut camp, mut m) = built();
    camp.rt.damage.settings.auto = false;
    lose(&mut camp, &mut m, at(1));
    camp.repair_tick(100);
    assert!(ghost_orders(&camp).is_empty());
    camp.damage.paused.push(ORIGIN);
    assert_eq!(camp.repair_now(), Ordered { orders: 1, held: 0 });
    assert!(camp.damage.paused.is_empty());
}

#[test]
fn a_players_cancel_accepts_change_and_updates_blueprint() {
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    camp.repair_tick(100);
    let id = ghost_orders(&camp)[0].id;
    assert!(camp.cancel_by_player(id));
    assert!(ghost_orders(&camp).is_empty());
    assert!(camp.damage.ghosts().is_empty(), "accepted change drops the ghost");
    assert_eq!(camp.footprint(at(1)), None, "accepted cell is removed from the building blueprint");
    camp.repair_tick(200);
    assert!(ghost_orders(&camp).is_empty());
    lose(&mut camp, &mut m, at(2));
    camp.repair_tick(300);
    assert_eq!(ghost_orders(&camp)[0].blueprint.parts.len(), 1, "new damage only repairs the new break, never the accepted one");
    assert_eq!(ghost_orders(&camp)[0].part_pos(0), at(2));
}

#[test]
fn priorities_follow_the_table() {
    let table = [("townhall", 8), ("builder", 7), ("warehouse", 7), ("farmer", 6), ("cook", 6), ("fisherman", 6), ("residence", 5), ("hospital", 5), ("guardtower", 4), ("barracks", 4), ("tavern", 3), ("library", 3)];
    for (id, want) in table {
        assert_eq!(priority(Some(id)), want, "{id}");
    }
    assert_eq!(priority(None), 3);
}

#[test]
fn a_builder_repairs_from_stock_and_the_order_leaves_no_trace() {
    let (mut camp, mut m) = built();
    let (places, chronicle) = (camp.workplaces.len(), camp.chronicle.len());
    lose(&mut camp, &mut m, at(1));
    lose(&mut camp, &mut m, at(2));
    stock(&mut m, PLANKS, 5);
    assert!(run(&mut camp, &mut m, 20_000, |c, _| c.damage.ghosts().is_empty() && c.orders.iter().all(|o| !o.ghosts)));
    assert_eq!((m.block(at(1)).id(), m.block(at(2)).id()), (Some(PLANKS), Some(PLANKS)));
    assert_eq!(total(&m, PLANKS), 5, "two of the five went into the wall");
    assert_eq!((camp.workplaces.len(), camp.chronicle.len(), camp.orders.len()), (places, chronicle, 1));
}

#[test]
fn a_turned_block_is_set_back_without_an_item() {
    let (mut camp, mut m) = built();
    camp.record_removed(ORIGIN, vec![super::super::damage::Seen { pos: at(0), block: LOG.into(), props: vec![("axis".into(), "y".into())], turned: true }], 0);
    stand(&mut m, at(0), LOG, &[("axis", "x")]);
    assert!(run(&mut camp, &mut m, 20_000, |c, _| c.damage.ghosts().is_empty() && c.orders.iter().all(|o| !o.ghosts)));
    assert_eq!(m.props.get(&(at(0), "axis".to_owned())).map(String::as_str), Some("y"));
    assert!(m.broken.is_empty() && m.direct.is_empty(), "nothing broken or placed");
}

#[test]
fn a_missing_material_is_asked_for() {
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    run(&mut camp, &mut m, 400, |_, _| false);
    assert_eq!(camp.rt.build_need.get(PLANKS), Some(&1));
    assert_eq!(ghost_orders(&camp).len(), 1);
    assert_eq!(camp.damage.ghosts().len(), 1);
}

#[test]
fn a_fire_holds_the_order_and_its_jobs() {
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    light(&mut camp, [3 + 8, 64, 0]);
    camp.repair_tick(100);
    assert!(ghost_orders(&camp).is_empty(), "no order beside a fire");
    assert_eq!(camp.repair_now(), Ordered { orders: 0, held: 1 });
    camp.fires.fires.clear();
    light(&mut camp, [3 + 9, 64, 0]);
    camp.repair_tick(200);
    assert_eq!(ghost_orders(&camp).len(), 1, "nine blocks off is not near");
    camp.fires.fires.clear();
    camp.tick(&mut m);
    assert_eq!(repair_jobs(&camp), 1);
    light(&mut camp, at(2));
    camp.rt.last_plan = None;
    m.advance();
    camp.tick(&mut m);
    assert_eq!(repair_jobs(&camp), 0);
    assert!(camp.colonists[0].task.as_ref().is_none_or(|t| !matches!(t.kind, TaskKind::Job(super::super::jobs::JobKey::Place { .. }))));
    camp.fires.fires.clear();
    camp.rt.last_plan = None;
    m.advance();
    camp.tick(&mut m);
    assert_eq!(repair_jobs(&camp), 1);
}

#[test]
fn more_damage_is_appended_and_a_door_is_one_part() {
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    camp.repair_tick(100);
    lose(&mut camp, &mut m, at(3));
    m.blocks.insert([3, 65, 0], BlockView::Air);
    camp.repair_tick(200);
    let o = ghost_orders(&camp)[0];
    assert_eq!(camp.damage.ghosts().len(), 3);
    assert_eq!((o.blueprint.parts.len(), o.part_pos(0), o.part_pos(1)), (2, at(1), at(3)));
    assert_eq!((o.blueprint.parts[1].facing, o.blueprint.parts[1].props.contains(&("half".into(), "lower".into()))), (Some(0), true));
}

#[test]
fn clear_redesign_upgrade_and_remove_cancel_without_pausing() {
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    lose(&mut camp, &mut m, at(2));
    camp.repair_tick(100);
    stand(&mut m, at(1), "minecraft:stone", &[]);
    assert!(camp.redesign(&m, at(1)));
    assert!(ghost_orders(&camp).is_empty() && camp.damage.paused.is_empty());
    camp.repair_tick(200);
    assert_eq!(ghost_orders(&camp)[0].blueprint.parts.len(), 1, "the redesigned cell is not in the new one");
    camp.forget_damage(Some(ORIGIN));
    assert!(ghost_orders(&camp).is_empty() && camp.damage.ghosts().is_empty() && camp.damage.paused.is_empty());

    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    let id = camp.place_order(blueprint::hut(Work::Farm, 1), ORIGIN, 0, None, &[], None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    for i in 0..o.blueprint.parts.len() {
        stand(&mut m, o.part_pos(i), &o.blueprint.parts[i].block, &[]);
    }
    assert!(camp.finish_order(id, 0));
    let wp = camp.workplaces[0].id;
    camp.rt.damage.settings.delay = 0;
    lose(&mut camp, &mut m, o.part_pos(0));
    camp.repair_tick(100);
    assert_eq!(ghost_orders(&camp).len(), 1);
    assert!(super::super::screens::hut_upgrade_gate(&camp, wp).is_ok(), "a repair order busies nothing");
    for remove in [false, true] {
        let mut camp: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
        let made = if remove { camp.remove_building(wp, None, |_, _, _| None) } else { camp.upgrade(wp, None, |_, _, _| None) };
        assert!(made.is_ok(), "{made:?}");
        assert!(ghost_orders(&camp).is_empty() && camp.damage.paused.is_empty());
    }
}

#[test]
fn finishing_two_repairs_in_one_pass_removes_both() {
    let (mut camp, mut m) = built();
    let id = camp.add_order(Blueprint { name: "residence_1".into(), parts: vec![part([0, 0, 0], PLANKS, None, &[])], style: None, graves: Vec::new(), volume: None }, [0, 64, 8], 0, None).unwrap();
    stand(&mut m, [0, 64, 8], PLANKS, &[]);
    assert!(camp.finish_order(id, 0));
    lose(&mut camp, &mut m, at(1));
    lose(&mut camp, &mut m, [0, 64, 8]);
    camp.repair_tick(100);
    assert_eq!(ghost_orders(&camp).len(), 2);
    stand(&mut m, at(1), PLANKS, &[]);
    stand(&mut m, [0, 64, 8], PLANKS, &[]);
    camp.rt.last_plan = None;
    camp.rt.damage.last_filled = Some(m.time);
    camp.tick(&mut m);
    assert!(ghost_orders(&camp).is_empty() && camp.damage.ghosts().is_empty());
    assert_eq!(camp.orders.len(), 2, "the standing buildings keep their orders");
}

#[test]
fn rp5_damaged_chat_fires_once_per_incident_and_throttles_600_ticks() {
    let (mut camp, mut m) = built();
    camp.rt.damage.settings.auto = false;
    m.time = 100;
    lose(&mut camp, &mut m, at(1));
    lose(&mut camp, &mut m, at(2));
    camp.damage_tick(&m, 100);
    let notes: Vec<_> = std::mem::take(&mut camp.rt.jail.notes);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].key, "message.foundry_settlements.building_damaged");
    assert_eq!(notes[0].en, "%s is damaged: %s blocks.");
    // Another hit within 600 ticks does not spam chat.
    m.time = 400;
    lose(&mut camp, &mut m, at(0));
    camp.damage_tick(&m, 400);
    assert!(camp.rt.jail.notes.is_empty());
    // After 600 ticks a new incident notifies again.
    m.time = 700;
    lose(&mut camp, &mut m, at(3));
    camp.damage_tick(&m, 700);
    let notes: Vec<_> = std::mem::take(&mut camp.rt.jail.notes);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].key, "message.foundry_settlements.building_damaged");
}

#[test]
fn broken_block_leaves_ghost_preview_visible_repair_order_and_uses_colony_stock() {
    let (mut camp, mut m) = built();
    assert!(camp.damage(&m, at(1), Cause::Player));
    m.blocks.insert(at(1), BlockView::Air);
    let ghosts = super::super::preview::repairs_near(std::slice::from_ref(&camp), [0.0, 64.0, 0.0], |p, want| m.block(p).id().is_some_and(|id| blueprint::same_block(id, want)), 64);
    assert_eq!(ghosts.len(), 1);
    assert!(ghosts[0].repair);
    assert_eq!(ghosts[0].parts.len(), 1);

    // Without stock: repair order is visible, needs planks, and builder cannot rebuild for free.
    run(&mut camp, &mut m, 400, |_, _| false);
    let visible = super::super::work_orders_ui::sorted(&camp);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].kind, Kind::Repair);
    assert_eq!(super::super::work_orders_ui::first_missing(&camp, visible[0]), Some((PLANKS.into(), 1)));
    assert_eq!(m.block(at(1)), BlockView::Air, "no free rebuild without colony stock");

    // Supplying stock lets the builder restore the block and clears the ghost.
    let before = total(&m, PLANKS);
    stock(&mut m, PLANKS, 2);
    assert!(run(&mut camp, &mut m, 20_000, |c, _| c.damage.ghosts().is_empty() && c.orders.iter().all(|o| !o.ghosts)));
    assert_eq!(m.block(at(1)).id(), Some(PLANKS));
    assert_eq!(total(&m, PLANKS), before + 2, "one plank moved from colony stock into the wall");
    assert_eq!(m.containers.get(&STOCK).and_then(|c| c.get(PLANKS)).copied().unwrap_or(0), 1);
}

#[test]
fn officer_cancel_and_clear_update_blueprint_and_hut_repair_respects_it() {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    let id = camp.place_order(blueprint::hut(Work::Farm, 1), ORIGIN, 1, None, &[], None).unwrap();
    let placed = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    for i in 0..placed.blueprint.parts.len() {
        stand(&mut m, placed.part_pos(i), &placed.blueprint.parts[i].block, &[]);
    }
    assert!(camp.finish_order(id, 0));
    let wp = camp.workplaces[0].id;
    let part_count = camp.standing_orders()[0].blueprint.parts.len();
    camp.rt.damage.settings.delay = 0;

    // Break one block, cancel its repair via work orders UI -> ghost gone and blueprint drops that part.
    let broken = placed.part_pos(1);
    assert!(camp.damage(&m, broken, Cause::Player));
    m.blocks.insert(broken, BlockView::Air);
    camp.repair_tick(100);
    let repair_id = ghost_orders(&camp)[0].id;
    camp.rt.last_tick = Some(100);
    assert_eq!(super::super::work_orders_ui::click_cancel(&mut camp, repair_id), super::super::work_orders_ui::Cancel::Armed);
    assert_eq!(super::super::work_orders_ui::click_cancel(&mut camp, repair_id), super::super::work_orders_ui::Cancel::Done);
    assert!(camp.damage.ghosts().is_empty());
    assert_eq!(camp.footprint(broken), None);
    assert_eq!(camp.standing_orders()[0].blueprint.parts.len(), part_count - 1);

    // Full hut Repair uses the updated standing blueprint and does not re-add the accepted break.
    let full_id = camp.repair(wp, None, |_, _, _| None).unwrap();
    let full = camp.orders.iter().find(|o| o.id == full_id).unwrap();
    assert_eq!(full.blueprint.parts.len(), part_count - 1);
    assert!((0..full.blueprint.parts.len()).all(|k| full.part_pos(k) != broken));
    assert!(camp.cancel_order(full_id));

    // Clear (forget_damage) also updates the blueprint.
    let broken2 = placed.part_pos(2);
    assert!(camp.damage(&m, broken2, Cause::Player));
    m.blocks.insert(broken2, BlockView::Air);
    assert_eq!(camp.forget_damage(Some(ORIGIN)), 1);
    assert_eq!(camp.footprint(broken2), None);
    assert_eq!(camp.standing_orders()[0].blueprint.parts.len(), part_count - 2);
}

#[test]
fn redesign_updates_standing_blueprint_and_only_officers_can_cancel() {
    use super::super::permissions::{Action, Rank};
    use super::super::screens::{Click, click_needs};

    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    stand(&mut m, at(1), "minecraft:stone", &[]);
    assert!(camp.redesign(&m, at(1)));
    let standing = camp.standing_orders()[0];
    let updated = standing.blueprint.parts.iter().enumerate().find(|(k, _)| standing.part_pos(*k) == at(1)).unwrap().1;
    assert_eq!(updated.block, "minecraft:stone");
    assert_eq!(updated.item, "minecraft:stone");

    let (officer, friend) = (2u128, 3u128);
    camp.permissions.set_rank(officer, Rank::Officer);
    camp.permissions.set_rank(friend, Rank::Friend);
    for click in [Click::OrderCancel { id: 1 }, Click::DamageClear { building: ORIGIN }] {
        assert_eq!(click_needs(&click), Some(Action::ManageHuts));
        assert!(camp.can(camp.owner, Action::ManageHuts));
        assert!(camp.can(officer, Action::ManageHuts));
        assert!(!camp.can(friend, Action::ManageHuts));
    }
}

#[test]
fn many_taken_blocks_send_one_chat_line_and_order_one_block_each() {
    let (mut camp, mut m) = built();
    camp.rt.damage.settings.auto = false;
    camp.rt.damage.settings.cap = usize::MAX;
    m.time = 100;
    for x in 0..300 {
        assert!(camp.record_taken([x, 80, 30], "minecraft:dirt".into(), Vec::new(), 100));
    }
    camp.damage_tick(&m, 100);
    assert_eq!(camp.rt.jail.notes.len(), 1);
    let before = camp.orders.len();
    let key = crate::core::mobs::enderman::TERRAIN_KEY;
    assert!(camp.repair_building(key));
    assert_eq!(camp.orders.len(), before + 300);
    camp.damage_tick(&m, 800);
    assert_eq!(camp.orders.len(), before + 300, "a planned block gets no second order");
    let first = camp.ghost_order(key).unwrap().id;
    assert!(camp.cancel_by_player(first));
    assert_eq!(camp.damage.ghosts().len(), 299);
    assert!(camp.damage.paused.is_empty(), "the other blocks still get repaired");
    camp.forget_damage(Some(key));
    assert!(camp.damage.ghosts().is_empty() && camp.ghost_order(key).is_none());
}

#[test]
fn a_new_build_order_sorts_before_an_older_terrain_repair() {
    let (mut camp, _) = built();
    assert!(camp.record_taken([3, 80, 30], "minecraft:dirt".into(), Vec::new(), 100));
    assert!(camp.repair_building(crate::core::mobs::enderman::TERRAIN_KEY));
    let terrain = camp.orders.last().unwrap().id;
    let bp = Blueprint { name: "shed".into(), parts: vec![part([0, 0, 0], PLANKS, None, &[])], style: None, graves: Vec::new(), volume: None };
    let new = camp.place_order(bp, [20, 64, 30], 0, None, &[], None).unwrap();
    let ids: Vec<u32> = crate::core::work_orders_ui::sorted(&camp).iter().map(|o| o.id).collect();
    assert_eq!(ids, vec![new, terrain]);
}

#[test]
fn a_block_order_waits_out_a_cell_awaiting_repair() {
    use super::super::jobs::{BlockOrder, BlockOrderKind};
    let (mut camp, mut m) = built();
    lose(&mut camp, &mut m, at(1));
    let put = || BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() };
    assert!(matches!(camp.add_block_order(&m, 7, at(1), put()), Err(Reason::Refused(_))), "a lost wall block is the repair's");
    stand(&mut m, at(1), "minecraft:dirt", &[]);
    let brk = BlockOrderKind::Break { expect: "minecraft:dirt".into() };
    assert!(matches!(camp.add_block_order(&m, 7, at(1), brk.clone()), Err(Reason::Refused(_))), "nor a wrong block standing in it");
    camp.block_orders.push(BlockOrder { id: 9, issuer: 7, pos: at(1), kind: brk, expected_state: Some("minecraft:dirt".into()) });
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(camp.block_orders.iter().all(|o| o.id != 9), "a saved order on a damaged cell is dropped");
}

#[test]
fn an_ordered_break_of_a_building_block_leaves_a_ghost_to_rebuild() {
    use super::super::jobs::BlockOrderKind;
    let (mut camp, mut m) = built();
    camp.add_block_order(&m, 7, at(1), BlockOrderKind::Break { expect: PLANKS.into() }).unwrap();
    let done = run(&mut camp, &mut m, 4000, |_, m| m.broken.contains(&at(1)));
    assert!(done, "{:?} / {}", m.broken, camp.colonists[0].status);
    assert_eq!(camp.damage.get(at(1)).map(|g| g.block.as_str()), Some(PLANKS));
    assert!(camp.ghost_order(ORIGIN).is_some() || camp.repair_building(ORIGIN));
}

#[test]
fn a_cell_whose_ghost_nothing_can_rebuild_takes_a_place_order_and_drops_the_ghost() {
    use super::super::damage::Seen;
    use super::super::jobs::BlockOrderKind;
    let (mut camp, mut m) = built();
    m.blocks.insert(at(1), BlockView::Air);
    m.props.retain(|k, _| k.0 != at(1));
    assert!(camp.record_removed(ORIGIN, vec![Seen { pos: at(1), block: "minecraft:spawner".into(), props: Vec::new(), turned: false }], 0));
    assert_eq!(camp.damage.get(at(1)).unwrap().item, None);
    stock(&mut m, "minecraft:cobblestone", 1);
    let put = BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() };
    camp.add_block_order(&m, 7, at(1), put).unwrap();
    let done = run(&mut camp, &mut m, 4000, |c, _| c.damage.get(at(1)).is_none());
    assert!(done, "{}", camp.colonists[0].status);
    assert_eq!(m.block(at(1)).id(), Some("minecraft:cobblestone"));
}

#[test]
fn a_siege_shell_leads_to_a_finished_repair() {
    use super::super::siege_camp::{MORALE, SUPPLY, SiegeCamp};
    const STONE: &str = "minecraft:stone";
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    let parts = (0..3).map(|x| part([x, 0, 0], STONE, None, &[])).collect();
    let id = camp.add_order(Blueprint { name: "residence_1".into(), parts, style: None, graves: Vec::new(), volume: None }, ORIGIN, 0, None).unwrap();
    for x in 0..3 {
        stand(&mut m, at(x), STONE, &[]);
    }
    assert!(camp.finish_order(id, 0));
    camp.rt.damage.settings.delay = 0;
    let barrel = [100, 64, 100];
    stand(&mut m, barrel, SUPPLY, &[]);
    camp.trade.events.siege = Some(SiegeCamp { faction: 0, origin: barrel, size: [13, 6, 13], supplies: vec![barrel], morale: MORALE, crew: Vec::new(), next_shell: 5, shells: 0 });
    camp.siege_camp_step(&mut m, 5);
    camp.trade.events.siege = None;
    let lost: Vec<Pos> = camp.damage.ghosts().iter().map(|g| g.pos).collect();
    assert!(!lost.is_empty() && camp.damage.ghosts().iter().all(|g| g.cause == Cause::Explosion));
    for &p in &lost {
        m.blocks.insert(p, BlockView::Air);
    }
    stock(&mut m, STONE, 5);
    assert!(run(&mut camp, &mut m, 20_000, |c, _| c.damage.ghosts().is_empty() && c.orders.iter().all(|o| !o.ghosts)));
    assert!(lost.iter().all(|&p| m.block(p).id() == Some(STONE)));
}

#[test]
fn grass_gone_to_dirt_asks_for_dirt_when_it_is_blown_up() {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    let parts = vec![part([0, 0, 0], "minecraft:grass_block", None, &[]), part([0, 1, 0], LOG, None, &[])];
    let id = camp.add_order(Blueprint { name: "residence_1".into(), parts, style: None, graves: Vec::new(), volume: None }, ORIGIN, 0, None).unwrap();
    stand(&mut m, ORIGIN, "minecraft:dirt", &[]);
    stand(&mut m, [0, 65, 0], LOG, &[]);
    assert!(camp.finish_order(id, 0));
    lose(&mut camp, &mut m, ORIGIN);
    let ghost = camp.damage.get(ORIGIN).unwrap();
    assert_eq!((ghost.block.as_str(), ghost.item.as_deref()), ("minecraft:dirt", Some("minecraft:dirt")));
}
