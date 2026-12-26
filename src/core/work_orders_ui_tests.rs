//! M1-work-orders: the list, priority buttons, cancel and the builder, as the work orders window shows them.

use super::blueprint::{self, Blueprint, Part};
use super::permissions::{Action, Rank};
use super::screens::{self, Click, Live, Screen};
use super::ui::build::{self, Targets};
use super::ui::ids::{Act, Id};
use super::ui::view::Body;
use super::work_orders_ui::{self, Cancel};
use super::*;

fn bp(n: usize, block: &str) -> Blueprint {
    let parts = (0..n as i32).map(|x| Part { at: [x, 0, 0], block: block.into(), item: block.into(), facing: None, props: vec![] }).collect();
    Blueprint { name: "test_house".into(), parts, style: None, graves: Vec::new(), volume: None }
}

fn orders(camp: &mut Camp, n: i32) -> Vec<u32> {
    (0..n).map(|k| camp.add_order(bp(4, "minecraft:oak_planks"), [k * 200, 64, 0], 0, None).unwrap()).collect()
}

fn window(camp: &Camp, live: &Live) -> (Vec<crate::core::ui::orders::OrderRow>, Targets) {
    let (view, targets) = build::view(camp, Screen::WorkOrders(0), camp.owner, live, 0).unwrap();
    let Body::Orders(o) = view.body else { panic!("the work orders window") };
    (o.rows, targets)
}

fn rows(camp: &Camp) -> Vec<crate::core::ui::orders::OrderRow> {
    window(camp, &Live::default()).0
}

fn press(camp: &Camp, act: Act, row: u16) -> Option<Click> {
    build::resolve(&window(camp, &Live::default()).1, Id::new(act, row))
}

fn english(t: &crate::core::ui::view::Txt) -> String {
    let en: serde_json::Value = serde_json::from_str(include_str!("../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    t.render(&|k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned))
}

#[test]
fn list_sorts_by_priority_then_id() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ids = orders(&mut camp, 3);
    camp.set_priority(ids[2], 3).unwrap();
    let list: Vec<u32> = work_orders_ui::sorted(&camp).iter().map(|o| o.id).collect();
    assert_eq!(list, vec![ids[2], ids[0], ids[1]]);
    // A row per order: its priority buttons and cancel name that order.
    for (row, id) in [ids[2], ids[0], ids[1]].into_iter().enumerate() {
        assert_eq!(press(&camp, Act::OrderStep, row as u16 * 2 + 1), Some(Click::OrderStep { id, up: true }));
        assert_eq!(press(&camp, Act::OrderStep, row as u16 * 2), Some(Click::OrderStep { id, up: false }));
        assert_eq!(press(&camp, Act::OrderCancel, row as u16), Some(Click::OrderCancel { id }));
    }
    assert_eq!(press(&camp, Act::OrderStep, 6), None, "no fourth row");
    assert_eq!(press(&camp, Act::OrderCancel, 3), None);
    assert!(english(&rows(&camp)[0].name).starts_with(&format!("#{} test house", ids[2])));
    // Finished orders are not listed.
    camp.finish_order(ids[0], 1);
    assert_eq!(work_orders_ui::sorted(&camp).len(), 2);
}

#[test]
fn the_priority_buttons_step_one_and_clamp_whatever_mouse_button_pressed_them() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ids = orders(&mut camp, 2);
    let up = Click::OrderStep { id: ids[1], up: true };
    let down = Click::OrderStep { id: ids[1], up: false };
    for right in [false, true, false] {
        screens::apply(&mut camp, Screen::WorkOrders(0), &up, right);
    }
    assert_eq!(camp.orders[1].priority, 3, "a right click on + still raises");
    // B moved first, and its row follows it.
    assert_eq!(work_orders_ui::sorted(&camp)[0].id, ids[1]);
    assert_eq!(press(&camp, Act::OrderStep, 1), Some(up.clone()));
    assert_eq!(rows(&camp)[0].priority, 3);
    screens::apply(&mut camp, Screen::WorkOrders(0), &down, false);
    assert_eq!(camp.orders[1].priority, 2);
    for _ in 0..200 {
        screens::apply(&mut camp, Screen::WorkOrders(0), &up, false);
    }
    assert_eq!(camp.orders[1].priority, 99);
    for _ in 0..200 {
        screens::apply(&mut camp, Screen::WorkOrders(0), &down, false);
    }
    assert_eq!(camp.orders[1].priority, -9);
    // The window stays open.
    assert_eq!(screens::apply(&mut camp, Screen::WorkOrders(0), &up, false), Some(Screen::WorkOrders(0)));
}

