//! The server's half of the work orders, requests, rooms and research windows on the real state: who may
//! press what, and that a stranger or a Friend changes nothing.

use super::screens::{CampKey, Open, Shown, press_allowed, run_click, window_click};
use super::state::State;
use crate::core::permissions::Rank;
use crate::core::screens::{Live, Screen};
use crate::core::ui::build::view;
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::lane_c_tests::camp;

const FRIEND: u128 = 0xF41E7D;
const STRANGER: u128 = 0x5712A;
const NO_STYLE: &dyn Fn(&str, &str, u8) -> Option<crate::core::blueprint::Blueprint> = &|_, _, _| None;

/// A state with the test camp and `screen` open for the owner, a Friend and a stranger.
fn state(screen: Screen, setup: impl FnOnce(&mut crate::core::camp::Camp)) -> (State, CampKey, u128) {
    let (mut c, _) = camp();
    c.permissions.set_rank(FRIEND, Rank::Friend);
    setup(&mut c);
    let owner = c.owner;
    let key = (owner, c.name.clone());
    let mut s = State::default();
    for who in [owner, FRIEND, STRANGER] {
        let targets = view(&c, screen, who, &Live::default(), 0).unwrap().1;
        s.screens.insert(who, Open { camp: key.clone(), screen, shown: Shown::Window(targets), window: Some(3) });
    }
    s.camps.push(c);
    (s, key, owner)
}

/// What the camp would change: priorities, orders, requests, research and the armed cancel.
fn fingerprint(s: &State) -> String {
    let c = &s.camps[0];
    let orders: Vec<(u32, i32)> = c.orders.iter().map(|o| (o.id, o.priority)).collect();
    let requests: Vec<_> = c.modules.board.list(crate::core::modules::Scope::All).iter().map(|q| (q.id, q.status)).collect();
    format!("{orders:?} {requests:?} {:?} {:?} {:?}", c.research.requests, c.research.view, c.rt.cancel_armed)
}

fn press(s: &mut State, key: &CampKey, who: u128, id: Id) -> Option<Option<Screen>> {
    let (camp, screen, click) = window_click(s, who, id)?;
    assert_eq!(&camp, key);
    Some(run_click(s, who, key, screen, &click, id.right, NO_STYLE))
}

/// Every changing button of the four windows.
fn changing() -> Vec<(Screen, Act, u16)> {
    vec![
        (Screen::WorkOrders(0), Act::OrderStep, 1),
        (Screen::WorkOrders(0), Act::OrderCancel, 0),
        (Screen::Requests, Act::RequestHandIn, 0),
        (Screen::Requests, Act::RequestWithdraw, 0),
        (Screen::Research, Act::ResearchStart, 0),
        (Screen::Research, Act::ResearchCancel, 0),
        (Screen::Research, Act::ResearchQueue, 0),
        (Screen::Research, Act::ResearchUnqueue, 0),
    ]
}

fn select_first_topic(c: &mut crate::core::camp::Camp) {
    c.research.view = (0, 1);
    c.research.queue = vec!["foundry/masonry".into()];
}

#[test]
fn the_owner_presses_and_it_is_applied() {
    for (screen, act, row) in changing() {
        let (mut s, key, owner) = state(screen, select_first_topic);
        let before = fingerprint(&s);
        assert_eq!(press(&mut s, &key, owner, Id::new(act, row)), Some(Some(screen)), "{act:?}");
        assert_ne!(fingerprint(&s), before, "{act:?}");
        assert!(s.dirty, "{act:?}");
    }
}

#[test]
fn the_research_window_is_redrawn_only_after_the_camp_answered_the_click() {
    let (mut s, key, owner) = state(Screen::Research, select_first_topic);
    press(&mut s, &key, owner, Id::new(Act::ResearchUnqueue, 0));
    let again = (owner, key.clone(), Screen::Research, 0);
    let other = (owner, key.clone(), Screen::Rooms, 0);
    s.redraw = vec![again.clone(), other.clone()];
    assert_eq!(super::screens::take_redraws(&mut s), vec![other]);
    assert_eq!(s.redraw, vec![again.clone()]);
    s.camps[0].research.requests.clear();
    assert_eq!(super::screens::take_redraws(&mut s), vec![again]);
    assert!(s.redraw.is_empty());
}

