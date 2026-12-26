use super::*;
use crate::core::body::Damage;
use crate::core::caravan_battle;
use crate::core::caravan::*;
use crate::core::caravan_travel::{self, HOUR, REPORTS_KEPT};
use crate::core::screens::{Live, Screen};
use crate::core::ui::caravan::{CaravanClick, apply, view};

fn set_out(camp: &mut Camp, members: Vec<ColonistId>, kind: ExpeditionKind, x: i32) -> CaravanId {
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind },
        destination: [x, 64, 0],
        members,
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    id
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
fn en_route_tick_consumes_food_advances_spoilage_and_tends_wounds() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 20_000);
    camp.colonists[0].hunger = 50.0;
    camp.colonists[1].set_skill(Work::Doctor, 8);
    let mut rng = crate::core::body::Rng::new(1);
    camp.colonists[0].body.damage(&mut rng, 4.0, Damage::Cut);
    assert!(!camp.colonists[0].body.needing_tend().is_empty());
    let car = camp.caravan_mut(id).unwrap();
    car.cargo.insert("minecraft:carrot".into(), 30);
    car.cargo.insert("minecraft:cod".into(), 2);
    car.cargo
        .insert("foundry_settlements:herbal_medicine".into(), 3);
    car.perishables.insert(
        "minecraft:cod".into(),
        vec![crate::core::perish::Lot {
            rot: 0.9999,
            ..crate::core::perish::Lot::fresh(2, 0, 0)
        }],
    );

    caravan_travel::tick(&mut camp, &m, 3 * HOUR);

    let car = camp.caravan(id).unwrap();
    assert!(car.trip.eaten > 0);
    assert!(car.cargo["minecraft:carrot"] < 30);
    assert_eq!(car.trip.spoiled, 2);
    assert!(!car.cargo.contains_key("minecraft:cod"));
    assert!(
        car.cargo
            .get("foundry_settlements:herbal_medicine")
            .copied()
            .unwrap_or(0)
            < 3
    );
    assert!(camp.colonists[0].body.needing_tend().is_empty());
}

#[test]
fn on_the_road_nobody_tends_whose_past_rules_care_out() {
    let m = Mock::default();
    let mut camp = camp_with(2, &mut Mock::default());
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 20_000);
    for c in &mut camp.colonists {
        c.begin_with(crate::core::backstories::Backstory { childhood: None, adulthood: Some("foundry_settlements:mercenary".into()) });
        c.set_skill(Work::Doctor, 8);
    }
    let mut rng = crate::core::body::Rng::new(1);
    camp.colonists[0].body.damage(&mut rng, 4.0, Damage::Cut);
    camp.caravan_mut(id).unwrap().cargo.insert("foundry_settlements:herbal_medicine".into(), 3);
    caravan_travel::tick(&mut camp, &m, 3 * HOUR);
    assert_eq!(camp.caravan(id).unwrap().cargo["foundry_settlements:herbal_medicine"], 3);
    assert!(!camp.colonists[0].body.needing_tend().is_empty());
    assert_eq!(camp.colonists[0].body.bleed_rate(), 0.0, "they stop their own bleeding");
}

#[test]
fn autonomous_expedition_resolves_returns_and_reports() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    for c in &mut camp.colonists {
        c.set_skill(Work::Guard, 10);
    }
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Resource, 512);
    camp.caravan_mut(id)
        .unwrap()
        .cargo
        .insert("minecraft:stick".into(), 3);

    come_home(&mut camp, &mut m, id);

    let car = camp.caravan(id).unwrap().clone();
    assert_eq!(car.state, CaravanState::Returned);
    assert!(car.log.iter().any(|e| e.kind == CaravanEventKind::Arrived));
    assert!(
        car.log
            .iter()
            .any(|e| matches!(e.kind, CaravanEventKind::Loot | CaravanEventKind::Repelled))
    );
    assert!(car.trip.returned_tick > car.departed_tick);
    assert!(camp.colonists.iter().all(|c| c.on_caravan.is_none()));
    assert_eq!(m.containers[&STOCK].get("minecraft:stick").copied(), Some(3));
    for (item, n) in &car.trip.loot {
        assert!(m.containers[&STOCK].get(item).copied().unwrap_or(0) >= *n);
    }
}

#[test]
fn a_party_is_home_without_a_stockpile_and_its_goods_lie_at_the_hall() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles.clear();
    camp.rt.stores_seen = true;
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:stick".into(), 3);

    come_home(&mut camp, &mut m, id);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
    assert!(!camp.colonist_away_on_caravan(0));
    let hall = camp.hall.unwrap_or(camp.center);
    assert!(m.raid.spilled.contains(&(hall, "minecraft:stick".into(), 3)), "{:?}", m.raid.spilled);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("could not be stored")));
}

