//! #449: opening, answering, timing out and saving a faction demand.

use super::*;
use crate::core::faction_demand::{self, ANSWER_TICKS, Demand, Want};
use crate::core::factions::FactionKind;
use crate::core::traders::SILVER;

const OWNER: u128 = 0xDE4A;

fn setup() -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Demandton", [0, 64, 0]);
    camp.factions.ensure(42, 50);
    camp.factions.set(FactionKind::Barbarians.slot(), -100.0);
    for (i, name) in ["Ada", "Bram", "Cora", "Dov"].iter().enumerate() {
        camp.enlist(0x2000 + i as u128, name, 100);
    }
    camp.rt.raid_settings.enabled = true;
    camp.raids.enabled = true;
    let m = Mock {
        online: vec![OWNER],
        time: 1000,
        ..Mock::default()
    };
    (camp, m)
}

fn demand(camp: &mut Camp, want: Want) {
    camp.trade.events.demand = Some(Demand {
        serial: 7,
        faction: FactionKind::Barbarians.slot(),
        want,
        left: ANSWER_TICKS,
        seen: 1000,
        answer: None,
        refused: false,
    });
}

#[test]
fn opens_once_and_only_while_raids_are_on() {
    let (mut camp, _) = setup();
    assert!(faction_demand::open(&mut camp, 1000, 5));
    assert!(
        !faction_demand::open(&mut camp, 1000, 6),
        "one demand at a time"
    );
    camp.trade.events.demand = None;
    camp.raids.enabled = false;
    assert!(!faction_demand::open(&mut camp, 1000, 7));
}

#[test]
fn a_stale_serial_answers_nothing() {
    let (mut camp, _) = setup();
    demand(
        &mut camp,
        Want::Goods {
            item: SILVER.into(),
            count: 1,
        },
    );
    faction_demand::answer(&mut camp, 8, true);
    assert_eq!(camp.trade.events.demand.as_ref().unwrap().answer, None);
}

#[test]
fn giving_without_the_goods_keeps_the_demand_open() {
    let (mut camp, mut m) = setup();
    demand(
        &mut camp,
        Want::Goods {
            item: SILVER.into(),
            count: 5,
        },
    );
    faction_demand::answer(&mut camp, 7, true);
    faction_demand::step(&mut camp, &mut m, 1020);
    let d = camp.trade.events.demand.as_ref().expect("still open");
    assert!(d.answer.is_none() && !d.refused);
}

#[test]
fn handing_over_a_colonist_removes_them() {
    let (mut camp, mut m) = setup();
    let id = camp.colonists[0].id;
    demand(
        &mut camp,
        Want::Colonist {
            id,
            name: "Ada".into(),
        },
    );
    faction_demand::answer(&mut camp, 7, true);
    faction_demand::step(&mut camp, &mut m, 1020);
    assert!(camp.index(id).is_none());
    assert!(camp.trade.events.demand.is_none());
}

#[test]
fn a_colonist_away_with_a_caravan_cannot_be_handed_over() {
    let (mut camp, mut m) = setup();
    let id = camp.colonists[0].id;
    let draft = crate::core::caravan::CaravanDraft {
        purpose: crate::core::caravan::Purpose::Expedition {
            site: None,
            kind: crate::core::caravan::ExpeditionKind::Scout,
        },
        destination: [2000, 64, 0],
        members: vec![id],
        ..Default::default()
    };
    let car = camp.form_caravan(None, draft, 1000).unwrap();
    camp.depart_caravan(car, None, 1000).unwrap();
    demand(
        &mut camp,
        Want::Colonist {
            id,
            name: "Ada".into(),
        },
    );
    faction_demand::answer(&mut camp, 7, true);
    faction_demand::step(&mut camp, &mut m, 1020);
    assert!(camp.index(id).is_some());
    let d = camp.trade.events.demand.as_ref().expect("still open");
    assert!(d.answer.is_none() && !d.refused);
}

#[test]
fn the_deadline_waits_for_a_manager_and_then_refuses() {
    let (mut camp, mut m) = setup();
    demand(
        &mut camp,
        Want::Goods {
            item: SILVER.into(),
            count: 5,
        },
    );
    m.online.clear();
    faction_demand::step(&mut camp, &mut m, 1200);
    assert_eq!(
        camp.trade.events.demand.as_ref().unwrap().left,
        ANSWER_TICKS
    );
    m.online = vec![OWNER];
    camp.trade.events.demand.as_mut().unwrap().left = 10;
    faction_demand::step(&mut camp, &mut m, 1220);
    assert!(
        camp.rt
            .jail
            .notes
            .iter()
            .any(|n| n.key == "message.foundry_settlements.faction_demand_refused")
    );
    assert!(camp.trade.events.demand.as_ref().is_none_or(|d| d.refused));
}

#[test]
fn a_refused_demand_sends_no_raid_while_nobody_is_free() {
    for jailed in [false, true] {
        // A colony a raid can really come to, so that only the prisoners keep it away.
        let mut camp = super::raids_tests::colony(8, 8, &[1; 8]);
        let mut m = super::raids_tests::online();
        m.raid.on = true;
        m.time = 1000;
        camp.raids.beds = 8;
        camp.factions.ensure(42, 50);
        camp.factions.set(FactionKind::Barbarians.slot(), -100.0);
        camp.rt.raid_settings.enabled = true;
        camp.raids.enabled = true;
        demand(&mut camp, Want::Goods { item: SILVER.into(), count: 5 });
        if jailed {
            for i in 0..camp.colonists.len() {
                assert!(camp.imprison(i, [0, 64, 4 + i as i32], 120));
            }
        }
        camp.trade.events.demand.as_mut().unwrap().left = 10;
        faction_demand::step(&mut camp, &mut m, 1220);
        assert_eq!(camp.raids.active.is_none(), jailed, "jailed: {jailed}");
        assert_eq!(camp.trade.events.demand.is_some(), jailed, "the demand waits");
    }
}

#[test]
fn old_saves_load_and_an_open_demand_round_trips() {
    let (mut camp, _) = setup();
    let mut old = serde_json::to_value(&camp.trade.events).unwrap();
    old.as_object_mut().unwrap().remove("demand");
    camp.trade.events = serde_json::from_value(old).unwrap();
    assert!(camp.trade.events.demand.is_none());
    demand(
        &mut camp,
        Want::Goods {
            item: SILVER.into(),
            count: 5,
        },
    );
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::core::events::EventState>(&saved).unwrap(),
        camp.trade.events
    );
}
