//! `animals_tests::ui_tab`.

use super::super::{AnimalClick, AnimalData, HerdAnimal, Owner};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::{build, view::Body};
use crate::core::ui::paper::{Row, MAX_PAPER_ROWS};

#[test]
fn herd_page_lists_colony_animals_and_registers_slaughter_actions() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.herd.push(HerdAnimal {
        uuid: 42,
        kind: "minecraft:cow".into(),
        name: "Daisy".into(),
        data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() },
        ..Default::default()
    });
    let (view, targets) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).expect("herd page");
    assert!(matches!(view.body, Body::Letter(_) | Body::Stock(_)));
    assert!(targets.rows.contains(&Click::Animal(AnimalClick::Slaughter { uuid: 42 })));
}

#[test]
fn unloaded_animals_remain_visible_but_controls_are_disabled() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.herd.push(HerdAnimal { uuid: 42, kind: "minecraft:cow".into(), name: "Daisy".into(), data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    let (view, _) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).unwrap();
    let Body::Letter(paper) = view.body else { panic!("paper page") };
    assert!(paper.rows.iter().any(|r| matches!(r, Row::Header(_))));
    assert_eq!(paper.rows.iter().filter(|r| matches!(r, Row::Button { enabled: false, .. })).count(), 2);
}

#[test]
fn herd_pages_stay_within_wire_limit_and_reach_later_animals() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    for uuid in 0..40 {
        camp.herd.push(HerdAnimal { uuid, kind: "minecraft:cow".into(), data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    }
    let (first, targets) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).unwrap();
    let Body::Letter(first) = first.body else { panic!("paper page") };
    assert!(first.rows.len() < MAX_PAPER_ROWS);
    assert!(targets.rows.contains(&Click::Open(Screen::Animals(3))));
    let (_, next) = build::view(&camp, Screen::Animals(3), camp.owner, &Live::default(), 0).unwrap();
    assert!(next.rows.contains(&Click::Animal(AnimalClick::Slaughter { uuid: 39 })));
}

#[test]
fn action_requires_live_colony_ownership_membership_and_permission() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    let mut data = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    camp.herd.push(HerdAnimal { uuid: 42, data: data.clone(), ..Default::default() });
    assert!(super::super::ui_tab::eligible(&camp, 7, 42, &data));
    assert!(!super::super::ui_tab::eligible(&camp, 8, 42, &data));
    assert!(!super::super::ui_tab::eligible(&camp, 7, 43, &data));
    data.owner = Some(Owner::Colony(2));
    assert!(!super::super::ui_tab::eligible(&camp, 7, 42, &data));
    data.owner = Some(Owner::Player(8));
    assert!(!super::super::ui_tab::eligible(&camp, 7, 42, &data));
    data.owner = Some(Owner::Colony(1));
    data.corpse = Some(Default::default());
    assert!(!super::super::ui_tab::eligible(&camp, 7, 42, &data));
    data.corpse = None;
    camp.herd[0].data.owner = Some(Owner::Colony(2));
    assert!(!super::super::ui_tab::eligible(&camp, 7, 42, &data));
}

#[test]
fn herd_page_requires_access_huts_but_allows_read_only_friend() {
    use crate::core::permissions::{Action, Rank};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.herd.push(HerdAnimal { uuid: 42, data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    let live = Live::default();
    assert!(build::view(&camp, Screen::Animals(0), 8, &live, 0).is_none());
    camp.permissions.set_rank(8, Rank::Friend);
    assert!(camp.admits(8));
    assert!(!camp.can(8, Action::ManageHuts));
    assert!(build::view(&camp, Screen::Animals(0), 8, &live, 0).is_some());
    camp.permissions.set(Rank::Friend, Action::AccessHuts, false).unwrap();
    assert!(build::view(&camp, Screen::Animals(0), 8, &live, 0).is_none());
}

#[test]
fn away_animal_shows_the_last_seen_age_and_health_and_old_saves_load() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    let mut old: HerdAnimal = serde_json::from_str(r#"{"uuid":42,"name":"Daisy"}"#).expect("old row");
    assert_eq!((old.baby, old.health), (None, None));
    assert!(crate::core::animals::herd::see(&mut old, Some(true), Some((6.0, 10.0))));
    assert!(!crate::core::animals::herd::see(&mut old, None, None));
    old.data.owner = Some(Owner::Colony(1));
    camp.herd.push(old);
    let (view, _) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).unwrap();
    let Body::Letter(paper) = view.body else { panic!("paper page") };
    let rows = format!("{:?}", paper.rows);
    assert!(rows.contains("herd_away") && rows.contains("herd_young") && rows.contains("6.0/10.0"), "{rows}");
}
