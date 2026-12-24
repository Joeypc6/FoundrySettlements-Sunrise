//! `animals_tests::ui_animal`.

use super::super::data::AnimalDef;
use super::super::ui_animal::{self, AnimalLive, EmptyHand, HUT_ANIMALS, HerdKind};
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

fn home(kind: &str, hut: &str) -> HerdKind {
    HerdKind { kind: kind.into(), home: hut.into(), trains: true }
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
    assert_eq!(enabled(&view, &targets, AnimalClick::Slaughter { uuid: 42 }), Some(true), "the colony does the job for its owner");
    assert_eq!(enabled(&view, &targets, AnimalClick::ToggleTraining { uuid: 42, trainable: Trainable::Obedience }), None);
    assert!(open(&camp, 8, &mine).is_none());

    let campless = Camp::new(0, "", [0, 0, 0]);
    let (view, targets) = open(&campless, LEADER, &mine).expect("no colony needed");
    assert_eq!(enabled(&view, &targets, AnimalClick::Release { uuid: 42 }), Some(true));
    assert_eq!(enabled(&view, &targets, AnimalClick::GiveToColony { uuid: 42 }), None);
    assert_eq!(enabled(&view, &targets, AnimalClick::Slaughter { uuid: 42 }), None, "no colony, no colonists to do it");
}

#[test]
fn only_an_allowed_owner_orders_and_cancels_a_slaughter() {
    let mut camp = camp();
    let mine = owned(Owner::Player(LEADER));
    let at = [1, 64, 1];
    assert!(!ui_animal::toggle_slaughter_order(&mut camp, 8, false, 42, at, &mine, None), "a stranger");
    assert!(!ui_animal::toggle_slaughter_order(&mut camp, 8, false, 42, at, &owned(Owner::Player(8)), None), "an owner without hut rights");
    assert!(!ui_animal::toggle_slaughter_order(&mut camp, LEADER, false, 42, [4000, 64, 0], &mine, None), "outside the claim");
    assert!(!ui_animal::toggle_slaughter_order(&mut camp, LEADER, false, 42, at, &owned(Owner::Colony(1)), None), "colony animals use herd marks");
    assert!(camp.player_slaughter.is_empty());
    assert!(ui_animal::toggle_slaughter_order(&mut camp, LEADER, false, 42, at, &mine, None));
    assert_eq!(camp.player_slaughter.len(), 1);
    assert!(!ui_animal::toggle_slaughter_order(&mut camp, 8, false, 42, at, &mine, None), "a stranger cannot cancel");
    assert!(ui_animal::toggle_slaughter_order(&mut camp, LEADER, false, 42, at, &mine, None));
    assert!(camp.player_slaughter.is_empty());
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
    let herd_homes = vec![home("minecraft:cow", "cowboy"), home("minecraft:sheep", "shepherd")];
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
    let live = Live { herd_homes: vec![home("minecraft:cow", "cowboy")], ..Default::default() };
    let (view, _) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    assert!(rows(&view).len() <= MAX_PAPER_ROWS);
}

#[test]
fn a_loaded_hut_row_has_order_train_slaughter_and_two_click_release() {
    let mut camp = camp();
    camp.workplaces.push(ranch(4));
    camp.herd.push(HerdAnimal { uuid: 1, kind: "minecraft:cow".into(), data: owned(Owner::Colony(1)), ..Default::default() });
    let herd = vec![super::super::ui_tab::HerdLive { uuid: 1, baby: Some(false), health: Some((10.0, 10.0)), data: owned(Owner::Colony(1)), hunger: None }];
    let mut live = Live { herd, herd_homes: vec![home("minecraft:cow", "cowboy")], herd_training_on: true, ..Default::default() };
    let (view, targets) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    for click in [
        AnimalClick::SetOrder { uuid: 1, order: Order::Follow },
        AnimalClick::Train { uuid: 1 },
        AnimalClick::Slaughter { uuid: 1 },
        AnimalClick::Release { uuid: 1 },
    ] {
        assert_eq!(enabled(&view, &targets, click.clone()), Some(true), "{click:?}");
    }
    live.release_armed = vec![1];
    let (view, targets) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    let at = targets.rows.iter().position(|c| *c == Click::Animal(AnimalClick::Release { uuid: 1 })).expect("release");
    assert!(matches!(rows(&view)[at], Row::Button { marked: true, .. }));
    live.herd_training_on = false;
    let (view, targets) = build::view(&camp, Screen::HutAnimals(4), LEADER, &live, 0).expect("hut page");
    assert_eq!(enabled(&view, &targets, AnimalClick::Train { uuid: 1 }), None, "no Train button while training is off");
}