#[test]
fn goods_the_world_refuses_to_drop_stay_with_the_party_and_are_tried_again() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles.clear();
    camp.rt.stores_seen = true;
    m.spill_refused = true;
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:iron_sword".into(), 4);

    come_home(&mut camp, &mut m, id);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.cargo.get("minecraft:iron_sword"), Some(&4));
    assert!(car.trip.unload);
    assert!(camp.rt.jail.notes.iter().all(|n| !n.to_english().contains("could not be stored")));
    let loot: u32 = car.trip.loot.values().sum();

    m.spill_refused = false;
    caravan_travel::lead(&mut camp, &mut m, 1_000_200); // the next try
    let hall = camp.hall.unwrap_or(camp.center);
    assert!(m.raid.spilled.contains(&(hall, "minecraft:iron_sword".into(), 4)), "{:?}", m.raid.spilled);
    assert_eq!(m.raid.spilled.iter().filter(|(_, i, _)| i != "minecraft:iron_sword").map(|s| s.2).sum::<u32>(), loot, "the loot once");
    let car = camp.caravan(id).unwrap();
    assert!(car.cargo.is_empty() && !car.trip.unload);
}

#[test]
fn goods_wait_for_a_network_that_has_no_power_and_the_report_says_so() {
    let (mut camp, mut m, ..) = super::net_hub_tests::colony();
    camp.rt.stockpiles.clear();
    camp.rt.stores_seen = true;
    let at = [camp.center[0] + 3, camp.center[1], camp.center[2]];
    camp.net.huts.push(crate::core::net_hub::HutTerminal { hut: at, at, standing: true });
    assert!(camp.net_access().is_none(), "the network is off");
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:stick".into(), 3);

    come_home(&mut camp, &mut m, id);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    assert!(m.raid.spilled.is_empty(), "{:?}", m.raid.spilled);
    assert_eq!(camp.caravan(id).unwrap().cargo.get("minecraft:stick"), Some(&3));
    let owner = camp.owner;
    camp.caravan_report.insert(owner, id);
    let (window, _) = view(&camp, owner, &Live::default(), 0).unwrap();
    assert!(format!("{window:?}").contains("caravan_goods_wait"));
}

#[test]
fn goods_wait_while_a_store_of_the_colony_is_not_loaded() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.remove(&STOCK); // the only store is the far one
    let far = [camp.center[0] + 200, camp.center[1], camp.center[2]];
    camp.zones.push(crate::core::camp::Zone::new(9, crate::core::camp::ZoneKind::Stockpile, far, far));
    m.blocks.insert(far, BlockView::Unloaded);
    camp.scan(&m);
    assert!(!camp.rt.stores_seen);
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:stick".into(), 3);

    come_home(&mut camp, &mut m, id);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    assert!(camp.caravan(id).unwrap().trip.unload);
    assert!(m.raid.spilled.is_empty());

    // Loaded and seen to hold no chest: now there is no stockpile, and the goods go to the hall.
    m.blocks.remove(&far);
    camp.scan(&m);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    assert!(!camp.caravan(id).unwrap().trip.unload);
    assert!(m.raid.spilled.iter().any(|s| s.1 == "minecraft:stick" && s.2 == 3), "{:?}", m.raid.spilled);
}

#[test]
fn goods_wait_for_a_store_without_permitted_room_and_go_in_once_there_is() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert(STOCK, BlockView::Block { id: "minecraft:chest".into(), mature: false }); // a chest can be kept out
    camp.rt.stockpiles = vec![STOCK];
    camp.colony_chests.kept_out.insert(STOCK);
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:stick".into(), 3);

    come_home(&mut camp, &mut m, id);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Returned, "the people are home");
    assert!(car.trip.unload && car.trip.waiting);
    assert_eq!(car.cargo.get("minecraft:stick"), Some(&3));
    assert!(m.raid.spilled.is_empty(), "nothing waiting is dropped");

    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    camp.rt.stockpiles = vec![STOCK];
    camp.colony_chests.kept_out.clear();
    caravan_travel::lead(&mut camp, &mut m, 1_000_200);
    let car = camp.caravan(id).unwrap();
    assert!(!car.trip.unload && !car.trip.waiting && car.cargo.is_empty());
    assert_eq!(m.containers[&STOCK].get("minecraft:stick"), Some(&3));
    assert!(m.raid.spilled.is_empty());
}

#[test]
fn waiting_goods_come_out_at_the_hall_once_the_last_store_is_gone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert(STOCK, BlockView::Block { id: "minecraft:chest".into(), mature: false }); // a chest can be kept out
    camp.rt.stockpiles = vec![STOCK];
    camp.colony_chests.kept_out.insert(STOCK);
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);
    camp.caravans[0].cargo.insert("minecraft:stick".into(), 3);
    come_home(&mut camp, &mut m, id);
    caravan_travel::lead(&mut camp, &mut m, 1_000_000);
    assert!(camp.caravan(id).unwrap().trip.waiting);

    m.containers.remove(&STOCK);
    m.blocks.remove(&STOCK);
    camp.scan(&m);
    assert!(camp.rt.stockpiles.is_empty() && camp.rt.stores_seen);
    for now in [1_000_200, 1_000_400] {
        caravan_travel::lead(&mut camp, &mut m, now);
    }
    let car = camp.caravan(id).unwrap();
    assert!(!car.trip.unload && !car.trip.waiting && car.cargo.is_empty());
    let hall = camp.hall.unwrap_or(camp.center);
    let sticks: Vec<_> = m.raid.spilled.iter().filter(|s| s.1 == "minecraft:stick").collect();
    assert_eq!(sticks, [&(hall, "minecraft:stick".to_owned(), 3)], "once");
}

