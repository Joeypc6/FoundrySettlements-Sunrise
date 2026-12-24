//! #86: rescue trips to the camps that hold kidnapped colonists.

use super::*;
use crate::core::body::Rng;
use crate::core::caravan::*;
use crate::core::caravan_rescue;
use crate::core::caravan_travel;
use crate::core::downed_fate::Kidnapped;
use crate::core::kidnap::{self, CaptiveState, KidnappedRecord, Reveal};
use crate::core::prison_camp::OutpostSite;
use crate::core::screens::{self, Click, Screen};
use crate::core::ui::caravan::CaravanClick;

const HOLD: Pos = [600, 64, 0];

/// `n` colonists at home and one more held at [`HOLD`] behind `guards` guards.
fn held(n: usize, guards: u8) -> (Camp, Mock, u32) {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(n + 1, &mut m);
    camp.colony_id = 1;
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    let mut taken = camp.colonists[n].clone();
    let id = taken.id;
    let look = taken.look_id();
    kidnap::slim(&mut taken);
    let info = Kidnapped {
        record_id: id.0,
        name: taken.name.clone(),
        faction: 3,
        by_kind: "barbarian".into(),
        since: 0,
        ransom: 100,
        demanded: false,
    };
    camp.kidnapped
        .push(KidnappedRecord::new(info, taken, look, 0));
    camp.colonist_taken_at(id, 0);
    camp.kidnapped[0].reveal = Some(Reveal {
        pos: HOLD,
        until: u32::MAX,
        named: false,
        guards,
        built: false,
        sleeper: false,
        spied: false,
        read: false,
    });
    (camp, m, id.0)
}

fn press(camp: &mut Camp, click: CaravanClick) {
    let owner = camp.owner;
    screens::apply_by(
        camp,
        owner,
        Screen::Caravans,
        &Click::Caravan(click),
        false,
        &|_, _, _| None,
    );
}

fn draft(camp: &Camp, record: u32, mode: TravelMode) -> CaravanDraft {
    CaravanDraft {
        purpose: Purpose::Rescue { captive_id: record },
        mode,
        destination: HOLD,
        members: camp.colonists.iter().map(|c| c.id).collect(),
        ..Default::default()
    }
}

fn stand_at(camp: &Camp, m: &mut Mock, at: Vec3) {
    m.player = Some(at);
    for c in &camp.colonists {
        m.pos.insert(c.id, at);
    }
}

fn logged(c: &Caravan, kind: CaravanEventKind) -> bool {
    c.log.iter().any(|e| e.kind == kind)
}

fn at_home(camp: &Camp, record: u32) -> bool {
    camp.colonists.iter().any(|c| c.id.0 == record)
}

#[test]
fn a_rescue_trip_picked_in_the_window_brings_the_captive_home() {
    let (mut camp, mut m, rid) = held(2, 0);
    press(&mut camp, CaravanClick::Rescue(rid));
    for id in camp.colonists.iter().map(|c| c.id).collect::<Vec<_>>() {
        press(&mut camp, CaravanClick::ToggleMember(id));
    }
    press(&mut camp, CaravanClick::Form);
    let car = camp.caravans.last().expect("the window formed the party");
    assert_eq!(
        (car.purpose, car.destination[0], car.destination[2]),
        (Purpose::Rescue { captive_id: rid }, HOLD[0], HOLD[2])
    );
    let id = car.id;
    camp.depart_caravan(id, None, 0).unwrap();
    for _ in 0..50 {
        caravan_travel::tick(&mut camp, &m, 1_000_000);
        caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    }
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Returned);
    assert!(logged(car, CaravanEventKind::Rescued));
    assert!(
        !at_home(&camp, rid),
        "the arrival is the captivity pass's job"
    );
    crate::core::captivity::social_pass(&mut camp, &mut m, 1_000_000);
    assert!(at_home(&camp, rid));
    assert!(camp.kidnapped.is_empty());
}

#[test]
fn a_lone_party_has_to_beat_the_guards_and_a_lost_fight_leaves_the_captive_held() {
    let (mut base, _m, rid) = held(2, 3);
    let id = base
        .form_caravan(None, draft(&base, rid, TravelMode::Autonomous), 0)
        .unwrap();
    let (mut won, mut lost) = (false, false);
    for seed in 0..64 {
        let mut camp = base.clone();
        let mut car = camp.caravan(id).unwrap().clone();
        caravan_rescue::resolve(&mut camp, &mut car, rid, &mut Rng::new(seed), 100);
        if camp.kidnapped[0].state == CaptiveState::Held {
            lost = true;
            assert!(logged(&car, CaravanEventKind::Repelled));
            assert!(camp.kidnapped[0].reveal.is_some());
            assert_eq!(car.trip.freed, None);
        } else {
            won = true;
            assert!(logged(&car, CaravanEventKind::Rescued));
            assert_eq!(car.trip.freed, Some(rid));
        }
    }
    assert!(
        won && lost,
        "the guards are a real fight: won {won}, lost {lost}"
    );
}

