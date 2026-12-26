//! The hut page's Repair, Remove and builder-mode buttons (B3 hut UI).

use super::blueprint::{self, Blueprint, Part};
use super::camp::*;
use super::construction::Kind;
use super::permissions::Action;
use super::screens::{self, Click, Live, Screen};
use super::ui::build::Targets;
use super::ui::paper::{PaperView, Row};
use super::ui::paper_tests::{built, control_at, en};
use super::*;

fn built_hut(camp: &mut Camp, work: Work) -> u32 {
    let first = camp.place_order(blueprint::hut(work, 1), [0, 64, 0], 0, None, &[], None).unwrap();
    camp.finish_order(first, 1);
    camp.workplaces[0].id
}

/// The hut window's Build tab (`Settings` for the builder mode).
fn hut(camp: &Camp, wp: u32) -> (PaperView, Targets) {
    built(camp, Screen::HutTab(wp, 2), &Live::default())
}

fn settings(camp: &Camp, wp: u32) -> (PaperView, Targets) {
    built(camp, Screen::HutTab(wp, 3), &Live::default())
}

/// The text of the button standing for `click` (its row's title, its label and tooltip).
fn button((page, targets): &(PaperView, Targets), click: &Click) -> String {
    let (row, cell, _) = super::ui::paper::placed(&targets.rows).find(|(_, _, c)| *c == click).expect("the button");
    let Row::Choice { title, .. } = &page.rows[row] else { panic!("{:?}", page.rows[row]) };
    let shown = control_at(&page.rows, row, cell);
    [en(title), shown.label, shown.tip].join(" | ")
}

#[test]
fn repair_click_orders_the_styled_building_of_the_hut() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let wid = built_hut(&mut camp, Work::Farm);
    camp.workplaces[0].style = Some("nordic".into());
    assert!(hut(&camp, wid).1.offers(&Click::HutRepair { wp: wid }));
    // The lookup gets the workplace's style, building and level, as `/foundry repair` gives it.
    let asked = std::cell::RefCell::new(Vec::new());
    let styled = |s: &str, b: &str, l: u8| {
        asked.borrow_mut().push((s.to_owned(), b.to_owned(), l));
        Some(Blueprint { name: "nordic.farmer1".into(), parts: vec![Part { at: [0, 0, 0], block: "minecraft:stone".into(), item: "minecraft:stone".into(), facing: None, props: vec![] }], style: Some("nordic".into()), graves: Vec::new(), volume: None })
    };
    screens::apply_styled(&mut camp, Screen::Hut(wid), &Click::HutRepair { wp: wid }, false, &styled);
    assert_eq!(asked.borrow().len(), 1);
    assert_eq!((asked.borrow()[0].0.as_str(), asked.borrow()[0].2), ("nordic", 1));
    let order = camp.orders.iter().find(|o| !o.done).expect("a repair order");
    assert_eq!((order.kind, order.blueprint.name.as_str()), (Kind::Repair, "nordic.farmer1"));
    // A second order is refused while this one is open: the window says so.
    let busy = button(&hut(&camp, wid), &Click::HutRepair { wp: wid });
    assert!(busy.contains("open order"), "{busy}");
}

#[test]
fn remove_needs_a_second_click_within_five_seconds() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let wid = built_hut(&mut camp, Work::Farm);
    let click = Click::HutRemove { wp: wid };
    assert!(hut(&camp, wid).1.offers(&click));
    camp.rt.last_tick = Some(1000);
    screens::apply(&mut camp, Screen::Hut(wid), &click, false);
    assert!(!camp.orders.iter().any(|o| !o.done && o.kind == Kind::Remove), "the first click only asks");
    assert!(button(&hut(&camp, wid), &click).contains("again"));
    // Too late: it asks again instead of removing.
    camp.rt.last_tick = Some(1000 + super::work_orders_ui::CONFIRM_TICKS + 1);
    screens::apply(&mut camp, Screen::Hut(wid), &click, false);
    assert!(!camp.orders.iter().any(|o| !o.done && o.kind == Kind::Remove));
    // In time: the order is made.
    camp.rt.last_tick = Some(1000 + super::work_orders_ui::CONFIRM_TICKS + 10);
    screens::apply(&mut camp, Screen::Hut(wid), &click, false);
    assert!(camp.orders.iter().any(|o| !o.done && o.kind == Kind::Remove));
    // A hut remove arm never confirms an order's cancel (own key).
    assert_eq!(camp.rt.cancel_armed, None);
}

#[test]
fn builder_mode_button_toggles_auto_and_manual() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let wid = built_hut(&mut camp, Work::Build);
    let mode = Click::BuilderMode { wp: wid };
    assert!(!settings(&camp, wid).1.offers(&mode), "hidden until BUILDER_MODE is researched");
    camp.research.grant(crate::core::research_tree::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == "minecolonies:effects/buildermodeunlock")).unwrap().id.as_str());
    let now = |camp: &Camp| button(&settings(camp, wid), &Click::BuilderMode { wp: wid });
    assert!(now(&camp).starts_with("Building mode | Automatic"), "{}", now(&camp));
    screens::apply(&mut camp, Screen::Hut(wid), &Click::BuilderMode { wp: wid }, false);
    assert_eq!(modules::get(&camp, wid, "builder_mode"), "manual");
    assert!(now(&camp).starts_with("Building mode | Manual"), "{}", now(&camp));
    screens::apply(&mut camp, Screen::Hut(wid), &Click::BuilderMode { wp: wid }, true);
    assert!(now(&camp).starts_with("Building mode | Automatic"));
    // Other huts don't have it.
    let mut other = camp_with(1, &mut m);
    let farm = built_hut(&mut other, Work::Farm);
    assert!(!settings(&other, farm).1.offers(&Click::BuilderMode { wp: farm }));
}

#[test]
fn hut_buttons_need_manage_huts() {
    for click in [Click::HutRepair { wp: 1 }, Click::HutRemove { wp: 1 }, Click::BuilderMode { wp: 1 }] {
        assert_eq!(screens::click_needs(&click), Some(Action::ManageHuts));
    }
}

#[test]
fn hut_page_texts_exist_in_english_and_german() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let en: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/de_de.json")).unwrap();
    for key in ["builder_mode", "builder_mode_auto", "builder_mode_manual", "hut_repair", "hut_remove", "hut_remove_again", "hut_busy", "hut_upgrading"] {
        let key = format!("screen.foundry_settlements.{key}");
        assert!(en.get(&key).is_some() && de.get(&key).is_some(), "{key}");
    }
    for id in ["hut_repair", "hut_remove"] {
        assert!(en.get(&format!("item.foundry_settlements.{id}")).is_some());
        assert!(root.join(format!("assets/foundry_settlements/textures/item/{id}.png")).is_file());
    }
}