#[test]
fn a_refused_drop_waits_in_the_saved_queue() {
    let mut m = Mock { spill_refused: true, ..Mock::default() };
    let mut camp = camp_with(1, &mut m);
    camp.drop_or_queue(&mut m, [1, 64, 1], "minecraft:iron_sword", 2);
    assert_eq!(camp.raid_ai.fates.spill, [([1, 64, 1], "minecraft:iron_sword".to_owned(), 2)]);
    m.spill_refused = false;
    crate::core::raid_fate::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fates.spill.is_empty());
    assert!(m.raid.spilled.contains(&([1, 64, 1], "minecraft:iron_sword".into(), 2)));
}

#[test]
fn report_window_opens_and_old_reports_are_pruned() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let mut last = 0;
    for _ in 0..REPORTS_KEPT + 1 {
        last = set_out(&mut camp, vec![member], ExpeditionKind::Scout, 256);
        come_home(&mut camp, &mut m, last);
    }
    caravan_travel::tick(&mut camp, &m, 1_000_000);
    assert_eq!(camp.caravans.len(), REPORTS_KEPT);

    let owner = camp.owner;
    apply(
        &mut camp,
        owner,
        Screen::Caravans,
        &CaravanClick::Report(last),
        false,
    );
    assert_eq!(camp.caravan_report.get(&owner), Some(&last));
    assert_eq!(camp.caravan_report.get(&(owner + 1)), None, "another member's window stays on the list");
    assert!(view(&camp, owner, &Live::default(), 0).is_some());
    apply(
        &mut camp,
        owner,
        Screen::Caravans,
        &CaravanClick::CloseReport,
        false,
    );
    assert!(camp.caravan_report.is_empty());
}

#[test]
fn caravan_saved_before_travel_loads_with_an_empty_trip() {
    let old: Caravan = serde_json::from_str(r#"{"id":3,"state":"Outbound"}"#).unwrap();
    assert_eq!(old.trip, caravan_travel::Trip::default());
}

fn set_out_led(camp: &mut Camp, members: Vec<ColonistId>, x: i32) -> CaravanId {
    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Resource },
        mode: TravelMode::PlayerLed { player_uuid: 42 },
        destination: [x, 64, 0],
        members,
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    id
}

fn walk_party(camp: &Camp, m: &mut Mock, leader: [f64; 3]) {
    m.player = Some(leader);
    for c in &camp.colonists {
        m.pos.insert(c.id, leader);
    }
}

#[test]
fn led_party_collects_at_the_site_and_returns_with_its_leader() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out_led(&mut camp, vec![member], 500);
    assert_eq!(camp.caravan_leader(0), Some(42));
    assert!(!camp.colonist_away_on_caravan(0));

    walk_party(&camp, &mut m, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.state, CaravanState::Returning);
    assert!(!car.trip.loot.is_empty());

    walk_party(&camp, &mut m, [0.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 20);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
    assert_eq!(camp.colonists[0].on_caravan, None);
}

#[test]
fn a_left_or_recalled_party_goes_home_alone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let member = camp.colonists[0].id;
    let id = set_out_led(&mut camp, vec![member], 500);

    caravan_travel::lead(&mut camp, &mut m, 10_000);
    assert!(matches!(camp.caravan(id).unwrap().mode, TravelMode::PlayerLed { .. }));

    walk_party(&camp, &mut m, [200.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10_010);
    m.player = None;
    caravan_travel::lead(&mut camp, &mut m, 10_020);
    caravan_travel::lead(&mut camp, &mut m, 10_020 + caravan_travel::LEFT_GRACE);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.mode, TravelMode::Autonomous);
    assert_eq!(car.state, CaravanState::Returning);
    assert!(camp.colonist_away_on_caravan(0));

    let id = {
        camp.caravans.clear();
        camp.colonists[0].on_caravan = None;
        set_out_led(&mut camp, vec![member], 500)
    };
    camp.recall_caravan(id).unwrap();
    caravan_travel::lead(&mut camp, &mut m, 10);
    assert_eq!(camp.caravan(id).unwrap().mode, TravelMode::Autonomous);
}

#[test]
fn an_ambushed_party_cannot_move_until_it_wins() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].set_skill(Work::Guard, 20);
    let member = camp.colonists[0].id;
    let id = set_out(&mut camp, vec![member], ExpeditionKind::Scout, 32);
    camp.caravan_mut(id).unwrap().trip.ambush = Some(caravan_travel::Ambush::default());
    let eta = camp.caravan(id).unwrap().eta_tick;

    caravan_travel::tick(&mut camp, &m, eta + 1);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Outbound);

    come_home(&mut camp, &mut m, id);
    let car = camp.caravan(id).unwrap();
    assert!(car.trip.ambush.is_none());
    let at = |k| car.log.iter().position(|e| e.kind == k);
    if car.trip.dead.is_empty() {
        assert!(at(CaravanEventKind::AmbushWon).unwrap() < at(CaravanEventKind::Arrived).unwrap());
        assert!(car.eta_tick > eta);
    }
}

