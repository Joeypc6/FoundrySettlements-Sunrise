use super::*;
use crate::core::animals::{AnimalData, HerdAnimal, Marks, Owner};
use crate::core::body::{Kind as BodyKind, Side as BodySide, State as PartState};
use crate::core::caravan::*;
use crate::core::permissions::{Action as PermAction, Rank};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::build;
use crate::core::ui::caravan::CaravanClick;
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::view::{Body, View};
use std::collections::BTreeMap;

fn herd_animal(camp: &Camp, uuid: u128, kind: &str, name: &str) -> HerdAnimal {
    HerdAnimal {
        uuid,
        kind: kind.to_owned(),
        name: name.to_owned(),
        pos: CENTER,
        marks: Marks::default(),
        pen: None,
        area: None,
        data: AnimalData { owner: Some(Owner::Colony(camp.colony_id)), ..Default::default() },
        baby: Some(false),
        health: Some((20.0, 20.0)),
    }
}

#[test]
fn carry_capacity_sums_colonists_and_pack_animals_and_blocks_overweight() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colony_id = 1;
    let c0 = camp.colonists[0].id;
    let c1 = camp.colonists[1].id;
    let full_c0 = colonist_carry_capacity(&camp.colonists[0]);
    assert!((full_c0 - COLONIST_BASE_CARRY).abs() < 0.01);

    let arm = camp.colonists[1].body.find(BodyKind::Arm, BodySide::Left).unwrap();
    camp.colonists[1].body.parts[arm].state = PartState::Missing;
    let injured_c1 = colonist_carry_capacity(&camp.colonists[1]);
    assert!(injured_c1 < full_c0, "missing arm must reduce carry capacity: {injured_c1} vs {full_c0}");

    let donkey = herd_animal(&camp, 5001, "minecraft:donkey", "Barnaby");
    let strider = herd_animal(&camp, 5002, "minecraft:strider", "Lava");
    camp.herd.push(donkey);
    camp.herd.push(strider);

    let cap_foot = party_capacity(&camp, &[c0, c1], &[], None);
    let cap_pack = party_capacity(&camp, &[c0, c1], &[5001], None);
    assert!((cap_foot - (full_c0 + injured_c1)).abs() < 0.01);
    assert!(cap_pack > cap_foot + 90.0, "donkey must add pack carry capacity: {cap_pack} vs {cap_foot}");
    assert_eq!(pack_animal_carry_capacity("minecraft:strider", 5), 0.0);

    let mut heavy = BTreeMap::new();
    heavy.insert("minecraft:cobblestone".to_owned(), 200);
    let draft = CaravanDraft {
        destination: [300, 64, 0],
        members: vec![c0, c1],
        animals: vec![5001],
        manifest: heavy,
        ..Default::default()
    };
    let err = camp.form_caravan(None, draft.clone(), 0).unwrap_err();
    assert!(matches!(err, CaravanError::Overweight { .. }), "{err:?}");

    let mut ok_manifest = BTreeMap::new();
    ok_manifest.insert("minecraft:bread".to_owned(), 20);
    let ok_draft = CaravanDraft { manifest: ok_manifest, ..draft };
    assert!(camp.form_caravan(None, ok_draft, 0).is_ok());
}