#[test]
fn a_led_party_waits_until_the_guards_are_beaten() {
    let (mut camp, mut m, rid) = held(1, 2);
    let led = draft(&camp, rid, TravelMode::PlayerLed { player_uuid: 42 });
    let id = camp.form_caravan(None, led, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    stand_at(&camp, &mut m, [600.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Outbound);
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held);
    camp.kidnapped[0].reveal.as_mut().unwrap().guards = 0;
    caravan_travel::lead(&mut camp, &mut m, 20);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returning);
    assert_eq!(camp.caravan(id).unwrap().trip.freed, Some(rid));
    stand_at(&camp, &mut m, [0.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 30);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
    crate::core::captivity::social_pass(&mut camp, &mut m, 40);
    assert!(at_home(&camp, rid));
}

#[test]
fn a_freed_captive_walks_on_alone_when_the_party_is_lost() {
    let (mut camp, _m, rid) = held(1, 0);
    let id = camp
        .form_caravan(None, draft(&camp, rid, TravelMode::Autonomous), 0)
        .unwrap();
    let mut car = camp.caravan(id).unwrap().clone();
    caravan_rescue::resolve(&mut camp, &mut car, rid, &mut Rng::new(1), 100);
    caravan_rescue::come_home(&mut camp, &mut car, false);
    let record = &camp.kidnapped[0];
    assert!(
        matches!(record.state, CaptiveState::Escaping { arrives, safe: false } if arrives > record.hours),
        "{:?}",
        record.state
    );
    assert_eq!(car.trip.freed, None);
}

#[test]
fn a_rescue_needs_a_known_camp_where_the_captive_is_still_held() {
    let (mut camp, _m, rid) = held(1, 0);
    let mut wrong = draft(&camp, rid, TravelMode::Autonomous);
    wrong.destination = [900, 64, 0];
    assert_eq!(
        camp.dispatch_caravan(wrong, 0),
        Err(CaravanError::NoCaptive)
    );
    let unknown = draft(&camp, rid + 100, TravelMode::Autonomous);
    assert_eq!(
        camp.dispatch_caravan(unknown, 0),
        Err(CaravanError::NoCaptive)
    );
    let reveal = camp.kidnapped[0].reveal.take();
    assert!(caravan_rescue::captives(&camp).is_empty());
    camp.kidnapped[0].reveal = reveal;
    assert_eq!(caravan_rescue::captives(&camp).len(), 1);
    let id = camp
        .dispatch_caravan(draft(&camp, rid, TravelMode::Autonomous), 0)
        .unwrap();
    // Ransomed while the party was on the road.
    camp.kidnapped[0].state = CaptiveState::Escaping {
        arrives: 9,
        safe: true,
    };
    let mut car = camp.caravan(id).unwrap().clone();
    caravan_rescue::resolve(&mut camp, &mut car, rid, &mut Rng::new(1), 100);
    assert!(logged(&car, CaravanEventKind::Missed));
    assert_eq!(car.trip.freed, None);
}

#[test]
fn the_emptied_captor_camp_is_taken_down() {
    let (mut camp, mut m, rid) = held(1, 0);
    let id = camp
        .form_caravan(None, draft(&camp, rid, TravelMode::Autonomous), 0)
        .unwrap();
    camp.outpost_sites.push(OutpostSite {
        record_id: rid,
        origin: HOLD,
        blocks: Vec::new(),
        captive_entity: Some(12),
        guard_entities: vec![11],
    });
    let mut car = camp.caravan(id).unwrap().clone();
    caravan_rescue::resolve(&mut camp, &mut car, rid, &mut Rng::new(1), 100);
    *camp.caravan_mut(id).unwrap() = car;
    caravan_rescue::clear_sites(&mut camp, &mut m);
    assert!(camp.outpost_sites.is_empty());
    assert!(m.raid.removed.contains(&11));
}

#[test]
fn a_caravan_saved_before_rescues_loads_with_nobody_freed() {
    let old: Caravan =
        serde_json::from_str(r#"{"id":3,"state":"Returning","trip":{"eaten":1}}"#).unwrap();
    assert_eq!((old.trip.eaten, old.trip.freed), (1, None));
}
