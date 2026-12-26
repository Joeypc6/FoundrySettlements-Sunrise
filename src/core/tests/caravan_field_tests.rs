//! #86: targets, destinations, route terrain, progress, saddlebags, strength and medicine on the road.

use super::*;
use crate::core::animals::{AnimalData, HerdAnimal, Marks, Owner};
use crate::core::armour_data::ArmourEntry;
use crate::core::body::{
    ADVANCED_MEDICINE, Damage, HERBAL_MEDICINE, Kind as BodyKind, Side as BodySide,
};
use crate::core::caravan::*;
use crate::core::caravan_route::{self, MAX_DESTINATION};
use crate::core::caravan_travel::{self, HOUR};
use crate::core::events::EventMarker;
use crate::core::garments::{ArmourRating, Coverage};
use crate::core::medical_policy::MedicinePolicy;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::build;
use crate::core::ui::caravan::CaravanClick;
use crate::core::ui::view::{Body, Txt};
use crate::core::{caravan_gear, caravan_route::progress};
use std::collections::BTreeMap;

const RUIN: [i32; 2] = [600, 0];

fn ruin() -> Known {
    Known {
        key: crate::core::sites::SiteKey::Seed {
            set: 0,
            cx: 37,
            cz: 0,
        },
        pos: RUIN,
        name: "Old mill".into(),
        state: KnownState::Ruined,
        ..Default::default()
    }
}

fn marker(id: &str, x: i32, expires_at: u64) -> EventMarker {
    EventMarker {
        id: id.into(),
        pos: [x, 64, 300],
        dimension: "minecraft:overworld".into(),
        label_key: "marker.foundry_settlements.war_machine".into(),
        label_fallback: "War machine wreck".into(),
        colour: 0,
        expires_at,
    }
}

fn press(camp: &mut Camp, click: CaravanClick, right: bool) {
    let owner = camp.owner;
    screens::apply_by(
        camp,
        owner,
        Screen::Caravans,
        &Click::Caravan(click),
        right,
        &|_, _, _| None,
    );
}

fn party(n: usize) -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(n, &mut m);
    camp.colony_id = 1;
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    (camp, m)
}

fn form(camp: &mut Camp, x: i32) -> CaravanId {
    let draft = CaravanDraft {
        destination: [x, 64, 0],
        members: camp.colonists.iter().map(|c| c.id).collect(),
        ..Default::default()
    };
    camp.form_caravan(None, draft, 0).unwrap()
}

fn come_home(camp: &mut Camp, m: &mut Mock, id: CaravanId) {
    for _ in 0..50 {
        caravan_travel::tick(camp, m, 1_000_000);
        caravan_travel::lead(camp, m, 1_000_000);
        if camp.caravan(id).unwrap().state == CaravanState::Returned {
            break;
        }
    }
}

#[test]
fn a_ruin_or_event_trip_starts_in_the_window_and_brings_its_loot_home() {
    for (kind, expected) in [
        (ExpeditionKind::Event, "minecraft:bread"),
        (ExpeditionKind::Ruins, "minecraft:iron_ingot"),
    ] {
        // The fight is rolled, so a party that is driven off is followed by another.
        let delivered = (1..=8).any(|attempt| {
            let (mut camp, mut m) = party(2);
            camp.next_caravan_id = attempt * 10;
            camp.known = vec![ruin()];
            camp.trade.events.markers.push(marker("war_machine", 900, u64::MAX));
            for c in &mut camp.colonists {
                c.set_skill(Work::Guard, 20);
            }
            let at = caravan_route::targets(&camp, 0).iter().position(|t| t.kind == kind).unwrap();
            press(&mut camp, CaravanClick::Target(at), false);
            for id in camp.colonists.iter().map(|c| c.id).collect::<Vec<_>>() {
                press(&mut camp, CaravanClick::ToggleMember(id), false);
            }
            press(&mut camp, CaravanClick::Form, false);
            let id = camp.caravans.last().expect("the window formed the party").id;
            assert!(matches!(camp.caravan(id).unwrap().purpose, Purpose::Expedition { kind: k, .. } if k == kind));
            camp.depart_caravan(id, None, 0).unwrap();
            come_home(&mut camp, &mut m, id);
            let car = camp.caravan(id).unwrap();
            assert_eq!(car.state, CaravanState::Returned);
            car.trip.loot.contains_key(expected) && m.containers[&STOCK].get(expected).is_some_and(|&n| n > 0)
        });
        assert!(delivered, "{kind:?} never brought {expected}");
    }
}