#[test]
fn travel_time_scales_with_distance_speed_and_load() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colony_id = 1;
    let c0 = camp.colonists[0].id;
    camp.herd.push(herd_animal(&camp, 6001, "minecraft:llama", "Lulu"));
    camp.herd.push(herd_animal(&camp, 6002, "minecraft:camel", "Sands"));

    let empty = CaravanDraft { destination: [512, 64, 0], members: vec![c0], ..Default::default() };
    let far = CaravanDraft { destination: [1024, 64, 0], ..empty.clone() };
    let mut loaded_manifest = BTreeMap::new();
    loaded_manifest.insert("minecraft:iron_ingot".to_owned(), 30);
    let heavy = CaravanDraft { manifest: loaded_manifest, ..empty.clone() };

    let s_empty = summarize_draft(&camp, &empty, None);
    let s_far = summarize_draft(&camp, &far, None);
    let s_heavy = summarize_draft(&camp, &heavy, None);
    assert!(s_far.travel_ticks > s_empty.travel_ticks, "farther trip must take longer");
    assert!(s_heavy.speed < s_empty.speed, "heavier load must slow party");
    assert!(s_heavy.travel_ticks > s_empty.travel_ticks, "heavier load must increase travel time");

    let road = summarize_draft(&camp, &CaravanDraft { terrain: Terrain::Road, ..empty.clone() }, None);
    let mountain = summarize_draft(&camp, &CaravanDraft { terrain: Terrain::Mountain, ..empty.clone() }, None);
    assert!(road.travel_ticks < s_empty.travel_ticks);
    assert!(mountain.travel_ticks > s_empty.travel_ticks);

    let desert_foot = summarize_draft(&camp, &CaravanDraft { terrain: Terrain::Desert, ..empty.clone() }, None);
    let desert_camel = summarize_draft(&camp, &CaravanDraft { terrain: Terrain::Desert, animals: vec![6002], ..empty.clone() }, None);
    assert!(desert_camel.speed > desert_foot.speed, "camel should avoid desert penalty");

    let llama_party = summarize_draft(&camp, &CaravanDraft { animals: vec![6001], ..empty.clone() }, None);
    assert!(llama_party.speed < s_empty.speed, "slower pack animal caps party speed");

    camp.rt.rules.caravan_speed_percent = 200;
    let fast_rule = summarize_draft(&camp, &empty, None);
    assert!(fast_rule.travel_ticks < s_empty.travel_ticks);
}

#[test]
fn rations_forecast_counts_food_days_and_warns_on_shortage_or_spoilage() {
    let mut m = Mock::default();
    let camp = camp_with(2, &mut m);
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];

    let mut short_food = BTreeMap::new();
    short_food.insert("minecraft:bread".to_owned(), 2);
    let short_forecast = ration_forecast(&camp, &members, &short_food, 24_000, &camp.rt.rules);
    assert!(short_forecast.low_food, "2 bread should not feed 2 colonists for 2+ days");

    let mut plenty_bread = BTreeMap::new();
    plenty_bread.insert("minecraft:bread".to_owned(), 80);
    let long_trip = ration_forecast(&camp, &members, &plenty_bread, 60_000, &camp.rt.rules);
    assert!(!long_trip.low_food);
    assert!(long_trip.spoilage_warning, "bread rots in 4 days and should warn on a 5+ day round trip");

    let mut carrots = BTreeMap::new();
    carrots.insert("minecraft:carrot".to_owned(), 120);
    let carrot_trip = ration_forecast(&camp, &members, &carrots, 60_000, &camp.rt.rules);
    assert!(!carrot_trip.spoilage_warning, "carrots last 30 days and should not warn on a 5-day trip");
}

#[test]
fn packing_job_hauls_manifest_and_departs_caravan() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c0 = camp.colonists[0].id;
    stock(&mut m, "minecraft:bread", 24);
    stock(&mut m, "minecraft:iron_ingot", 8);

    let mut manifest = BTreeMap::new();
    manifest.insert("minecraft:bread".to_owned(), 10);
    manifest.insert("minecraft:iron_ingot".to_owned(), 4);
    let id = camp
        .form_caravan(
            Some(&m),
            CaravanDraft {
                purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Resource },
                mode: TravelMode::Autonomous,
                destination: [400, 64, 0],
                members: vec![c0],
                manifest,
                ..Default::default()
            },
            0,
        )
        .unwrap();
    assert_eq!(camp.colonists[0].on_caravan, Some(id));
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Packing);

    let departed = run(&mut camp, &mut m, 2000, |c, _| {
        c.caravan(id).is_some_and(|car| car.state == CaravanState::Outbound)
    });
    assert!(departed, "caravan failed to pack and depart; status={}, cargo={:?}", camp.colonists[0].status, camp.caravan(id).unwrap().cargo);

    let car = camp.caravan(id).unwrap();
    assert_eq!(car.cargo.get("minecraft:bread").copied(), Some(10));
    assert_eq!(car.cargo.get("minecraft:iron_ingot").copied(), Some(4));
    assert!(car.perishables.contains_key("minecraft:bread"), "perishable food lots should be tracked");
    assert!(car.eta_tick > car.departed_tick);
    assert!(camp.colonist_away_on_caravan(0));
    assert!(camp.off_board(0));
    assert_eq!(camp.colonists[0].status.to_english(), "On caravan");
}

