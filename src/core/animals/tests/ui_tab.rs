//! `animals_tests::ui_tab`.

use super::super::{AnimalClick, AnimalData, HerdAnimal, Owner};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::{build, view::Body};
use crate::core::ui::paper::{MAX_PAPER_ROWS, Row};
use crate::core::ui::paper_tests::control;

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
    assert!(targets.offers(&Click::Animal(AnimalClick::Slaughter { uuid: 42 })));
}

#[test]
fn unloaded_animals_remain_visible_but_controls_are_disabled() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.herd.push(HerdAnimal { uuid: 42, kind: "minecraft:cow".into(), name: "Daisy".into(), data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    let (view, _) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).unwrap();
    let Body::Letter(paper) = view.body else { panic!("paper page") };
    let away = crate::core::ui::view::Txt::key("screen.foundry_settlements.herd_away");
    let Some(Row::Choice { options, .. }) = paper.rows.iter().find(|r| matches!(r, Row::Choice { icon, .. } if icon == "minecraft:cow_spawn_egg")) else { panic!("{:?}", paper.rows) };
    assert_eq!(options.len(), 3);
    assert!(options.iter().all(|o| !o.enabled && o.tip.as_ref() == Some(&away)), "each says why: {options:?}");
}

#[test]
fn an_animal_with_a_caravan_cannot_be_marked_for_slaughter() {
    use super::super::ui_tab::HerdLive;
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    let data = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    camp.herd.push(HerdAnimal { uuid: 42, kind: "minecraft:donkey".into(), data: data.clone(), ..Default::default() });
    let live = Live { herd: vec![HerdLive { uuid: 42, baby: None, health: None, data, hunger: None }], ..Default::default() };
    let disabled = |camp: &Camp| {
        let (view, _) = build::view(camp, Screen::Animals(0), camp.owner, &live, 0).expect("herd page");
        let Body::Letter(paper) = view.body else { panic!("paper page") };
        paper.rows.iter().map(|r| if let Row::Choice { options, .. } = r { options.iter().filter(|o| !o.enabled).count() } else { 0 }).sum::<usize>()
    };
    let at_home = disabled(&camp);
    let mut car: crate::core::caravan::Caravan = serde_json::from_str(r#"{"id":3,"state":"Outbound"}"#).unwrap();
    car.animals = vec![42];
    camp.caravans.push(car);
    assert_eq!(disabled(&camp), at_home + 1);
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
    assert!(targets.offers(&Click::Open(Screen::Animals(3))));
    let (_, next) = build::view(&camp, Screen::Animals(3), camp.owner, &Live::default(), 0).unwrap();
    assert!(next.offers(&Click::Animal(AnimalClick::Slaughter { uuid: 39 })));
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
    assert!(rows.contains("herd_away") && rows.contains("herd_young") && rows.contains("6/10 HP"), "{rows}");
}

fn paper_of(camp: &Camp, page: u8, live: &Live) -> (String, Vec<Click>) {
    let (view, targets) = build::view(camp, Screen::Animals(page), camp.owner, live, 0).expect("page");
    let Body::Letter(paper) = view.body else { panic!("paper page") };
    (format!("{:?}", paper.rows), targets.clicks().cloned().collect())
}

#[test]
fn wild_page_toggles_exclusive_tame_and_hunt_marks() {
    use super::super::ui_tab::{WildLive, WildTarget, mark_wild};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let live = Live { wild: vec![WildLive { uuid: 9, kind: "minecraft:wolf".into(), wildness: 0.75, min_handling: 8, revenge: 0.05, huntable: true }], ..Default::default() };
    let (rows, clicks) = paper_of(&camp, 1, &live);
    assert!(rows.contains("75%") && rows.contains("5%") && rows.contains("wild_hunt"), "{rows}");
    let tame = Click::Animal(AnimalClick::ToggleTame { uuid: 9 });
    assert!(clicks.contains(&tame) && clicks.contains(&Click::Open(Screen::Animals(2))));
    let data = AnimalData::default();
    let target = |refused, huntable| WildTarget { kind: "minecraft:wolf".into(), name: "wolf".into(), pos: [1, 64, 1], refused, huntable };
    let mark = |camp: &mut Camp, player, click: &AnimalClick| mark_wild(camp, player, click, target(false, true), &data);
    camp.rt.animal_rules.animals = true;
    camp.rt.animal_rules.taming = true;
    assert!(!mark(&mut camp, 8, &AnimalClick::ToggleTame { uuid: 9 }));
    // A tamed or visiting animal, and Hunt on something hunters do not take, are refused.
    assert!(!mark_wild(&mut camp, 7, &AnimalClick::ToggleTame { uuid: 9 }, target(true, true), &data));
    assert!(!mark_wild(&mut camp, 7, &AnimalClick::Slaughter { uuid: 9 }, target(true, true), &data));
    assert!(!mark_wild(&mut camp, 7, &AnimalClick::Slaughter { uuid: 9 }, target(false, false), &data));
    assert!(camp.herd.is_empty());
    assert!(mark(&mut camp, 7, &AnimalClick::ToggleTame { uuid: 9 }));
    assert!(camp.herd[0].marks.tame);
    assert!(mark(&mut camp, 7, &AnimalClick::Slaughter { uuid: 9 }));
    assert!(camp.herd[0].marks.slaughter && !camp.herd[0].marks.tame);
    assert!(mark(&mut camp, 7, &AnimalClick::Slaughter { uuid: 9 }));
    assert!(camp.herd.is_empty());
}

#[test]
fn pens_page_sets_kinds_and_max_adults_of_pastures_only() {
    use super::super::ui_tab::apply;
    use crate::core::camp::{Zone, ZoneKind};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(Zone::new(3, ZoneKind::Pasture, [0, 64, 0], [8, 64, 8]));
    camp.herd.push(HerdAnimal { uuid: 42, kind: "minecraft:cow".into(), data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    let (rows, clicks) = paper_of(&camp, 2, &Live::default());
    let cow = AnimalClick::PenKind { zone: 3, kind: "minecraft:cow".into() };
    assert!(rows.contains("pen_any_kind") && rows.contains("pen_no_limit"), "{rows}");
    assert!(clicks.contains(&Click::Animal(cow.clone())));
    let screen = Screen::Animals(2);
    apply(&mut camp, screen, &cow);
    apply(&mut camp, screen, &AnimalClick::PenMax { zone: 3, up: true });
    assert_eq!(camp.pens[&3].kinds, ["minecraft:cow"]);
    assert_eq!(camp.pens[&3].max_adults, 1);
    apply(&mut camp, screen, &cow);
    apply(&mut camp, screen, &AnimalClick::PenMax { zone: 3, up: false });
    apply(&mut camp, screen, &AnimalClick::PenKind { zone: 3, kind: "minecraft:ghast".into() });
    apply(&mut camp, screen, &AnimalClick::PenMax { zone: 99, up: true });
    assert!(camp.pens.is_empty());
}

#[test]
fn wild_page_has_no_hunt_for_non_game_and_stops_at_forty_animals() {
    use super::super::ui_tab::WildLive;
    let camp = Camp::new(7, "Test", [0, 64, 0]);
    let wild = (0..45).map(|uuid| WildLive { uuid, kind: "minecraft:polar_bear".into(), wildness: 0.5, min_handling: 5, revenge: 0.0, huntable: false }).collect();
    let (_, clicks) = paper_of(&camp, 1, &Live { wild, ..Default::default() });
    assert_eq!(clicks.iter().filter(|c| matches!(c, Click::Animal(AnimalClick::ToggleTame { .. }))).count(), 40);
    assert!(!clicks.iter().any(|c| matches!(c, Click::Animal(AnimalClick::Slaughter { .. }))));
}

#[test]
fn first_pen_limit_starts_at_the_adults_it_holds() {
    use super::super::ui_tab::apply;
    use crate::core::camp::{Zone, ZoneKind};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(Zone::new(3, ZoneKind::Pasture, [0, 64, 0], [8, 64, 8]));
    for uuid in 0..5 {
        camp.herd.push(HerdAnimal { uuid, pen: Some(3), data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() }, ..Default::default() });
    }
    apply(&mut camp, Screen::Animals(2), &AnimalClick::PenMax { zone: 3, up: true });
    assert_eq!(camp.pens[&3].max_adults, 5);
}

#[test]
fn herd_row_opens_the_animal_window_only_while_loaded() {
    use super::super::ui_tab::HerdLive;
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    let data = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    camp.herd.push(HerdAnimal { uuid: 42, data: data.clone(), ..Default::default() });
    let open = Click::Open(Screen::Animal(42));
    let enabled = |live: &Live| {
        let (view, targets) = build::view(&camp, Screen::Animals(0), camp.owner, live, 0).unwrap();
        let Body::Letter(paper) = view.body else { panic!("paper page") };
        control(&paper.rows, &targets, &open).expect("open button").on
    };
    assert!(!enabled(&Live::default()));
    assert!(enabled(&Live { herd: vec![HerdLive { uuid: 42, baby: None, health: None, data: data.clone(), hunger: None }], ..Default::default() }));
}

#[test]
fn herd_and_pens_pages_show_who_is_hungry() {
    use super::super::hunger::Hunger;
    use super::super::ui_tab::HerdLive;
    use crate::core::camp::{Zone, ZoneKind};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(Zone::new(3, ZoneKind::Pasture, [0, 64, 0], [8, 64, 8]));
    let data = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    for uuid in [42, 43] {
        camp.herd.push(HerdAnimal { uuid, pen: Some(3), data: data.clone(), ..Default::default() });
    }
    let loaded = |uuid, hunger| HerdLive { uuid, baby: None, health: None, data: data.clone(), hunger: Some(hunger) };
    let live = Live { herd: vec![loaded(42, Hunger::Starving), loaded(43, Hunger::Fed)], pen_grass: vec![(3, 12)], ..Default::default() };
    let (herd, _) = paper_of(&camp, 0, &live);
    assert!(herd.contains("animals_starving") && herd.contains("animals_fed"), "{herd}");
    let (view, _) = build::view(&camp, Screen::Animals(2), camp.owner, &live, 0).unwrap();
    let Body::Letter(paper) = view.body else { panic!("paper page") };
    let Some(Row::Tiles(cards)) = paper.rows.iter().find(|r| matches!(r, Row::Tiles(_))) else { panic!("{:?}", paper.rows) };
    let shown: Vec<_> = cards.iter().map(|c| (c.label.clone(), c.value.clone())).collect();
    use crate::core::ui::view::Txt;
    assert_eq!(shown, [("pen_mouths", "2"), ("pen_hungry", "1"), ("pen_grass", "12")].map(|(key, n)| (Txt::key(&format!("screen.foundry_settlements.{key}")), Txt::lit(n))));
}

#[test]
fn wild_marks_are_refused_outside_the_claim() {
    use super::super::ui_tab::{WildTarget, mark_wild};
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.rt.animal_rules.animals = true;
    camp.rt.animal_rules.taming = true;
    let target = |x| WildTarget { kind: "minecraft:cow".into(), name: "cow".into(), pos: [x, 64, 0], refused: false, huntable: true };
    let data = AnimalData::default();
    for click in [AnimalClick::ToggleTame { uuid: 9 }, AnimalClick::Slaughter { uuid: 9 }] {
        assert!(!mark_wild(&mut camp, 7, &click, target(10_000), &data));
    }
    assert!(camp.herd.is_empty());
    assert!(mark_wild(&mut camp, 7, &AnimalClick::Slaughter { uuid: 9 }, target(1), &data));
}

#[test]
fn herd_open_reaches_the_window_of_a_cow_and_of_a_pack_animal() {
    use super::super::data::AnimalDef;
    use super::super::ui_animal::AnimalLive;
    use super::super::ui_tab::HerdLive;
    use crate::core::mobs::ui_pack::PackLive;
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    let data = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    for (uuid, kind) in [(42, "minecraft:cow"), (43, "minecraft:donkey")] {
        camp.herd.push(HerdAnimal { uuid, kind: kind.into(), data: data.clone(), ..Default::default() });
    }
    let loaded = |uuid| HerdLive { uuid, baby: None, health: None, data: data.clone(), hunger: None };
    let live = Live { herd: vec![loaded(42), loaded(43)], ..Default::default() };
    let (_, herd) = paper_of(&camp, 0, &live);
    for (uuid, kind) in [(42, "minecraft:cow"), (43, "minecraft:donkey")] {
        let open = Click::Open(Screen::Animal(uuid));
        assert!(herd.contains(&open));
        assert_eq!(crate::core::screens::apply(&mut camp, Screen::Animals(0), &open, false), Some(Screen::Animal(uuid)));
        let pack = (uuid == 43).then(|| PackLive { uuid, name: "Donkey".into(), slots: 2, stacks: vec![("minecraft:dirt".into(), 1)], inventory: Vec::new() });
        let has_pack = pack.is_some();
        let animal = AnimalLive { uuid, kind: kind.into(), name: kind.into(), data: data.clone(), def: AnimalDef::default(), ..Default::default() };
        let live = Live { animal: Some(animal), pack, ..Default::default() };
        let (_, window) = build::view(&camp, Screen::Animal(uuid), 7, &live, 0).expect(kind);
        assert_eq!(window.clicks().any(|c| matches!(c, Click::Mob(crate::core::mobs::MobClick::PackUnload { .. }))), has_pack, "{kind}");
    }
}

#[test]
fn the_animals_tab_has_an_icon_of_its_own_in_the_colony_window() {
    use crate::core::ui::registry::{TABS, Window};
    let mine = super::super::ui_tab::TAB.icon;
    assert_eq!(mine, "animals");
    assert_eq!(TABS.iter().filter(|t| t.window == Window::Colony && t.icon == mine).count(), 1);
}