#[test]
fn a_led_party_holds_through_an_ambush_and_ignores_recall() {
    let mut m = Mock {
        raiders_come: true,
        ..Default::default()
    };
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.caravan_ambush_chance_percent = 500;
    let member = camp.colonists[0].id;
    let id = set_out_led(&mut camp, vec![member], 5000);
    walk_party(&camp, &mut m, [100.0, 64.0, 0.0]);

    let mut now = 10;
    caravan_travel::lead(&mut camp, &mut m, now);
    while camp.caravan(id).unwrap().trip.ambush.is_none() && now < 500 * HOUR {
        now += HOUR;
        caravan_travel::lead(&mut camp, &mut m, now);
    }
    assert!(camp.caravan(id).unwrap().trip.ambush.is_some());
    camp.recall_caravan(id).unwrap();
    caravan_travel::lead(&mut camp, &mut m, now + 1);
    let car = camp.caravan(id).unwrap();
    assert!(matches!(car.mode, TravelMode::PlayerLed { .. }));
    assert_eq!(camp.caravan_ambush_site(0), Some([100, 64, 0]));

    m.creatures.clear();
    caravan_travel::lead(&mut camp, &mut m, now + 2);
    let car = camp.caravan(id).unwrap();
    assert!(car.log.iter().any(|e| e.kind == CaravanEventKind::AmbushWon));
    caravan_travel::lead(&mut camp, &mut m, now + 3);
    assert_eq!(camp.caravan(id).unwrap().mode, TravelMode::Autonomous);
}

fn bread_lots(rot: f32, n: u32) -> Vec<crate::core::perish::Lot> {
    vec![crate::core::perish::Lot { rot, ..crate::core::perish::Lot::fresh(n, 0, 0) }]
}

#[test]
fn food_brought_back_keeps_its_spoilage() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out(&mut camp, vec![member], ExpeditionKind::Scout, 256);
    let car = camp.caravan_mut(id).unwrap();
    car.cargo.insert("minecraft:bread".into(), 6);
    car.perishables.insert("minecraft:bread".into(), bread_lots(0.5, 6));

    come_home(&mut camp, &mut m, id);

    let stored = m.containers[&STOCK]["minecraft:bread"];
    assert!(stored > 0);
    let lots = &camp.ledger.at(STOCK).unwrap().lots["minecraft:bread"];
    assert!(lots.iter().all(|l| l.rot >= 0.5), "{lots:?}");
    assert_eq!(lots.iter().map(|l| l.n).sum::<u32>(), stored);
}

#[test]
fn a_cancelled_caravan_returns_what_was_packed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let draft = CaravanDraft { destination: [200, 64, 0], members: vec![camp.colonists[0].id], ..Default::default() };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    camp.caravan_mut(id).unwrap().cargo.insert("minecraft:bread".into(), 5);

    camp.cancel_caravan(id, 10).unwrap();
    assert_eq!(camp.colonists[0].on_caravan, None);
    assert_eq!(camp.active_caravans().count(), 0);
    caravan_travel::lead(&mut camp, &mut m, 20);

    assert_eq!(m.containers[&STOCK].get("minecraft:bread").copied(), Some(5));
    assert!(camp.caravans.is_empty());
}

#[test]
fn a_trip_saved_before_stragglers_and_stalls_loads() {
    let old: caravan_travel::Trip = serde_json::from_str(r#"{"hour_tick":5}"#).unwrap();
    assert_eq!(old.hour_tick, 5);
    assert!(!old.unload && old.seen.is_empty() && old.stranded.is_empty() && old.stall.is_none());
}

fn donkey(camp: &mut Camp, uuid: u128) {
    camp.herd.push(crate::core::animals::HerdAnimal {
        uuid,
        kind: "minecraft:donkey".into(),
        name: String::new(),
        pos: CENTER,
        marks: Default::default(),
        pen: None,
        area: None,
        data: Default::default(),
        baby: Some(false),
        health: Some((20.0, 20.0)),
    });
}

fn set_out_led_with_donkey(camp: &mut Camp, uuid: u128) -> CaravanId {
    donkey(camp, uuid);
    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Resource },
        mode: TravelMode::PlayerLed { player_uuid: 42 },
        destination: [500, 64, 0],
        members: vec![camp.colonists[0].id],
        animals: vec![uuid],
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    id
}

#[test]
fn unloaded_followers_are_fetched_and_their_chunk_released() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out_led_with_donkey(&mut camp, 7001);
    let chunk = crate::core::claims::chunk([500, 64, 0]);

    walk_party(&camp, &mut m, [0.0, 64.0, 0.0]);
    m.animals_at.insert(7001, [0.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10);
    walk_party(&camp, &mut m, [500.0, 64.0, 0.0]);
    m.animals_at.insert(7001, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 20);

    // The leader walks off and both followers unload.
    m.pos.remove(&member);
    m.animals_at.remove(&7001);
    m.player = None;
    caravan_travel::lead(&mut camp, &mut m, 30);
    let now = 30 + caravan_travel::LEFT_GRACE;
    caravan_travel::lead(&mut camp, &mut m, now);
    assert_eq!(camp.caravan(id).unwrap().mode, TravelMode::Autonomous);
    assert_eq!(camp.caravan(id).unwrap().trip.stranded.len(), 2);
    assert!(m.held_chunks.contains(&chunk));

    m.pos.insert(member, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, now + 1);
    assert!(!m.pos.contains_key(&member), "fetched and taken out of the world");
    assert!(m.held_chunks.contains(&chunk), "the donkey still waits there");

    m.animals_at.insert(7001, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, now + 2);
    assert!(!m.animals_at.contains_key(&7001));
    assert!(camp.caravan(id).unwrap().trip.stranded.is_empty());
    assert!(m.held_chunks.is_empty());

    come_home(&mut camp, &mut m, id);
    assert_eq!(m.pos[&member], [0.5, 64.0, 0.5]);
    assert_eq!(m.animals_at[&7001], [0.5, 64.0, 0.5]);
}