#[test]
fn the_train_button_asks_for_what_the_kind_can_learn_and_takes_it_back() {
    let def = AnimalDef { trainability: Some(super::super::data::Trainability::Intermediate), ..Default::default() };
    let mut data = AnimalData::default();
    ui_animal::toggle_training(&def, &mut data);
    assert_eq!(data.train_want, [true, true, false, false]);
    ui_animal::toggle_training(&def, &mut data);
    assert_eq!(data.train_want, [false; 4]);
}

#[test]
fn mounts_are_rideable_and_pigs_only_saddled() {
    for kind in ["horse", "donkey", "mule", "llama", "camel", "camel_husk", "nautilus", "zombie_nautilus", "skeleton_horse", "zombie_horse"] {
        assert!(ui_animal::rideable(&format!("minecraft:{kind}"), false, false), "{kind}");
    }
    for kind in ["minecraft:pig", "minecraft:strider"] {
        assert!(!ui_animal::rideable(kind, false, false));
        assert!(ui_animal::rideable(kind, true, false));
    }
    assert!(!ui_animal::rideable("minecraft:happy_ghast", true, false));
    assert!(ui_animal::rideable("minecraft:happy_ghast", false, true));
    assert!(!ui_animal::rideable("minecraft:cow", true, true));
}

#[test]
fn an_empty_hand_passes_through_for_mounts_pets_leads_and_allays() {
    let none = EmptyHand::default();
    assert!(!none.passes());
    for case in [
        EmptyHand { rideable: true, ..none },
        EmptyHand { vanilla_sits: true, ..none },
        EmptyHand { leashed_by_clicker: true, ..none },
        EmptyHand { allay_holds_item: true, ..none },
        EmptyHand { offhand_lead_or_tag: true, ..none },
    ] {
        assert!(case.passes(), "{case:?}");
    }
}

#[test]
fn only_a_vanilla_owner_is_reset() {
    assert!(ui_animal::needs_owner_reset(Some(LEADER)));
    assert!(!ui_animal::needs_owner_reset(None));
}

#[test]
fn a_click_from_a_stale_window_is_refused_once_the_owner_changes() {
    let camp = camp();
    let mine = owned(Owner::Player(LEADER));
    let colonys = owned(Owner::Colony(1));
    assert!(open(&camp, LEADER, &live(mine.clone())).is_some() && ui_animal::may_click(&camp, LEADER, false, &mine));
    assert!(open(&camp, LEADER, &live(colonys.clone())).is_some() && ui_animal::may_click(&camp, LEADER, false, &colonys));
    for now in [AnimalData::default(), owned(Owner::Player(8)), owned(Owner::Colony(2))] {
        assert!(!ui_animal::may_click(&camp, LEADER, false, &now), "{:?}", now.owner);
    }
}

#[test]
fn the_herd_tab_can_open_the_window_of_an_animal_without_a_pack() {
    let mut camp = camp();
    let open_click = Click::Open(Screen::Animal(42));
    assert_eq!(crate::core::screens::apply(&mut camp, Screen::Animals(0), &open_click, false), Some(Screen::Animal(42)));
    let (view, _) = open(&camp, LEADER, &live(owned(Owner::Colony(1)))).expect("cow window");
    assert_eq!(view.title, crate::core::ui::view::Txt::lit("Daisy"));
}
