//! H2 hut modules: the request board, settings, hiring and the research tree.

use super::camp::{Camp, Workplace};
use super::modules::*;
use super::screens::{self, Click, Live, Screen};
use super::{ColonistId, Counts, Work};

const OWNER: u128 = 7;

fn wp(id: u32, work: Work, building: &str, tier: u8) -> Workplace {
    Workplace { id, work, tier, origin: [id as i32 * 20, 64, 0], rot: 0, station: [id as i32 * 20, 64, 0], upgrading: None, style: None, building: building.to_owned() }
}

fn camp() -> Camp {
    let mut camp = Camp::new(OWNER, "Dawn", [0, 64, 0]);
    for (k, n) in ["Ada", "Bo", "Cy", "Di"].iter().enumerate() {
        camp.recruit(10 + k as u128, n, 0).unwrap();
        camp.colonists[k].traits.clear();
    }
    camp.workplaces.push(wp(1, Work::Cook, "baker", 1));
    camp.workplaces.push(wp(2, Work::Fish, "", 1));
    camp.workplaces.push(wp(3, Work::Farm, "", 2));
    camp.workplaces.push(wp(4, Work::Guard, "", 1));
    camp
}

fn stock(items: &[(&str, u32)]) -> Counts {
    items.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

#[test]
fn the_board_raises_dedupes_fulfils_and_cancels() {
    let mut b = RequestBoard::default();
    let hut = RequestSource::Hut(1);
    let a = b.raise(hut, RequestKind::Item, "minecraft:wheat", 8, Reason::Lacks, 10).unwrap();
    // The same ask updates the count; another item is a second request.
    assert_eq!(b.raise(hut, RequestKind::Item, "minecraft:wheat", 5, Reason::Lacks, 20), Some(a));
    let c = b.raise(hut, RequestKind::Item, "minecraft:coal", 2, Reason::Lacks, 20).unwrap();
    assert_ne!(a, c);
    assert_eq!(b.list(Scope::Open).len(), 2);
    assert_eq!(b.get(a).unwrap().qty, 5);
    // Partial then full delivery.
    assert_eq!(b.fulfil(a, 2, 30), Ok(Delivery::Partial(3)));
    assert_eq!(b.fulfil(a, 3, 31), Ok(Delivery::Done));
    assert_eq!(b.fulfil(a, 1, 32), Err(RequestError::Closed));
    assert_eq!(b.fulfil(99, 1, 32), Err(RequestError::Unknown));
    assert_eq!(b.fulfil(c, 0, 32), Err(RequestError::Nothing));
    assert_eq!(b.cancel(c, 33), Ok(()));
    assert_eq!(b.cancel(c, 34), Err(RequestError::Closed));
    assert!(b.list(Scope::Open).is_empty());
    assert_eq!(b.list(Scope::All).len(), 2);
    // After closing, the same ask opens a fresh request.
    let again = b.raise(hut, RequestKind::Item, "minecraft:wheat", 4, Reason::Lacks, 40).unwrap();
    assert_ne!(again, a);
}

#[test]
fn decor_requests_from_a_colonist_use_the_same_board() {
    let mut b = RequestBoard::default();
    let ada = RequestSource::Colonist(ColonistId(1));
    let id = b.raise(ada, RequestKind::Decor, "sculpture", 1, Reason::Wants("a sculpture".into()), 5).unwrap();
    assert_eq!(b.list(Scope::From(ada)).len(), 1);
    assert_eq!(b.list(Scope::Kind(RequestKind::Decor))[0].id, id);
    assert!(b.list(Scope::Kind(RequestKind::Item)).is_empty());
    assert_eq!(b.fulfil(id, 1, 9), Ok(Delivery::Done));
    assert!(b.snoozed(ada, "sculpture", 10));
    assert!(!b.snoozed(ada, "sculpture", 9 + SNOOZE));
}

#[test]
fn haulers_claim_one_at_a_time_and_release_on_leaving() {
    let mut b = RequestBoard::default();
    let hut = RequestSource::Hut(1);
    let a = b.raise(hut, RequestKind::Item, "minecraft:wheat", 4, Reason::Lacks, 1).unwrap();
    let c = b.raise(hut, RequestKind::Item, "minecraft:coal", 4, Reason::Lacks, 1).unwrap();
    let (h1, h2) = (ColonistId(1), ColonistId(2));
    assert_eq!(b.claim(h1, |_| true), Some(a));
    assert_eq!(b.claim(h2, |_| true), Some(c));
    assert_eq!(b.claim(h2, |_| true), None, "both are claimed");
    b.release(h1);
    assert_eq!(b.get(a).unwrap().status, RequestStatus::Open);
    assert_eq!(b.claim(h2, |r| r.item.ends_with("coal")), None, "coal is claimed by h2 already");
    assert_eq!(b.claim(h2, |r| r.item.ends_with("wheat")), Some(a));
    // A claimed request can still be delivered.
    assert_eq!(b.fulfil(a, u32::MAX, 5), Ok(Delivery::Done));
}

#[test]
fn the_board_is_capped_and_pruned() {
    let mut b = RequestBoard::default();
    for k in 0..MAX_OPEN {
        assert!(b.raise(RequestSource::Hut(k as u32), RequestKind::Item, "x", 1, Reason::Lacks, 0).is_some());
    }
    assert_eq!(b.raise(RequestSource::Hut(9999), RequestKind::Item, "x", 1, Reason::Lacks, 0), None);
    let first = b.list(Scope::Open)[0].id;
    b.cancel(first, 100).unwrap();
    b.prune(100 + KEEP_CLOSED - 1);
    assert!(b.get(first).is_some());
    b.prune(100 + KEEP_CLOSED);
    assert!(b.get(first).is_none());
}

#[test]
fn a_hut_raises_what_it_lacks_and_withdraws_when_stocked() {
    let mut camp = camp();
    // The baker (tier 1) wants 8 wheat, the fish hut a rod, the farm seeds; nothing in stock.
    assert_eq!(sync_requests(&mut camp, &Counts::new(), 100), 3);
    let open = camp.modules.board.list(Scope::From(RequestSource::Hut(1)));
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].item.as_str(), open[0].qty), ("minecraft:wheat", 8));
    // A third of the stock comes in: the request shrinks, no new one.
    assert_eq!(sync_requests(&mut camp, &stock(&[("minecraft:wheat", 3)]), 200), 0);
    assert_eq!(camp.modules.board.list(Scope::From(RequestSource::Hut(1)))[0].qty, 5);
    // Stocked: withdrawn.
    sync_requests(&mut camp, &stock(&[("minecraft:wheat", 8)]), 300);
    assert!(camp.modules.board.list(Scope::From(RequestSource::Hut(1))).is_empty());
    assert_eq!(camp.modules.board.list(Scope::Open).len(), 2, "the other huts still ask");
}