/// Two colonists and a donkey set out alone; the donkey is loaded beside them.
fn set_out_alone_with_donkey(camp: &mut Camp, m: &mut Mock) -> CaravanId {
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    camp.rt.stockpiles = vec![STOCK];
    donkey(camp, 7001);
    m.animals_at.insert(7001, [3.0, 64.0, 0.0]);
    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Scout },
        destination: [200, 64, 0],
        members: camp.colonists.iter().map(|c| c.id).collect(),
        animals: vec![7001],
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    caravan_travel::lead(camp, m, 0);
    assert_eq!(m.pos.len(), 2, "still packing");
    camp.depart_caravan(id, None, 0).unwrap();
    caravan_travel::lead(camp, m, 1);
    id
}

#[test]
fn a_lone_party_leaves_the_world_and_comes_back_at_the_border() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = set_out_alone_with_donkey(&mut camp, &mut m);
    let members: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();

    assert!(m.pos.is_empty() && m.animals_at.is_empty());
    assert_eq!(camp.caravan(id).unwrap().trip.stowed.len(), 3);
    for i in 0..2 {
        assert!(camp.colonist_away_on_caravan(i));
        assert!(camp.off_board(i));
    }
    let home = camp.caravan(id).unwrap().trip.muster.expect("where they left");
    come_home(&mut camp, &mut m, id);

    let at = [f64::from(home[0]) + 0.5, f64::from(home[1]), f64::from(home[2]) + 0.5];
    assert_eq!(m.pos[&members[0]], at);
    assert_eq!(m.pos[&members[1]], at);
    assert_eq!(m.animals_at[&7001], at);
    assert!(m.stowed_entities.is_empty());
    assert!(camp.caravan(id).unwrap().trip.stowed.is_empty());
    assert!(!camp.colonist_away_on_caravan(0));
    assert_eq!(camp.colonists[0].on_caravan, None);
    assert_eq!(camp.colonists[0].name, "C0");
}

#[test]
fn a_reload_while_away_brings_everyone_back_once() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = set_out_alone_with_donkey(&mut camp, &mut m);

    let mut back = crate::core::camp::decode(&crate::core::camp::encode(&camp)).unwrap();
    assert_eq!(back.caravan(id).unwrap().trip.stowed, camp.caravan(id).unwrap().trip.stowed);
    back.rt.stockpiles = vec![STOCK];
    caravan_travel::lead(&mut back, &mut m, 2);
    assert_eq!(back.caravan(id).unwrap().trip.stowed.len(), 3);

    come_home(&mut back, &mut m, id);
    assert_eq!(m.pos.len(), 2);
    assert_eq!(m.animals_at.len(), 1);
    assert!(m.stowed_entities.is_empty());
}

#[test]
fn a_removal_the_server_never_saved_is_not_doubled() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = set_out_alone_with_donkey(&mut camp, &mut m);
    // The old entity is back after the restart.
    let first = camp.colonists[0].id;
    m.pos.insert(first, [1.0, 64.0, 0.0]);

    caravan_travel::lead(&mut camp, &mut m, 2);
    assert!(!m.pos.contains_key(&first));
    assert_eq!(camp.caravan(id).unwrap().trip.stowed.len(), 3);
    come_home(&mut camp, &mut m, id);
    assert_eq!(m.pos.len(), 2);
}

#[test]
fn an_unloaded_return_chunk_is_held_until_everyone_is_back() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = set_out_alone_with_donkey(&mut camp, &mut m);
    let home = camp.caravan(id).unwrap().trip.muster.unwrap();
    let chunk = crate::core::claims::chunk(home);
    m.unloaded_chunks.insert(chunk);

    come_home(&mut camp, &mut m, id);
    assert!(m.pos.is_empty(), "not put into an unloaded chunk");
    assert!(m.held_chunks.contains(&chunk));
    assert_eq!(camp.caravan(id).unwrap().trip.stowed.len(), 3);
    assert!(camp.colonist_away_on_caravan(0), "still out until the entity is back");
    // The caravan is over; only being kept still rules them out of the next one.
    assert!(!eligible_colonist(&camp, &camp.colonists[0], 1_000_000));
    assert!(!eligible_pack_animal(&camp, &camp.herd[0], None));

    // The held chunk is in by the next pass.
    m.unloaded_chunks.clear();
    caravan_travel::lead(&mut camp, &mut m, 1_000_001);
    assert_eq!(m.pos.len(), 2);
    assert_eq!(m.animals_at.len(), 1);
    assert!(m.held_chunks.is_empty());
    assert!(camp.caravan(id).unwrap().trip.stowed.is_empty());
    assert!(eligible_pack_animal(&camp, &camp.herd[0], None));
}