#[test]
fn a_friend_may_look_but_a_manage_press_changes_nothing() {
    for (screen, act, row) in changing() {
        let (mut s, key, _) = state(screen, select_first_topic);
        let before = fingerprint(&s);
        assert_eq!(press(&mut s, &key, FRIEND, Id::new(act, row)), Some(Some(screen)), "{act:?}");
        assert_eq!(fingerprint(&s), before, "{act:?}");
        assert!(!s.dirty, "{act:?}");
    }
    // Looking is allowed: picking a branch or a topic is not gated.
    let (mut s, key, _) = state(Screen::Research, |_| {});
    assert_eq!(press(&mut s, &key, FRIEND, Id::new(Act::ResearchSelect, 2)), Some(Some(Screen::Research)));
    assert_eq!(s.camps[0].research.view, (0, 3));
    assert!(!s.dirty, "a view is not a change");
}

#[test]
fn a_stranger_is_refused_every_button_of_these_windows() {
    let mut all = changing();
    all.extend([
        (Screen::WorkOrders(0), Act::WorkTab, 1),
        (Screen::Rooms, Act::RoomSelect, 0),
        (Screen::Research, Act::ResearchTab, 1),
        (Screen::Research, Act::ResearchSelect, 1),
        (Screen::Research, Act::Close, 0),
    ]);
    for (screen, act, row) in all {
        let (mut s, key, _) = state(screen, select_first_topic);
        let before = fingerprint(&s);
        // Not admitted: nothing is applied and there is no next screen.
        assert_eq!(press(&mut s, &key, STRANGER, Id::new(act, row)), Some(None), "{act:?}");
        assert_eq!(fingerprint(&s), before, "{act:?}");
        assert!(!s.dirty, "{act:?}");
    }
}

#[test]
fn unknown_rows_and_foreign_ids_do_nothing() {
    for (screen, bad) in [
        (Screen::WorkOrders(0), vec![(Act::OrderStep, 40), (Act::OrderCancel, 9), (Act::RequestHandIn, 0), (Act::PrisonerOrder, 0), (Act::PaperTab, 0)]),
        (Screen::Requests, vec![(Act::RequestWithdraw, 9), (Act::OrderStep, 0), (Act::ResearchStart, 0)]),
        (Screen::Rooms, vec![(Act::RoomSelect, 9), (Act::RoomOwner, 0), (Act::OrderCancel, 0)]),
        (Screen::Research, vec![(Act::ResearchStart, 0), (Act::ResearchSelect, 4000), (Act::ResearchTab, 9), (Act::PaperTab, 1)]),
    ] {
        let (s, _, owner) = state(screen, |_| {});
        for (act, row) in bad {
            assert!(window_click(&s, owner, Id::new(act, row)).is_none(), "{screen:?} {act:?} {row}");
        }
    }
}

#[test]
fn a_debug_press_tells_a_refused_press_from_a_taken_one() {
    let (s, key, owner) = state(Screen::Research, select_first_topic);
    let (camp, screen, click) = window_click(&s, owner, Id::new(Act::ResearchStart, 0)).unwrap();
    assert_eq!(camp, key);
    assert!(press_allowed(&s, owner, &camp, screen, &click));
    assert!(!press_allowed(&s, FRIEND, &camp, screen, &click));
    assert!(!press_allowed(&s, STRANGER, &camp, screen, &click));
}

#[test]
fn a_traders_buttons_are_not_reported_as_refused() {
    let s = State::default();
    let none = (0, String::new());
    let buy = crate::core::screens::Click::Seller(crate::core::traders::Act::Accept);
    assert!(press_allowed(&s, STRANGER, &none, Screen::Seller { mob: 1 }, &buy));
    assert!(!press_allowed(&s, STRANGER, &none, Screen::Camp, &buy));
}