#[test]
fn a_hand_in_snoozes_the_request_and_a_switched_off_hut_asks_nothing() {
    let mut camp = camp();
    sync_requests(&mut camp, &Counts::new(), 100);
    let h1 = RequestSource::Hut(1);
    let id = camp.modules.board.list(Scope::From(h1))[0].id;
    camp.modules.board.fulfil(id, u32::MAX, 150).unwrap();
    sync_requests(&mut camp, &Counts::new(), 200);
    assert!(camp.modules.board.list(Scope::From(h1)).is_empty(), "snoozed after a hand-in");
    sync_requests(&mut camp, &Counts::new(), 150 + SNOOZE);
    assert_eq!(camp.modules.board.list(Scope::From(h1)).len(), 1, "asks again once the snooze is over");
    set(&mut camp, 1, "enabled", "off").unwrap();
    sync_requests(&mut camp, &Counts::new(), 150 + SNOOZE + 10);
    assert!(camp.modules.board.list(Scope::From(h1)).is_empty(), "a hut that is off withdraws");
}

#[test]
fn requests_of_a_destroyed_hut_are_dropped() {
    let mut camp = camp();
    sync_requests(&mut camp, &Counts::new(), 1);
    camp.workplaces.retain(|w| w.id != 1);
    sync_requests(&mut camp, &Counts::new(), 2);
    assert!(camp.modules.board.list(Scope::All).iter().all(|r| r.from != RequestSource::Hut(1)));
}