/// Plain labor is hauling, but whoever is in the party packs for it and leaves with it.
#[test]
fn members_who_never_haul_still_pack_and_depart() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    stock(&mut m, "minecraft:bread", 24);
    for (i, story) in [(0, ("farm_child", "scholar")), (1, ("sheltered_noble", "farmhand"))] {
        let id = |s: &str| Some(format!("foundry_settlements:{s}"));
        camp.colonists[i].begin_with(crate::core::backstories::Backstory { childhood: id(story.0), adulthood: id(story.1) });
        assert!(camp.colonists[i].incapable(Work::Haul));
    }
    // The third only has hauling switched off.
    camp.colonists[2].priorities.set(Work::Haul, 0);
    let members: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Resource },
        mode: TravelMode::Autonomous,
        destination: [400, 64, 0],
        members,
        manifest: BTreeMap::from([("minecraft:bread".to_owned(), 10)]),
        ..Default::default()
    };
    let id = camp.form_caravan(Some(&m), draft, 0).unwrap();
    let departed = run(&mut camp, &mut m, 3000, |c, _| c.caravan(id).is_some_and(|car| car.state == CaravanState::Outbound));
    let car = camp.caravan(id).unwrap();
    assert!(departed, "packed {:?}, assembled {:?}, statuses {:?}", car.cargo, car.assembled, camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert_eq!(car.cargo.get("minecraft:bread").copied(), Some(10));
}

#[test]
fn caravan_and_on_caravan_colonists_survive_save_reload() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colony_id = 3;
    let c0 = camp.colonists[0].id;
    let id = camp
        .form_caravan(
            Some(&m),
            CaravanDraft {
                purpose: Purpose::Travel { target: [500, 64, 200] },
                mode: TravelMode::PlayerLed { player_uuid: 42 },
                destination: [500, 64, 200],
                members: vec![c0],
                silver: 25,
                ..Default::default()
            },
            100,
        )
        .unwrap();
    camp.depart_caravan(id, Some(&m), 200).unwrap();

    let saved = camp::encode(&camp);
    let loaded = camp::decode(&saved).unwrap();
    assert_eq!(loaded.caravans.len(), 1);
    let car = loaded.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Outbound);
    assert_eq!(car.silver, 25);
    assert_eq!(car.members, vec![c0]);
    assert_eq!(car.departed_tick, 200);
    assert!(car.eta_tick > 200);
    assert_eq!(loaded.colonists[0].on_caravan, Some(id));
    assert_eq!(loaded.colonists[1].on_caravan, None);
}

#[test]
fn old_save_without_caravans_loads_cleanly() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let mut val: serde_json::Value = serde_json::from_str(&camp::encode(&camp)).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("caravans");
    obj.remove("next_caravan_id");
    obj.remove("caravan_draft");
    if let Some(cols) = obj.get_mut("colonists").and_then(|v| v.as_array_mut()) {
        for c in cols {
            if let Some(co) = c.as_object_mut() {
                co.remove("on_caravan");
            }
        }
    }
    let loaded = camp::decode(&val.to_string()).unwrap();
    assert!(loaded.caravans.is_empty());
    assert_eq!(loaded.next_caravan_id, 0);
    assert_eq!(loaded.caravan_draft, None);
    assert_eq!(loaded.colonists[0].on_caravan, None);
}

#[test]
fn graceful_degradation_without_pack_animals_and_max_active_cap() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.rules.max_active_caravans_per_camp = 1;
    let c0 = camp.colonists[0].id;
    let c1 = camp.colonists[1].id;

    let id = camp
        .form_caravan(None, CaravanDraft { destination: [200, 64, 0], members: vec![c0], ..Default::default() }, 0)
        .unwrap();
    let cap_err = camp
        .form_caravan(None, CaravanDraft { destination: [200, 64, 0], members: vec![c1], ..Default::default() }, 0)
        .unwrap_err();
    assert_eq!(cap_err, CaravanError::CapReached { max: 1 });

    camp.cancel_caravan(id, 10).unwrap();
    assert!(camp.caravans.is_empty());
    assert_eq!(camp.colonists[0].on_caravan, None);
}