#[test]
fn the_window_kind_button_walks_only_through_kinds_that_can_be_done() {
    let (mut camp, _m) = party(1);
    let kind = |camp: &Camp| match camp.caravan_draft.as_ref().unwrap().purpose {
        Purpose::Expedition { kind, .. } => kind,
        other => panic!("{other:?}"),
    };
    press(&mut camp, CaravanClick::CycleKind, false);
    assert_eq!(kind(&camp), ExpeditionKind::Resource);
    press(&mut camp, CaravanClick::CycleKind, false);
    assert_eq!(
        kind(&camp),
        ExpeditionKind::Scout,
        "no event or ruin is known"
    );
    camp.known = vec![ruin()];
    press(&mut camp, CaravanClick::CycleKind, false);
    press(&mut camp, CaravanClick::CycleKind, false);
    assert_eq!(kind(&camp), ExpeditionKind::Ruins);
    let draft = camp.caravan_draft.as_ref().unwrap();
    assert_eq!([draft.destination[0], draft.destination[2]], RUIN);
}

#[test]
fn active_events_infestations_and_ruins_are_the_listed_targets() {
    let (mut camp, _m) = party(1);
    camp.known = vec![ruin()];
    camp.trade.events.markers = vec![
        marker("war_machine", 900, 100),
        marker("gone", 950, 5),
        marker("caravan-battle-3", 990, 100),
    ];
    camp.infest_sites.push(crate::core::infest::Site {
        id: 1,
        pos: [0, 40, 700],
        ..Default::default()
    });
    camp.infest_sites.push(crate::core::infest::Site {
        id: 2,
        pos: [0, 40, 800],
        clear: true,
        ..Default::default()
    });
    let found: Vec<_> = caravan_route::targets(&camp, 10)
        .into_iter()
        .map(|t| (t.kind, t.pos))
        .collect();
    assert_eq!(
        found,
        vec![
            (ExpeditionKind::Event, [900, 300]),
            (ExpeditionKind::Event, [0, 700]),
            (ExpeditionKind::Ruins, RUIN)
        ]
    );
}

#[test]
fn a_destination_in_a_colony_or_out_of_reach_is_refused_and_forms_nothing() {
    let (mut camp, _m) = party(1);
    camp.rt.caravan.claims = vec![([2000, 64, 0], 4)];
    let members = vec![camp.colonists[0].id];
    let to = |x: i32| CaravanDraft {
        destination: [x, 64, 0],
        members: members.clone(),
        ..Default::default()
    };
    assert_eq!(camp.dispatch_caravan(to(20), 0), Err(CaravanError::InClaim));
    assert_eq!(
        camp.dispatch_caravan(to(2030), 0),
        Err(CaravanError::InClaim)
    );
    assert_eq!(
        camp.dispatch_caravan(to(MAX_DESTINATION + 1), 0),
        Err(CaravanError::TooFar {
            max: MAX_DESTINATION
        })
    );
    let mut bare = to(500);
    bare.purpose = Purpose::Expedition {
        site: None,
        kind: ExpeditionKind::Ruins,
    };
    assert_eq!(camp.dispatch_caravan(bare, 0), Err(CaravanError::NoTarget));
    assert!(camp.caravans.is_empty());
    assert_eq!(camp.colonists[0].on_caravan, None);
    assert!(camp.dispatch_caravan(to(500), 0).is_ok());
}

#[test]
fn coordinate_buttons_move_the_destination_past_the_colony() {
    let (mut camp, _m) = party(1);
    let x = |camp: &Camp| camp.caravan_draft.as_ref().unwrap().destination[0];
    press(&mut camp, CaravanClick::Shift { east: true }, false);
    assert_eq!(x(&camp), 384);
    press(&mut camp, CaravanClick::Shift { east: true }, true);
    press(&mut camp, CaravanClick::Shift { east: true }, true);
    assert_eq!(x(&camp), 128);
    press(&mut camp, CaravanClick::Shift { east: true }, true);
    assert_eq!(x(&camp), -128, "0 is inside the colony");
}

