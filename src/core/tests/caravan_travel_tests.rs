use super::*;
use crate::core::body::Damage;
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

fn come_home(camp: &mut Camp, m: &Mock, id: CaravanId) {
    for _ in 0..50 {
        caravan_travel::tick(camp, m, 1_000_000);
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

    come_home(&mut camp, &m, id);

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
    assert_eq!(camp.rt.refunds.get("minecraft:stick").copied(), Some(3));
    for (item, n) in &car.trip.loot {
        assert!(camp.rt.refunds.get(item).copied().unwrap_or(0) >= *n);
    }
    camp.pay_refunds(&mut m);
    assert_eq!(
        m.containers[&STOCK].get("minecraft:stick").copied(),
        Some(3)
    );
}

#[test]
fn return_waits_for_a_stockpile() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles.clear();
    let members = vec![camp.colonists[0].id];
    let id = set_out(&mut camp, members, ExpeditionKind::Scout, 256);

    come_home(&mut camp, &m, id);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returning);

    camp.rt.stockpiles = vec![STOCK];
    come_home(&mut camp, &m, id);
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Returned);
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
        come_home(&mut camp, &m, last);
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
    assert_eq!(camp.caravan_report, Some(last));
    assert!(view(&camp, owner, &Live::default(), 0).is_some());
    apply(
        &mut camp,
        owner,
        Screen::Caravans,
        &CaravanClick::CloseReport,
        false,
    );
    assert_eq!(camp.caravan_report, None);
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

    come_home(&mut camp, &m, id);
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