#[test]
fn caravan_paper_window_builds_validates_clicks_and_enforces_rank() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c0 = camp.colonists[0].id;
    let friend = 0xF41E7Du128;
    camp.permissions.set_rank(friend, Rank::Friend);
    let mut live = Live::default();
    live.stock.insert("minecraft:bread".to_owned(), 16);

    assert!(build::is_window(Screen::Caravans));
    let (view, targets) = build::view(&camp, Screen::Caravans, camp.owner, &live, 0).unwrap();
    assert!(matches!(view.body, Body::Letter(_)));
    let decoded = View::decode(&view.encode()).unwrap();
    assert_eq!(decoded.title, view.title);
    assert_eq!(build::resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));

    assert_eq!(screens::click_needs(&Click::Caravan(CaravanClick::Form)), Some(PermAction::ManageHuts));
    let (friend_view, _) = build::view(&camp, Screen::Caravans, friend, &live, 0).unwrap();
    let Body::Letter(paper) = friend_view.body else { panic!("expected paper view") };
    assert!(paper.rows.iter().all(|r| !matches!(r, crate::core::ui::paper::Row::Button { enabled: true, .. })), "friend without ManageHuts must see disabled buttons");

    let owner = camp.owner;
    screens::apply_by(&mut camp, owner, Screen::Caravans, &Click::Caravan(CaravanClick::ToggleMember(c0)), false, &|_, _, _| None);
    screens::apply_by(&mut camp, owner, Screen::Caravans, &Click::Caravan(CaravanClick::ToggleMode), false, &|_, _, _| None);
    screens::apply_by(&mut camp, owner, Screen::Caravans, &Click::Caravan(CaravanClick::AdjustItem { item: "minecraft:bread".into(), step: 4, max: 16 }), false, &|_, _, _| None);
    screens::apply_by(&mut camp, owner, Screen::Caravans, &Click::Caravan(CaravanClick::Form), false, &|_, _, _| None);

    assert_eq!(camp.caravans.len(), 1);
    assert_eq!(camp.caravans[0].members, vec![c0]);
    assert_eq!(camp.caravans[0].mode, TravelMode::PlayerLed { player_uuid: camp.owner });
    assert_eq!(camp.caravans[0].manifest.get("minecraft:bread").copied(), Some(4));
}

#[test]
fn packed_food_keeps_its_age() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, "minecraft:bread", 10);
    camp.ledger.put(
        STOCK,
        "minecraft:bread",
        vec![crate::core::perish::Lot { rot: 0.5, ..crate::core::perish::Lot::fresh(10, 0, 0) }],
        0,
    );
    let mut manifest = BTreeMap::new();
    manifest.insert("minecraft:bread".to_owned(), 10);
    let draft = CaravanDraft {
        destination: [400, 64, 0],
        members: vec![camp.colonists[0].id],
        manifest,
        ..Default::default()
    };
    let id = camp.form_caravan(Some(&m), draft, 0).unwrap();
    assert!(run(&mut camp, &mut m, 2000, |c, _| {
        c.caravan(id).is_some_and(|car| car.state == CaravanState::Outbound)
    }));
    let lots = &camp.caravan(id).unwrap().perishables["minecraft:bread"];
    assert!(lots.iter().all(|l| l.rot >= 0.5), "{lots:?}");
}

#[test]
fn an_assembly_point_inside_a_hill_moves_to_ground_a_colonist_can_stand_on() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let members = vec![camp.colonists[0].id];
    // Away from the point, so the party does not leave on the first pass.
    m.pos.insert(members[0], [-40.0, 64.0, 0.0]);
    let draft = CaravanDraft { destination: [300, 64, 0], members, ..Default::default() };
    camp.form_caravan(None, draft, 0).unwrap();
    let planned = camp.caravans[0].assembly;
    crate::core::caravan::tick(&mut camp, &m, 1);
    assert_eq!(camp.caravans[0].assembly, planned, "a free point stays");

    for x in planned[0] - 2..=planned[0] + 2 {
        for y in 64..70 {
            m.blocks.insert([x, y, planned[2]], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    crate::core::caravan::tick(&mut camp, &m, 2);
    let moved = camp.caravans[0].assembly;
    assert!(crate::core::camp::standable(&m, moved), "{moved:?}");
    assert!(moved[0] > CENTER[0] && moved[0] < planned[0] - 2, "back towards the hall: {moved:?}");
}