#[test]
fn settings_default_cycle_and_reject_bad_values() {
    let mut camp = camp();
    assert_eq!(get(&camp, 1, "recipes"), "on");
    assert_eq!(get(&camp, 2, "catch"), "any");
    assert_eq!(get(&camp, 3, "crop"), "any");
    assert_eq!(get(&camp, 4, "stance"), "patrol");
    assert!(recipes_on(&camp, 1) && enabled(&camp, 1));
    assert_eq!(cycle(&mut camp, 2, "catch", false).unwrap(), "cod");
    assert_eq!(chosen_item(&camp, 2).as_deref(), Some("minecraft:cod"));
    assert_eq!(cycle(&mut camp, 2, "catch", true).unwrap(), "any", "back to the default");
    assert_eq!(chosen_item(&camp, 2), None);
    assert!(camp.modules.settings.is_empty(), "defaults are not stored");
    assert_eq!(cycle(&mut camp, 2, "catch", true).unwrap(), "pufferfish", "back from the first wraps");
    set(&mut camp, 3, "crop", "carrots").unwrap();
    assert_eq!(chosen_item(&camp, 3).as_deref(), Some("minecraft:carrots"));
    assert!(set(&mut camp, 3, "crop", "diamonds").is_err());
    assert!(set(&mut camp, 3, "catch", "cod").is_err(), "a farm has no catch");
    assert!(set(&mut camp, 99, "enabled", "off").is_err());
    set(&mut camp, 1, "recipes", "off").unwrap();
    assert!(!recipes_on(&camp, 1));
    // Every work building offers enabled + hiring; the tavern none.
    assert!(defs("baker").iter().any(|d| d.key == "enabled") && defs("tavern").is_empty());
    for d in defs("fisherman") {
        assert_eq!(d.options.first().copied(), Some(get(&camp_with_hut("fisherman"), 1, d.key)));
    }
}

fn camp_with_hut(b: &str) -> Camp {
    let mut c = Camp::new(OWNER, "T", [0, 64, 0]);
    c.workplaces.push(wp(1, super::building::work_of(b).unwrap(), if b == super::building::work_of(b).unwrap().name() { "" } else { b }, 1));
    c
}

#[test]
fn settings_survive_a_save() {
    let mut camp = camp();
    set(&mut camp, 3, "crop", "wheat").unwrap();
    sync_requests(&mut camp, &Counts::new(), 5);
    let json = serde_json::to_string(&camp).unwrap();
    let back: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(get(&back, 3, "crop"), "wheat");
    assert_eq!(back.modules, camp.modules);
    // An older save has no modules: defaults.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("modules");
    let old: Camp = serde_json::from_value(v).unwrap();
    assert_eq!(old.modules, Modules::default());
}

#[test]
fn hiring_respects_room_and_prisoners() {
    let mut camp = camp();
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    assert_eq!(max_workers("farmer", 2), 3);
    assert_eq!(max_workers("tavern", 3), 0);
    assert_eq!(max_workers("graveyard", 4), 1);
    assert_eq!(max_workers("warehouse", 2), 2);
    // Fish hut tier 1: room for 2.
    assert!(assign(&mut camp, 2, ids[0]).is_ok());
    assert!(assign(&mut camp, 2, ids[1]).is_ok());
    assert!(assign(&mut camp, 2, ids[2]).is_err(), "full");
    assert!(assign(&mut camp, 9, ids[2]).is_err(), "no such hut");
    assert!(unassign(&mut camp, ids[0]));
    assert!(assign(&mut camp, 2, ids[2]).is_ok());
    camp.colonists[3].prisoner = Some(super::prison::Prisoner { id: 1, kind: super::prison::Kind::Raider, resistance: 5.0, order: super::prison::Order::Recruit, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    assert!(assign(&mut camp, 3, ids[3]).is_err(), "a prisoner can't work");
}

#[test]
fn auto_hire_fills_only_the_huts_set_to_it() {
    let mut camp = camp();
    assert!(auto_hire(&mut camp).is_empty(), "manual by default");
    set(&mut camp, 2, "hiring", "auto").unwrap();
    let hired = auto_hire(&mut camp);
    assert_eq!(hired.len(), 2, "the fish hut's room");
    assert!(hired.iter().all(|(w, _)| *w == 2));
    assert_eq!(camp.colonists.iter().filter(|c| c.workplace == Some(2)).count(), 2);
    assert!(auto_hire(&mut camp).is_empty(), "already full");
    set(&mut camp, 3, "hiring", "auto").unwrap();
    set(&mut camp, 3, "enabled", "off").unwrap();
    assert!(auto_hire(&mut camp).is_empty(), "an off hut hires nobody");
}

#[test]
fn unassigning_a_hauler_releases_its_claims() {
    let mut camp = camp();
    sync_requests(&mut camp, &Counts::new(), 1);
    let h = camp.colonists[0].id;
    let id = camp.modules.board.claim(h, |_| true).unwrap();
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Claimed(h));
    unassign(&mut camp, h);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Open);
}

