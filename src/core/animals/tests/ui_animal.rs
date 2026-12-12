//! `animals_tests::ui_animal`.

use super::super::data::AnimalDef;
use super::super::ui_animal::{self, AnimalLive, HUT_ANIMALS};
use super::super::{AnimalClick, AnimalData, HerdAnimal, Marks, MasterRef, Order, Owner, Trainable};
use crate::core::Work;
use crate::core::camp::{Camp, Workplace};
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::paper::{MAX_PAPER_ROWS, Row};
use crate::core::ui::view::Body;
use crate::core::ui::{build, view::View};

const LEADER: u128 = 7;

fn camp() -> Camp {
    let mut camp = Camp::new(LEADER, "Test", [0, 64, 0]);
    camp.colony_id = 1;
    camp
}

fn live(data: AnimalData) -> Live {
    let def = AnimalDef { trainability: Some(super::super::data::Trainability::Advanced), body_size: Some(1.0), ..Default::default() };
    Live { animal: Some(AnimalLive { uuid: 42, kind: "minecraft:cow".into(), name: "Daisy".into(), data, def, training_on: true, ..Default::default() }), ..Default::default() }
}

fn ranch(id: u32) -> Workplace {
    Workplace { id, work: Work::Ranch, tier: 1, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: String::new() }
}

fn owned(owner: Owner) -> AnimalData {
    AnimalData { owner: Some(owner), ..Default::default() }
}

fn rows(view: &View) -> &[Row] {
    let Body::Letter(paper) = &view.body else { panic!("paper page") };
    &paper.rows
}

fn enabled(view: &View, targets: &build::Targets, click: AnimalClick) -> Option<bool> {
    let at = targets.rows.iter().position(|c| *c == Click::Animal(click.clone()))?;
    let Row::Button { enabled, .. } = rows(view)[at] else { panic!("button") };
    Some(enabled)
}

fn open(camp: &Camp, player: u128, live: &Live) -> Option<(View, build::Targets)> {
    build::view(camp, Screen::Animal(42), player, live, 0)
}

#[test]
fn colony_animal_window_offers_orders_master_training_and_release() {
    let mut camp = camp();
    let ada = camp.recruit(100, "Ada", 0).expect("room for a colonist").0;
    camp.herd.push(HerdAnimal { uuid: 42, data: owned(Owner::Colony(1)), ..Default::default() });
    let (view, targets) = open(&camp, LEADER, &live(owned(Owner::Colony(1)))).expect("window");
    for click in [
        AnimalClick::SetOrder { uuid: 42, order: Order::Follow },
        AnimalClick::SetMaster { uuid: 42, master: Some(MasterRef::Colonist(ada)) },
        AnimalClick::ToggleTraining { uuid: 42, trainable: Trainable::Obedience },
        AnimalClick::Slaughter { uuid: 42 },
        AnimalClick::Release { uuid: 42 },
    ] {
        assert_eq!(enabled(&view, &targets, click.clone()), Some(true), "{click:?}");
    }
    assert_eq!(enabled(&view, &targets, AnimalClick::ToggleTraining { uuid: 42, trainable: Trainable::Release }), Some(false), "needs obedience first");
    assert_eq!(enabled(&view, &targets, AnimalClick::GiveToColony { uuid: 42 }), None);
}

#[test]
fn a_member_without_hut_rights_reads_and_strangers_see_nothing() {
    let mut camp = camp();
    camp.permissions.set_rank(8, Rank::Friend);
    camp.herd.push(HerdAnimal { uuid: 42, data: owned(Owner::Colony(1)), ..Default::default() });
    let live = live(owned(Owner::Colony(1)));
    let (view, targets) = open(&camp, 8, &live).expect("read only");
    assert_eq!(enabled(&view, &targets, AnimalClick::Release { uuid: 42 }), Some(false));
    assert_eq!(enabled(&view, &targets, AnimalClick::SetOrder { uuid: 42, order: Order::Stay }), Some(false));
    assert!(open(&camp, 9, &live).is_none());
}