#[test]
fn biomes_name_their_terrain_and_the_route_is_sampled_along_the_way() {
    for (biome, terrain) in [
        ("minecraft:desert", Terrain::Desert),
        ("minecraft:eroded_badlands", Terrain::Desert),
        ("minecraft:mangrove_swamp", Terrain::Swamp),
        ("minecraft:jagged_peaks", Terrain::Mountain),
        ("minecraft:windswept_forest", Terrain::Mountain),
        ("minecraft:snowy_taiga", Terrain::Snow),
        ("minecraft:dark_forest", Terrain::Forest),
        ("minecraft:plains", Terrain::Plains),
    ] {
        assert_eq!(caravan_route::terrain_of_biome(biome), terrain, "{biome}");
    }
    let route = caravan_route::sample_route([0, 64, 0], [800, 64, 0], |p| match p[0] {
        0..400 => None,
        _ => Some(Terrain::Mountain),
    });
    assert_eq!(
        route,
        [[Terrain::Plains; 4], [Terrain::Mountain; 4]].concat()
    );
    let factor = caravan_route::route_factor(&route, Terrain::Plains, false);
    assert!(
        (factor - 8.0 / (4.0 + 4.0 / 0.65)).abs() < 0.001,
        "{factor}"
    );
}

#[test]
fn a_party_takes_its_route_once_and_hard_land_slows_it() {
    let (mut camp, mut m) = party(2);
    let id = form(&mut camp, 20_000);
    let flat = camp.caravan(id).unwrap().travel_ticks;
    m.terrain = Some(Terrain::Mountain);
    crate::core::caravan::tick(&mut camp, &m, 1);
    if camp.caravan(id).unwrap().state == CaravanState::Packing {
        camp.depart_caravan(id, None, 1).unwrap();
    }
    let car = camp.caravan(id).unwrap().clone();
    assert_eq!(car.route, vec![Terrain::Mountain; 8]);
    let ratio = car.travel_ticks as f32 / flat as f32;
    assert!((ratio - 1.0 / 0.65).abs() < 0.01, "{ratio}");
    m.terrain = Some(Terrain::Road);
    crate::core::caravan::tick(&mut camp, &m, 2);
    assert_eq!(camp.caravan(id).unwrap().route, car.route);
}

#[test]
fn a_party_sent_from_the_window_is_retimed_by_its_route() {
    let (mut camp, mut m) = party(1);
    let id = form(&mut camp, 20_000);
    camp.depart_caravan(id, None, 0).unwrap();
    let flat = camp.caravan(id).unwrap().travel_ticks;
    m.terrain = Some(Terrain::Swamp);
    crate::core::caravan::tick(&mut camp, &m, 10);
    let car = camp.caravan(id).unwrap();
    assert!((car.travel_ticks as f32 / flat as f32 - 1.0 / 0.7).abs() < 0.01);
    assert_eq!(car.eta_tick, car.travel_ticks);
}

#[test]
fn progress_and_time_left_follow_the_leg() {
    let (mut camp, _m) = party(1);
    let id = form(&mut camp, 20_000);
    camp.depart_caravan(id, None, 0).unwrap();
    let car = camp.caravan(id).unwrap().clone();
    let half = progress(&camp, &car, car.eta_tick / 2);
    assert!((49..=51).contains(&half.pct), "{half:?}");
    assert_eq!(half.arrive, Some(car.eta_tick - car.eta_tick / 2));
    assert_eq!(
        half.home,
        Some(car.eta_tick - car.eta_tick / 2 + car.travel_ticks)
    );

    let mut back = car.clone();
    back.state = CaravanState::Returning;
    back.eta_tick = car.travel_ticks / 4;
    let near = progress(&camp, &back, 0);
    assert!((74..=76).contains(&near.pct), "{near:?}");
    assert_eq!(near.home, Some(car.travel_ticks / 4));

    let mut led = car.clone();
    led.mode = TravelMode::PlayerLed {
        player_uuid: camp.owner,
    };
    led.trip.at = Some([5_000, 64, 0]);
    let walking = progress(&camp, &led, 0);
    assert_eq!(
        (walking.pct, walking.blocks, walking.arrive),
        (25, Some(15_000), None)
    );
}

#[test]
fn the_window_draws_a_bar_with_the_time_left_for_each_party_on_the_road() {
    let (mut camp, _m) = party(2);
    let id = form(&mut camp, 20_000);
    camp.depart_caravan(id, None, 0).unwrap();
    let (view, _) = build::view(&camp, Screen::Caravans, camp.owner, &Live::default(), 0).unwrap();
    let Body::Letter(paper) = view.body else {
        panic!("expected paper view")
    };
    let bar = paper.rows.iter().any(|r| {
        matches!(r, crate::core::ui::paper::Row::Meter { label: Txt::Key { key, .. }, value: Txt::Key { key: left, .. }, .. }
            if key == "screen.foundry_settlements.caravan_progress_out" && left == "screen.foundry_settlements.caravan_hours_left")
    });
    assert!(bar);
}