#[test]
fn research_gates_huts_and_needs_a_prerequisite() {
    let mut camp = camp();
    assert!(gate(&camp, "barracks", 1).is_err());
    assert!(gate(&camp, "farm", 1).is_ok(), "huts no node unlocks are free");
    assert!(gate(&camp, "nonsense", 1).is_ok());
    // Metallurgy needs Masonry.
    assert!(!can_study(&camp, "Metallurgy"));
    assert!(study_blocked(&camp, "Metallurgy").is_some());
    camp.research.grant("Masonry");
    assert!(can_study(&camp, "Metallurgy"));
    camp.workplaces.push(wp(7, Work::Research, "university", 2));
    assert!(!has_university(&camp), "a university nobody works in doesn't count");
    camp.colonists[0].workplace = Some(7);
    assert!(has_university(&camp));
    assert_eq!(study_gain(&camp, 3), 5, "the university's level adds");
    // The old Tactics topic opened the barracks; migrated, it still does.
    camp.research.grant("Tactics");
    assert!(gate(&camp, "barracks", 1).is_ok());
    assert!(!can_study(&camp, "foundry/masonry"), "done");
}

#[test]
fn every_unlock_effect_names_a_real_building_and_every_foundry_node_a_real_parent() {
    let t = super::research_tree::tree();
    // Huts Foundry lacks (flower shop, graveyard, nether mine) have an effect but gate nothing.
    let real = t.effects.values().filter_map(|e| e.unlocks.as_deref()).filter(|e| super::building::canonical(e).is_some()).count();
    assert!(real >= 20, "{real}");
    for n in super::research_tree::FOUNDRY_NODES {
        assert!(topics().any(|x| x == n.name));
        assert!(n.parent.is_none_or(|p| t.node(p).is_some()), "{}", n.id);
    }
}

#[test]
fn steer_is_true_only_while_something_is_researched() {
    let mut camp = camp();
    assert!(!steer(&mut camp));
    camp.research.active.push(super::research_tree::Active { id: "foundry/masonry".into(), units_left: 5, started: 0, paid: vec![] });
    assert!(steer(&mut camp));
}

#[test]
fn placing_a_gated_hut_is_refused_and_a_researched_one_is_not() {
    let mut camp = camp();
    let bp = super::blueprint::hut(Work::Guard, 1);
    let mut gated = bp.clone();
    gated.name = "barracks_hut_1".into();
    let e = camp.add_order(gated.clone(), [100, 64, 0], 0, None).unwrap_err();
    assert!(e.en.contains("research"), "{}", e.en);
    camp.research.grant("Tactics");
    assert!(camp.add_order(gated, [100, 64, 0], 0, None).is_ok());
}