#[test]
fn player_animal_is_only_its_owners_and_may_be_given_to_the_colony() {
    let camp = camp();
    let mine = live(owned(Owner::Player(LEADER)));
    let (view, targets) = open(&camp, LEADER, &mine).expect("window");
    assert_eq!(enabled(&view, &targets, AnimalClick::GiveToColony { uuid: 42 }), Some(true));
    assert_eq!(enabled(&view, &targets, AnimalClick::Slaughter { uuid: 42 }), None, "slaughter is a colony job");
    assert_eq!(enabled(&view, &targets, AnimalClick::ToggleTraining { uuid: 42, trainable: Trainable::Obedience }), None);
    assert!(open(&camp, 8, &mine).is_none());

    let campless = Camp::new(0, "", [0, 0, 0]);
    let (view, targets) = open(&campless, LEADER, &mine).expect("no colony needed");
    assert_eq!(enabled(&view, &targets, AnimalClick::Release { uuid: 42 }), Some(true));
    assert_eq!(enabled(&view, &targets, AnimalClick::GiveToColony { uuid: 42 }), None);
}

#[test]
fn a_wild_or_dead_animal_has_no_window() {
    let camp = camp();
    assert!(open(&camp, LEADER, &live(AnimalData::default())).is_none());
    let mut dead = owned(Owner::Colony(1));
    dead.corpse = Some(Default::default());
    assert!(open(&camp, LEADER, &live(dead)).is_none());
}

#[test]
fn another_colonys_animal_is_refused() {
    assert!(open(&camp(), LEADER, &live(owned(Owner::Colony(2)))).is_none());
}

#[test]
fn a_master_must_be_the_picker_or_a_colonist_of_the_camp() {
    let camp = camp();
    assert!(ui_animal::may_master(&camp, LEADER, None));
    assert!(ui_animal::may_master(&camp, LEADER, Some(MasterRef::Player(LEADER))));
    assert!(!ui_animal::may_master(&camp, LEADER, Some(MasterRef::Player(8))));
    assert!(!ui_animal::may_master(&camp, LEADER, Some(MasterRef::Colonist(99))));
}

#[test]
fn hut_page_lists_only_its_own_kinds() {
    let mut camp = camp();
    camp.workplaces.push(ranch(4));
    for (uuid, kind) in [(1, "minecraft:cow"), (2, "minecraft:sheep")] {
        camp.herd.push(HerdAnimal { uuid, kind: kind.into(), name: kind.into(), data: owned(Owner::Colony(1)), marks: Marks::default(), ..Default::default() });
    }
    let herd_homes = vec![("minecraft:cow".to_owned(), "cowboy".to_owned()), ("minecraft:sheep".to_owned(), "shepherd".to_owned())];
    let live = Live { herd_homes, ..Default::default() };
    let (view, targets) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    assert!(targets.rows.contains(&Click::Animal(AnimalClick::Slaughter { uuid: 1 })));
    assert!(!targets.rows.contains(&Click::Animal(AnimalClick::Slaughter { uuid: 2 })));
    assert_eq!(enabled(&view, &targets, AnimalClick::Slaughter { uuid: 1 }), Some(false), "unloaded");
    assert_eq!(build::resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Hut(4))));
    assert!(build::view(&camp, Screen::HutAnimals(4), 9, &live, 0).is_none());
}

#[test]
fn a_long_hut_list_stays_within_the_wire_limit() {
    let mut camp = camp();
    camp.workplaces.push(ranch(4));
    for uuid in 0..(HUT_ANIMALS as u128 + 20) {
        camp.herd.push(HerdAnimal { uuid, kind: "minecraft:cow".into(), data: owned(Owner::Colony(1)), ..Default::default() });
    }
    let live = Live { herd_homes: vec![("minecraft:cow".to_owned(), "cowboy".to_owned())], ..Default::default() };
    let (view, _) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    assert!(rows(&view).len() <= MAX_PAPER_ROWS);
}