fn beast(camp: &Camp, m: &mut Mock, uuid: u128, kind: &str) -> HerdAnimal {
    m.animals_at.insert(uuid, [1.5, 64.0, 1.5]);
    HerdAnimal {
        uuid,
        kind: kind.to_owned(),
        name: String::new(),
        pos: CENTER,
        marks: Marks::default(),
        pen: None,
        area: None,
        data: AnimalData {
            owner: Some(Owner::Colony(camp.colony_id)),
            ..Default::default()
        },
        baby: Some(false),
        health: Some((20.0, 20.0)),
    }
}

fn form_with_beasts(camp: &mut Camp, animals: Vec<u128>, mode: TravelMode) -> CaravanId {
    let draft = CaravanDraft {
        destination: [2000, 64, 0],
        members: camp.colonists.iter().map(|c| c.id).collect(),
        animals,
        manifest: BTreeMap::from([("minecraft:bread".to_owned(), 4)]),
        mode,
        ..Default::default()
    };
    camp.form_caravan(None, draft, 0).unwrap()
}

#[test]
fn a_loaded_donkey_wears_a_chest_until_the_party_is_gone_or_stands_down() {
    let (mut camp, mut m) = party(1);
    let donkey = beast(&camp, &mut m, 5001, "minecraft:donkey");
    let camel = beast(&camp, &mut m, 5002, "minecraft:camel");
    camp.herd = vec![donkey, camel];
    let id = form_with_beasts(&mut camp, vec![5001, 5002], TravelMode::Autonomous);
    caravan_travel::lead(&mut camp, &mut m, 1);
    assert!(m.bags.is_empty(), "nothing is loaded yet");
    camp.caravan_mut(id)
        .unwrap()
        .cargo
        .insert("minecraft:bread".into(), 4);
    caravan_travel::lead(&mut camp, &mut m, 2);
    assert_eq!(m.bags.iter().copied().collect::<Vec<_>>(), vec![5001]);
    camp.depart_caravan(id, None, 3).unwrap();
    caravan_travel::lead(&mut camp, &mut m, 3);
    assert!(
        m.bags.is_empty(),
        "taken off before the animal leaves the world"
    );
    assert!(camp.caravan(id).unwrap().trip.bagged.is_empty());
}

#[test]
fn a_led_party_keeps_its_chests_on_and_a_cancelled_one_takes_them_off() {
    let (mut camp, mut m) = party(1);
    let donkey = beast(&camp, &mut m, 5001, "minecraft:donkey");
    let mule = beast(&camp, &mut m, 5003, "minecraft:mule");
    camp.herd = vec![donkey, mule];
    let led = TravelMode::PlayerLed {
        player_uuid: camp.owner,
    };
    let id = form_with_beasts(&mut camp, vec![5001], led);
    camp.caravan_mut(id)
        .unwrap()
        .cargo
        .insert("minecraft:bread".into(), 4);
    camp.depart_caravan(id, None, 0).unwrap();
    caravan_travel::lead(&mut camp, &mut m, 1);
    assert!(m.bags.contains(&5001));

    camp.colonists[0].on_caravan = None;
    camp.caravans.clear();
    let id = form_with_beasts(&mut camp, vec![5003], TravelMode::Autonomous);
    camp.caravan_mut(id)
        .unwrap()
        .cargo
        .insert("minecraft:bread".into(), 2);
    caravan_travel::lead(&mut camp, &mut m, 2);
    assert!(m.bags.contains(&5003));
    camp.cancel_caravan(id, 3).unwrap();
    caravan_travel::lead(&mut camp, &mut m, 3);
    assert!(!m.bags.contains(&5003));
}

#[test]
fn armour_and_own_weapons_raise_the_party_strength_and_stay_known_off_the_map() {
    let (mut camp, mut m) = party(2);
    let id = form(&mut camp, 2000);
    let bare = |camp: &Camp| caravan_gear::strength(camp, camp.caravan(id).unwrap(), &[0, 1]);
    let guard: f32 = camp
        .colonists
        .iter()
        .map(|c| 1.0 + c.skill(Work::Guard) as f32 / 4.0)
        .sum();
    assert!((bare(&camp) - guard).abs() < 0.001);
    let coverage = Coverage::TORSO
        .or(Coverage::HEAD)
        .or(Coverage::ARMS)
        .or(Coverage::LEGS);
    m.armour = Some(vec![ArmourEntry {
        rating: ArmourRating {
            sharp: 1.0,
            blunt: 0.0,
            heat: 0.0,
        },
        coverage,
    }]);
    let first = camp.colonists[0].id;
    m.equipment.insert(
        first,
        BTreeMap::from([(Slot::MainHand, "minecraft:iron_sword".to_owned())]),
    );
    caravan_gear::note_kit(&mut camp, 0, &m);
    let armed = guard + 2.0 * caravan_gear::ARMOUR_WORTH + caravan_gear::WEAPON_WORTH;
    assert!((bare(&camp) - armed).abs() < 0.001, "{}", bare(&camp));
    m.pos.clear();
    m.armour = None;
    caravan_gear::note_kit(&mut camp, 0, &m);
    assert!(
        (bare(&camp) - armed).abs() < 0.001,
        "what was last seen is kept"
    );
    camp.caravan_mut(id)
        .unwrap()
        .cargo
        .insert("minecraft:iron_sword".into(), 3);
    assert!(
        (bare(&camp) - armed - caravan_gear::WEAPON_WORTH).abs() < 0.001,
        "one weapon to a member"
    );
}