#[test]
fn the_requests_window_lists_requests_and_its_buttons_hand_in_or_withdraw() {
    use crate::core::ui::{build, ids::{Act, Id}, view::Body};
    let mut camp = camp();
    sync_requests(&mut camp, &Counts::new(), 1);
    let ada = RequestSource::Colonist(camp.colonists[0].id);
    camp.modules.board.raise(ada, RequestKind::Decor, "sculpture", 1, Reason::Wants("a sculpture".into()), 2);
    let window = |camp: &Camp| {
        let (view, targets) = build::view(camp, Screen::Requests, camp.owner, &Live::default(), 0).unwrap();
        let Body::Requests(q) = view.body else { panic!("the requests window") };
        (q.rows, targets)
    };
    let (rows, targets) = window(&camp);
    assert_eq!(rows.len(), 4, "three huts' requests and Ada's");
    assert!(rows[3].decor && !rows[0].decor);
    assert!(rows[3].who.render(&|_| None).contains("Ada") || format!("{:?}", rows[3].who).contains("Ada"), "names Ada");
    let press = |act, row| build::resolve(&targets, Id::new(act, row)).unwrap();
    let Click::RequestHandIn(first) = press(Act::RequestHandIn, 0) else { panic!("a hand-in") };
    let Click::RequestWithdraw(second) = press(Act::RequestWithdraw, 3) else { panic!("a withdrawal") };
    assert_eq!(build::resolve(&targets, Id::new(Act::RequestHandIn, 4)), None, "no fifth row");
    // Hand in and withdraw, whatever mouse button pressed them.
    screens::apply(&mut camp, Screen::Requests, &Click::RequestHandIn(first), true);
    assert_eq!(camp.modules.board.get(first).unwrap().status, RequestStatus::Fulfilled);
    screens::apply(&mut camp, Screen::Requests, &Click::RequestWithdraw(second), false);
    assert_eq!(camp.modules.board.get(second).unwrap().status, RequestStatus::Cancelled);
    assert_eq!(window(&camp).0.len(), 2, "the two remaining huts still ask");
}

#[test]
fn the_hut_window_offers_settings_hiring_and_firing() {
    use crate::core::ui::paper_tests::built;
    let mut camp = camp();
    let (_, t) = built(&camp, Screen::HutTab(2, 3), &Live::default());
    let Click::Setting { wp, key } = t.rows[0].clone() else { panic!("the first row is a setting") };
    assert_eq!((wp, key), (2, "enabled"));
    screens::apply(&mut camp, Screen::Hut(2), &Click::Setting { wp, key }, false);
    assert!(!enabled(&camp, 2));
    let (_, t) = built(&camp, Screen::HutTab(2, 1), &Live::default());
    let Some(Click::Hire { wp, id }) = t.rows.iter().find(|c| matches!(c, Click::Hire { .. })).cloned() else { panic!("a candidate") };
    screens::apply(&mut camp, Screen::Hut(2), &Click::Hire { wp, id }, false);
    assert_eq!(camp.colonists.iter().find(|c| c.id == id).unwrap().workplace, Some(2));
    let (_, t) = built(&camp, Screen::HutTab(2, 1), &Live::default());
    assert!(t.rows.contains(&Click::Fire { id }));
    screens::apply(&mut camp, Screen::Hut(2), &Click::Fire { id }, false);
    assert_eq!(camp.colonists.iter().find(|c| c.id == id).unwrap().workplace, None);
    assert!(crate::core::ui::build::view(&camp, Screen::Hut(99), camp.owner, &Live::default(), 0).is_none(), "a gone hut has no window");
    // The orders window links to it.
    let (_, orders) = crate::core::ui::build::view(&camp, Screen::Orders, camp.owner, &Live::default(), 0).unwrap();
    assert!(orders.rows.contains(&Click::Open(Screen::Hut(1))));
}

#[test]
fn the_research_window_marks_locked_topics() {
    use crate::core::ui::{build, ids::{Act, Id}, research::NodeState, view::Body};
    let mut camp = camp();
    // The Foundry tab (civilian, combat, technology, foundry): Masonry first, Metallurgy needs it.
    camp.research.view = (3, 0);
    let (view, targets) = build::view(&camp, Screen::Research, camp.owner, &Live::default(), 0).unwrap();
    let Body::Research(r) = view.body else { panic!("the research window") };
    assert_eq!((r.nodes[0].state, r.nodes[1].state), (NodeState::Available, NodeState::Locked));
    assert_eq!(build::resolve(&targets, Id::new(Act::ResearchSelect, 1)), Some(Click::ResearchView { tab: 3, page: 2 }));
    screens::apply(&mut camp, Screen::Research, &Click::ResearchView { tab: 3, page: 2 }, false);
    let (view, _) = build::view(&camp, Screen::Research, camp.owner, &Live::default(), 0).unwrap();
    let Body::Research(r) = view.body else { panic!("the research window") };
    let detail = r.detail.expect("the chosen topic");
    assert_eq!(detail.state, NodeState::Locked);
    assert!(detail.status.render(&|_| None).contains("first") || format!("{:?}", detail.status).contains("needs_topic"), "{:?}", detail.status);
}
