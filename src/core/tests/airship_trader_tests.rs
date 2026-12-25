use super::*;
use crate::core::airship_trader::PASS_TICKS;
use crate::core::power_machines::ConsumerKind;

const AT: u64 = 1_000;

fn called_camp() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(3);
    camp.factions.set(civil(), 0.0);
    let mut w = EventMockWorld {
        time: AT,
        ..Default::default()
    };
    camp.fire_event_by_id(&mut w, AT, "airship_trader", None)
        .unwrap();
    (camp, w)
}

#[test]
fn airship_passes_without_walking_in_and_leaves() {
    let (mut camp, mut w) = called_camp();
    let car = camp.trade.caravan.clone().unwrap();
    assert_eq!(car.kind, TraderKind::Airship);
    assert_eq!((car.uuid, car.leaves), (0, AT + PASS_TICKS));
    assert!(!car.offers.is_empty() && car.captives.is_empty());
    assert!(camp.trade.guests.is_empty());
    camp.trade_tick(&mut w, car.leaves - 1);
    assert!(camp.airship_overhead());
    camp.trade_tick(&mut w, car.leaves + 100);
    assert!(camp.trade.caravan.is_none());
}

#[test]
fn airship_trade_needs_a_powered_telegraph() {
    let (mut camp, _) = called_camp();
    camp.rt.trade.stock.insert(SILVER.to_owned(), 100_000);
    let before = camp.trade.caravan.clone();
    assert!(!camp.airship_reachable());
    assert!(!camp.trade_act(&Act::Buy(0), false, AT));
    assert_eq!(camp.trade.caravan, before);
    camp.rt.powered_telegraphs.push([0, 64, 0]);
    assert!(camp.airship_reachable());
    assert!(camp.trade_act(&Act::Buy(0), false, AT));
}

#[test]
fn the_comms_right_is_enough_to_trade_over_the_radio() {
    use crate::core::permissions::{Action, Rank};
    use crate::core::screens::{Click, may_click};
    let (mut camp, _) = called_camp();
    let (friend, buy, hire) = (77, Click::Trade(Act::Buy(0)), Click::Trade(Act::Hire(1)));
    camp.permissions.set_rank(friend, Rank::Friend);
    camp.permissions.set(Rank::Friend, Action::UseComms, true).unwrap();
    assert!(!may_click(&camp, friend, &buy), "no radio");
    camp.rt.powered_telegraphs.push([0, 64, 0]);
    assert!(may_click(&camp, friend, &buy) && may_click(&camp, camp.owner, &buy));
    assert!(!may_click(&camp, friend, &hire), "a guest is hired at home");
    camp.permissions.set(Rank::Friend, Action::UseComms, false).unwrap();
    assert!(!may_click(&camp, friend, &buy));
    camp.permissions.set(Rank::Friend, Action::UseComms, true).unwrap();
    camp.trade.caravan.as_mut().unwrap().kind = TraderKind::Bulk;
    assert!(!may_click(&camp, friend, &buy), "a caravan at the gate needs a manager");
}

#[test]
fn airship_waits_while_a_caravan_is_here() {
    let (mut camp, mut w) = called_camp();
    assert!(
        camp.fire_event_by_id(&mut w, AT, "airship_trader", None)
            .is_err()
    );
    assert!(!camp.begin_airship(AT, PASS_TICKS, 1));
}

#[test]
fn airship_survives_a_save() {
    let (camp, _) = called_camp();
    let loaded: TradeState =
        serde_json::from_str(&serde_json::to_string(&camp.trade).unwrap()).unwrap();
    assert_eq!(loaded.caravan, camp.trade.caravan);
}

#[test]
fn radio_telegraph_is_an_lv_consumer() {
    use crate::core::airship_trader::RADIO_TELEGRAPH;
    assert_eq!(
        ConsumerKind::from_block_id(RADIO_TELEGRAPH),
        Some(ConsumerKind::RadioTelegraph)
    );
    assert_eq!(ConsumerKind::RadioTelegraph.block_id(), RADIO_TELEGRAPH);
}