#[test]
fn a_recalled_party_leaves_the_world_from_where_it_stands() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out_led_with_donkey(&mut camp, 7001);
    walk_party(&camp, &mut m, [200.0, 64.0, 0.0]);
    m.animals_at.insert(7001, [200.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10);
    assert!(m.pos.contains_key(&member) && m.stowed_entities.is_empty(), "a led party stays");

    camp.recall_caravan(id).unwrap();
    caravan_travel::lead(&mut camp, &mut m, 20);
    assert!(m.pos.is_empty() && m.animals_at.is_empty());
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.trip.stowed.len(), 2);
    assert!(car.trip.stranded.is_empty());
    assert!(m.held_chunks.is_empty());
}

#[test]
fn a_death_on_the_road_happens_once_the_body_is_back() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = set_out_alone_with_donkey(&mut camp, &mut m);
    let dead = camp.colonists[0].id;
    camp.colonists[0].body.slay();
    camp.sync_body(0, &mut m, 3);
    assert!(m.killed.is_empty(), "nothing to kill yet");

    come_home(&mut camp, &mut m, id);
    assert_eq!(m.killed.iter().filter(|k| k.0 == dead).count(), 1);
    assert!(m.pos.contains_key(&dead));
}

#[test]
fn the_camp_tick_leaves_the_needs_and_mood_of_away_members_alone() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    set_out_alone_with_donkey(&mut camp, &mut m);
    let before = (camp.colonists[0].hunger, camp.colonists[0].rest);
    camp.colonists[0].mood = 77;

    for t in 2..400 {
        m.time = t;
        camp.tick(&mut m);
    }

    let c = &camp.colonists[0];
    assert_eq!((c.hunger, c.rest), before);
    assert_eq!(c.mood, 77);
    assert!(c.task.is_none());
    assert!(m.pos.is_empty(), "nothing respawned them");
}

#[test]
fn a_trip_saved_before_stowing_still_finishes() {
    let old: caravan_travel::Trip = serde_json::from_str(r#"{"hour_tick":5,"stranded":[]}"#).unwrap();
    assert!(old.stowed.is_empty());

    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out(&mut camp, vec![member], ExpeditionKind::Scout, 32);
    let mut val: serde_json::Value = serde_json::from_str(&crate::core::camp::encode(&camp)).unwrap();
    assert!(val.pointer_mut("/caravans/0/trip").unwrap().as_object_mut().unwrap().remove("stowed").is_some());
    let mut camp = crate::core::camp::decode(&val.to_string()).unwrap();
    camp.rt.stockpiles = vec![STOCK];

    come_home(&mut camp, &mut m, id);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
    assert!(m.pos.contains_key(&member));
}

#[test]
fn the_leader_loads_a_pack_animal_up_to_the_party_limit() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = set_out_led_with_donkey(&mut camp, 7001);
    assert_eq!(camp.led_pack_animal(42, 7001), Some(id));
    assert_eq!(camp.led_pack_animal(43, 7001), None);
    assert_eq!(camp.led_pack_animal(42, 7002), None);

    let loaded = camp.load_caravan(id, "minecraft:cobblestone", 100_000, 10);
    assert!(loaded > 0 && loaded < 100_000);
    assert_eq!(camp.caravan(id).unwrap().cargo["minecraft:cobblestone"], loaded);
    assert_eq!(camp.load_caravan(id, "minecraft:cobblestone", 1, 11), 0);
}

#[test]
fn a_led_ambush_is_not_escaped_by_the_leader_leaving() {
    let mut m = Mock {
        raiders_come: true,
        ..Default::default()
    };
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.caravan_ambush_chance_percent = 500;
    let member = camp.colonists[0].id;
    let id = set_out_led(&mut camp, vec![member], 5000);
    walk_party(&camp, &mut m, [100.0, 64.0, 0.0]);
    let mut now = 10;
    caravan_travel::lead(&mut camp, &mut m, now);
    while camp.caravan(id).unwrap().trip.ambush.is_none() && now < 500 * HOUR {
        now += HOUR;
        caravan_travel::lead(&mut camp, &mut m, now);
    }
    assert!(camp.caravan(id).unwrap().trip.ambush.is_some());

    m.player = None;
    caravan_travel::lead(&mut camp, &mut m, now + 1);
    caravan_travel::lead(&mut camp, &mut m, now + 1 + caravan_travel::LEFT_GRACE);
    let car = camp.caravan(id).unwrap();
    assert!(car.trip.ambush.is_some());
    assert!(matches!(car.mode, TravelMode::PlayerLed { .. }));

    m.creatures.clear();
    caravan_travel::lead(&mut camp, &mut m, now + 2 + caravan_travel::LEFT_GRACE);
    let car = camp.caravan(id).unwrap();
    assert!(car.trip.ambush.is_none());
    assert!(car.log.iter().any(|e| e.kind == CaravanEventKind::AmbushWon));
}