#[test]
fn a_caravans_doctor_keeps_to_the_patients_medicine_rule() {
    for (policy, tended, herbal_left, advanced_left) in [
        (MedicinePolicy::NoCare, false, 2, 2),
        (MedicinePolicy::NoMedicine, true, 2, 2),
        (MedicinePolicy::Herbal, true, 1, 2),
        (MedicinePolicy::Advanced, true, 2, 1),
    ] {
        let (mut camp, m) = party(2);
        camp.colonists[1].set_skill(Work::Doctor, 8);
        let id = form(&mut camp, 20_000);
        camp.depart_caravan(id, None, 0).unwrap();
        let patient = camp.colonists[0].id;
        assert!(camp.set_medicine_policy(patient, policy));
        let arm = camp.colonists[0]
            .body
            .find(BodyKind::Arm, BodySide::Left)
            .unwrap();
        camp.colonists[0].body.hurt(arm, 3.0, Damage::Cut);
        let car = camp.caravan_mut(id).unwrap();
        car.cargo.insert(HERBAL_MEDICINE.to_owned(), 2);
        car.cargo.insert(ADVANCED_MEDICINE.to_owned(), 2);
        caravan_travel::tick(&mut camp, &m, HOUR);
        let car = camp.caravan(id).unwrap();
        assert_eq!(
            camp.colonists[0].body.needing_tend().is_empty(),
            tended,
            "{policy:?}"
        );
        assert_eq!(
            car.cargo.get(HERBAL_MEDICINE),
            Some(&herbal_left),
            "{policy:?}"
        );
        assert_eq!(
            car.cargo.get(ADVANCED_MEDICINE),
            Some(&advanced_left),
            "{policy:?}"
        );
    }
}

#[test]
fn a_caravan_saved_before_routes_kit_and_chests_loads() {
    let (mut camp, m) = party(1);
    let id = form(&mut camp, 2000);
    camp.depart_caravan(id, Some(&m), 0).unwrap();
    let mut val: serde_json::Value =
        serde_json::from_str(&crate::core::camp::encode(&camp)).unwrap();
    for car in val["caravans"].as_array_mut().unwrap() {
        let car = car.as_object_mut().unwrap();
        car.remove("route");
        let trip = car["trip"].as_object_mut().unwrap();
        trip.remove("kit");
        trip.remove("bagged");
    }
    let loaded = crate::core::camp::decode(&val.to_string()).unwrap();
    let car = loaded.caravan(id).unwrap();
    assert!(car.route.is_empty() && car.trip.kit.is_empty() && car.trip.bagged.is_empty());
    assert_eq!(car.state, CaravanState::Outbound);
}

#[test]
fn a_spare_weapon_known_only_from_the_weapon_data_arms_the_party() {
    let (mut camp, mut m) = party(2);
    let id = form(&mut camp, 2000);
    let strength = |camp: &Camp| caravan_gear::strength(camp, camp.caravan(id).unwrap(), &[0, 1]);
    let bare = strength(&camp);
    camp.caravan_mut(id).unwrap().cargo.insert("test_pack:sunbeam".into(), 1);
    caravan_gear::note_kit(&mut camp, 0, &m);
    assert_eq!(strength(&camp), bare, "no weapon data, no weapon");
    m.melee_ranks.insert("test_pack:sunbeam".into(), 3);
    caravan_gear::note_kit(&mut camp, 0, &m);
    assert!((strength(&camp) - bare - caravan_gear::WEAPON_WORTH).abs() < 0.001);
    let old: caravan_travel::Trip = serde_json::from_str(r#"{"hour_tick":5}"#).unwrap();
    assert!(old.arms.is_empty(), "an old save has no list");
}