#[test]
fn cancel_returns_staged_items_and_keeps_placed_blocks_and_needs_a_second_click() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.insert(STAGING, Counts::new());
    add(m.containers.get_mut(&STAGING).unwrap(), "minecraft:oak_planks", 20);
    let id = camp.add_order(bp(4, "minecraft:oak_planks"), [0, 64, 0], 0, Some(STAGING)).unwrap();
    let placed = camp.orders[0].part_pos(0);
    m.blocks.insert(placed, BlockView::Block { id: "minecraft:oak_planks".into(), mature: false });
    camp.tick(&mut m);
    // First click arms, a click on another barrier re-arms there, a late one starts over.
    assert_eq!(work_orders_ui::click_cancel(&mut camp, id), Cancel::Armed);
    assert!(rows(&camp)[0].armed, "the cancel button asks to be pressed again");
    assert_eq!(camp.orders.len(), 1);
    camp.rt.last_tick = Some(camp.rt.last_tick.unwrap() + work_orders_ui::CONFIRM_TICKS + 1);
    assert_eq!(work_orders_ui::click_cancel(&mut camp, id), Cancel::Armed, "5 seconds passed: ask again");
    assert_eq!(work_orders_ui::click_cancel(&mut camp, id), Cancel::Done);
    assert!(camp.orders.is_empty());
    assert_eq!(work_orders_ui::click_cancel(&mut camp, id), Cancel::Missing);
    assert!(matches!(m.block(placed), BlockView::Block { .. }), "placed blocks stay");
    // The staged planks are on their way back to the stockpile.
    assert_eq!(camp.rt.returns, vec![STAGING]);
    camp.tick(&mut m);
    assert!(m.containers[&STAGING].is_empty());
    assert_eq!(m.containers[&STOCK].get("minecraft:oak_planks"), Some(&20));
    // The plot is free again.
    assert!(camp.add_order(bp(4, "minecraft:oak_planks"), [0, 64, 0], 0, None).is_ok());
}

#[test]
fn cancelling_an_upgrade_keeps_the_hut_and_its_tier() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.research.unlocked.push("Masonry".into());
    let first = camp.place_order(blueprint::hut(Work::Farm, 1), [0, 64, 0], 0, None, &[], None).unwrap();
    camp.finish_order(first, 1);
    let wid = camp.workplaces[0].id;
    let up = camp.upgrade(wid, None, |_, _, _| None).unwrap();
    assert_eq!(camp.workplaces[0].upgrading, Some(up));
    assert_eq!(work_orders_ui::click_cancel(&mut camp, up), Cancel::Armed);
    assert_eq!(work_orders_ui::click_cancel(&mut camp, up), Cancel::Done);
    assert_eq!((camp.workplaces.len(), camp.workplaces[0].tier, camp.workplaces[0].upgrading), (1, 1, None));
    assert!(camp.upgrade(wid, None, |_, _, _| None).is_ok(), "it can be upgraded again");
}

#[test]
fn manage_huts_is_required_to_change_but_not_to_view() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ids = orders(&mut camp, 1);
    for click in [Click::OrderStep { id: ids[0], up: true }, Click::OrderCancel { id: ids[0] }] {
        assert_eq!(screens::click_needs(&click), Some(Action::ManageHuts));
    }
    assert_eq!(screens::click_needs(&Click::Open(Screen::WorkOrders(0))), None, "opening the list is only a view");
    let friend = 555u128;
    camp.permissions.set_rank(friend, Rank::Friend);
    assert!(camp.can(friend, Action::AccessHuts));
    assert!(!camp.can(friend, Action::ManageHuts));
    assert!(camp.can(camp.owner, Action::ManageHuts));
}

#[test]
fn builder_shows_the_claiming_colonist_and_waiting_otherwise() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ids = orders(&mut camp, 1);
    assert_eq!(rows(&camp)[0].builder, None);
    assert_eq!(press(&camp, Act::OrderBuilder, 0), None, "nobody to open");
    let c = camp.colonists[0].id;
    camp.orders.iter_mut().find(|o| o.id == ids[0]).unwrap().claimed_by = Some(c);
    assert_eq!(rows(&camp)[0].builder.as_deref(), Some("C0"));
    assert_eq!(press(&camp, Act::OrderBuilder, 0), Some(Click::Open(Screen::Colonist(c))));
}

#[test]
fn first_missing_item_is_shown() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    orders(&mut camp, 1);
    assert_eq!(english(&rows(&camp)[0].info), "Build at 0 64 0");
    camp.rt.build_need.insert("minecraft:oak_planks".into(), 3);
    let row = &rows(&camp)[0];
    assert_eq!(english(&row.info), "Needs 3 oak_planks");
    assert_eq!((english(&row.what).as_str(), row.placed, row.total, row.priority), ("Build - Solid", 0, 4, 0));
}

#[test]
fn every_order_is_listed_and_the_orders_page_links_to_the_window() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    orders(&mut camp, 17);
    assert_eq!(rows(&camp).len(), 17);
    let (_, hub) = crate::core::ui::build::view(&camp, Screen::Orders, camp.owner, &Live::default(), 0).unwrap();
    assert_eq!(hub.clicks().next(), Some(&Click::Open(Screen::WorkOrders(0))));
}

#[test]
fn chat_lines_list_each_order() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    assert_eq!(work_orders_ui::lines(&camp, &Live::default())[0].to_english(), "No open orders.");
    let ids = orders(&mut camp, 2);
    camp.set_priority(ids[1], 5).unwrap();
    let lines = work_orders_ui::lines(&camp, &Live { orders: vec![(ids[1], 2, 4)], ..Default::default() });
    assert_eq!(lines.len(), 2);
    assert!(lines[0].to_english().starts_with(&format!("#{} test house [Build, Solid 2/4, priority 5]", ids[1])), "{}", lines[0].to_english());
}