#[test]
fn a_party_wiped_in_an_ambush_releases_its_chunks_and_brings_the_animals_home() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let member = camp.colonists[0].id;
    let id = set_out_led_with_donkey(&mut camp, 7001);
    let chunk = crate::core::claims::chunk([500, 64, 0]);

    walk_party(&camp, &mut m, [0.0, 64.0, 0.0]);
    m.animals_at.insert(7001, [0.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 10);
    walk_party(&camp, &mut m, [500.0, 64.0, 0.0]);
    m.animals_at.insert(7001, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, 20);
    m.pos.remove(&member);
    m.animals_at.remove(&7001);
    m.player = None;
    caravan_travel::lead(&mut camp, &mut m, 30);
    let now = 30 + caravan_travel::LEFT_GRACE;
    caravan_travel::lead(&mut camp, &mut m, now);
    assert!(m.held_chunks.contains(&chunk));

    camp.caravan_mut(id).unwrap().trip.ambush = Some(caravan_travel::Ambush::default());
    camp.died(member, "minecraft:generic", [500, 64, 0], now);
    caravan_travel::tick(&mut camp, &m, now + 1);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);

    m.animals_at.insert(7001, [500.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, now + 2);
    assert_eq!(m.animals_at[&7001], [0.5, 64.0, 0.5]);
    assert!(m.held_chunks.is_empty());
}

#[test]
fn a_party_sent_home_during_an_ambush_leaves_the_world() {
    let mut m = Mock {
        raiders_come: true,
        ..Default::default()
    };
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.caravan_ambush_chance_percent = 500;
    let member = camp.colonists[0].id;
    let id = set_out_led(&mut camp, vec![member], 5000);
    walk_party(&camp, &mut m, [100.0, 64.0, 0.0]);
    let mut now = 10;
    caravan_travel::lead(&mut camp, &mut m, now);
    while camp.caravan(id).unwrap().trip.ambush.is_none() && now < 500 * HOUR {
        now += HOUR;
        caravan_travel::lead(&mut camp, &mut m, now);
    }
    assert!(camp.caravan(id).unwrap().trip.ambush.is_some());

    // The leader is gone and nobody stands at the fight.
    m.player = None;
    m.pos.insert(member, [3000.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, now + 1);
    caravan_travel::lead(&mut camp, &mut m, now + 1 + caravan_travel::LEFT_GRACE);
    let car = camp.caravan(id).unwrap();
    assert_eq!(car.mode, TravelMode::Autonomous);
    assert!(car.trip.ambush.is_some(), "the fight goes on off the map");
    assert!(!m.pos.contains_key(&member));
    assert_eq!(car.trip.stowed.len(), 1);
    assert!(car.trip.stranded.is_empty());
}

#[test]
fn a_member_away_with_a_caravan_stays_on_the_roster() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    let away = camp.colonists[0].id;
    let warden = camp.colonists[1].id;
    set_out(&mut camp, vec![away], ExpeditionKind::Scout, 2000);

    assert!(!camp.banish(away));
    // One ordered before the party left waits until they are back.
    camp.rt.banished.push(away);
    camp.banish_pass(&mut m, 10);
    assert!(camp.index(away).is_some());
    camp.rt.banished.clear();

    let name = camp.colonists[0].name.clone();
    let why = crate::line!("message.foundry_settlements.colonist_on_caravan", "%s is with a caravan.", name);
    assert_eq!(camp.arrest_colonist(&mut m, away, warden, 10), crate::core::jail::Arrest::Refused(why.clone()));
    assert_eq!(crate::core::captivity::take_colonist(&mut camp, &mut m, away, 3, 10), Err(why.clone()));
    camp.colonists[0].sleeper = Some(crate::core::rumour::Sleeper { faction: 3, due: 10 });
    assert_eq!(crate::core::rumour::trigger_betrayal(&mut camp, &mut m, away, 10), Err(why));
    let i = camp.index(away).unwrap();
    let kind = crate::core::mind::BreakKind::MurderousRage;
    let at_warden = Some(crate::core::mind::Target::Colonist(warden.0));
    assert!(!camp.start_break(i, &mut m, kind, kind.tier(), at_warden, crate::core::mind::Cause::Debug, 10));
    assert!(camp.index(away).is_some());
}

/// Walks a lone party hour by hour until it is caught, with a player waiting on the road when `watch`.
fn caught_on_the_road(watch: bool) -> (Camp, Mock, CaravanId, u64) {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    for c in &mut camp.colonists {
        c.set_skill(Work::Guard, 10);
    }
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 20_000);
    camp.caravan_mut(id).unwrap().cargo.insert("minecraft:stick".into(), 3);
    camp.rt.rules.caravan_ambush_chance_percent = 500;
    for hour in 1..150 {
        let now = hour * HOUR;
        m.time = now;
        caravan_travel::lead(&mut camp, &mut m, now);
        m.watcher = watch.then(|| caravan_battle::road_spot(camp.caravan(id).unwrap(), now));
        caravan_travel::tick(&mut camp, &m, now);
        if ambushes(&camp, id, CaravanEventKind::Ambush) > 0 {
            camp.rt.rules.caravan_ambush_chance_percent = 0;
            return (camp, m, id, now);
        }
    }
    panic!("never ambushed");
}

fn ambushes(camp: &Camp, id: CaravanId, kind: CaravanEventKind) -> usize {
    camp.caravan(id).unwrap().log.iter().filter(|e| e.kind == kind).count()
}

fn battle(camp: &Camp, id: CaravanId) -> caravan_battle::Battle {
    camp.caravan(id).unwrap().trip.battle.clone().unwrap()
}

fn marked(camp: &Camp) -> bool {
    camp.trade.events.markers.iter().any(|x| x.id.starts_with("caravan-battle-"))
}

#[test]
fn an_ambush_nobody_watches_is_fought_off_the_map_and_leaves_no_site() {
    let (mut camp, mut m, id, caught) = caught_on_the_road(false);
    for hour in 0..48 {
        let now = caught + hour * HOUR;
        caravan_travel::tick(&mut camp, &m, now);
        caravan_travel::lead(&mut camp, &mut m, now);
        if camp.caravan(id).unwrap().trip.battle.is_none() {
            break;
        }
    }
    let car = camp.caravan(id).unwrap();
    assert!(car.trip.battle.is_none() && car.trip.ambush.is_none());
    assert_eq!(ambushes(&camp, id, CaravanEventKind::AmbushWon), 1);
    assert_eq!(m.raid.next, 0, "nothing was spawned");
    assert!(!marked(&camp) && m.held_chunks.is_empty() && m.pos.is_empty());
}

#[test]
fn a_watched_ambush_is_fought_on_a_temporary_site_and_won_once_over_a_reload() {
    let (mut camp, mut m, id, now) = caught_on_the_road(true);
    caravan_travel::lead(&mut camp, &mut m, now);
    let fight = battle(&camp, id);
    let post = fight.post.unwrap();
    assert!(fight.live && (2..=4).contains(&fight.foes.len()));
    assert_eq!(m.pos.len(), 2, "both members stand at the site");
    assert!(m.pos.values().all(|p| (p[0] - f64::from(post[0])).abs() <= 3.0));
    assert!(m.held_chunks.contains(&crate::core::claims::chunk(post)));
    assert!(marked(&camp));
    caravan_travel::tick(&mut camp, &m, now + 2 * HOUR);
    assert!(camp.caravan(id).unwrap().trip.ambush.is_some(), "no dice while the fight is live");

    let mut camp = crate::core::camp::decode(&crate::core::camp::encode(&camp)).unwrap();
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    caravan_travel::lead(&mut camp, &mut m, now + 2 * HOUR);
    assert_eq!(battle(&camp, id).foes, fight.foes);
    assert_eq!(m.raid.raiders.len(), fight.foes.len(), "nobody new after the reload");

    for &foe in &fight.foes {
        assert!(crate::core::raid_fate::died(&mut camp, foe, caravan_battle::FOE, None, now));
        assert!(!crate::core::raid_fate::died(&mut camp, foe, caravan_battle::FOE, None, now));
    }
    caravan_travel::lead(&mut camp, &mut m, now + 2 * HOUR + 20);
    caravan_travel::lead(&mut camp, &mut m, now + 2 * HOUR + 40);
    assert_eq!(ambushes(&camp, id, CaravanEventKind::AmbushWon), 1);
    assert!(camp.caravan(id).unwrap().trip.battle.is_none());
    assert!(!marked(&camp) && m.held_chunks.is_empty() && m.pos.is_empty());

    come_home(&mut camp, &mut m, id);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
    assert_eq!(m.pos.len(), 2);
    assert_eq!(m.containers[&STOCK].get("minecraft:stick").copied(), Some(3));
}

#[test]
fn a_fight_left_behind_goes_off_the_map_and_one_that_drags_stays_there() {
    let (mut camp, mut m, id, now) = caught_on_the_road(true);
    caravan_travel::lead(&mut camp, &mut m, now);
    let first = battle(&camp, id);

    m.watcher = None;
    caravan_travel::lead(&mut camp, &mut m, now + 20);
    let away = battle(&camp, id);
    assert!(!away.live && away.post.is_none());
    assert_eq!(usize::from(away.left), first.foes.len());
    assert_eq!(m.raid.removed, first.foes);
    assert!(m.pos.is_empty() && m.held_chunks.is_empty());

    m.watcher = Some(first.at);
    caravan_travel::lead(&mut camp, &mut m, now + 40);
    let back = battle(&camp, id);
    assert!(back.live && back.foes.len() == first.foes.len() && back.foes != first.foes);

    let late = now + 40 + caravan_battle::LIVE_LIMIT;
    caravan_travel::lead(&mut camp, &mut m, late);
    caravan_travel::lead(&mut camp, &mut m, late + 20);
    let closed = battle(&camp, id);
    assert!(closed.closed && !closed.live && m.pos.is_empty());
    for day in 1..4 {
        caravan_travel::tick(&mut camp, &m, late + day * 24 * HOUR);
    }
    caravan_travel::lead(&mut camp, &mut m, late + 72 * HOUR);
    assert!(camp.caravan(id).unwrap().trip.ambush.is_none(), "the ambush ends");
    assert!(camp.caravan(id).unwrap().trip.battle.is_none() && !marked(&camp));
}

#[test]
fn members_at_the_site_fight_the_attackers() {
    let (mut camp, mut m, id, now) = caught_on_the_road(true);
    caravan_travel::lead(&mut camp, &mut m, now);
    assert!(!m.creatures.is_empty());
    assert!(run(&mut camp, &mut m, 900, |_, m| m.creatures.is_empty()));
    assert!(camp.caravan_battle_post(0).is_some() || camp.caravan(id).unwrap().trip.ambush.is_none());
}
