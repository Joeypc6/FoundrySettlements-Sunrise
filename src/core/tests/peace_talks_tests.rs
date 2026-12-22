use crate::core::camp::Camp;
use crate::core::caravan::Purpose;
use crate::core::events::EventState;
use crate::core::factions::Status;
use crate::core::peace_talks::{self, ANSWER_DAYS, Invitation, Outcome};
use crate::core::traders::DAY;
use crate::core::{ColonistId, Work};

fn camp() -> Camp {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.factions.ensure(1, 0);
    for i in 0..2u128 {
        camp.recruit(10 + i, &format!("Col{i}"), 0);
    }
    camp
}

#[test]
fn social_skill_moves_the_outcome_table_from_disaster_to_triumph() {
    assert_eq!(Outcome::of(1, 0), Outcome::Disaster);
    assert_eq!(Outcome::of(1, 99), Outcome::Success);
    assert_eq!(Outcome::of(10, 0), Outcome::Failure);
    assert_eq!(Outcome::of(10, 99), Outcome::Triumph);
    for rolled in 0..100 {
        assert!(
            Outcome::of(10, rolled).goodwill() >= Outcome::of(1, rolled).goodwill(),
            "{rolled}"
        );
    }
}

#[test]
fn an_invitation_opens_once_and_lapses_after_fifteen_days() {
    let mut camp = camp();
    assert!(peace_talks::invite(&mut camp, 100, 3));
    let open = camp.trade.events.peace_talks.unwrap();
    assert_eq!(open.until, 100 + ANSWER_DAYS * DAY);
    assert_ne!(
        camp.factions.get(open.faction).unwrap().status,
        Status::Ally
    );
    assert!(!peace_talks::invite(&mut camp, 200, 4));
    peace_talks::expire(&mut camp, open.until - 1);
    assert!(camp.trade.events.peace_talks.is_some());
    peace_talks::expire(&mut camp, open.until);
    assert!(camp.trade.events.peace_talks.is_none());
}

#[test]
fn sending_a_negotiator_takes_one_colonist_and_closes_the_invitation() {
    let mut camp = camp();
    let id = camp.colonists[0].id;
    assert!(peace_talks::send(&mut camp, id, 0).is_err());
    assert!(peace_talks::invite(&mut camp, 0, 3));
    let faction = camp.trade.events.peace_talks.unwrap().faction;
    assert!(peace_talks::send(&mut camp, ColonistId(9999), 1).is_err());
    assert!(camp.trade.events.peace_talks.is_some());
    peace_talks::send(&mut camp, id, 1).unwrap();
    assert!(camp.trade.events.peace_talks.is_none());
    assert!(camp.colonist_away_on_caravan(0));
    assert_eq!(camp.caravans[0].purpose, Purpose::PeaceTalks { faction });
    assert!(!peace_talks::can_invite(&camp));
}

#[test]
fn the_result_changes_goodwill() {
    let mut camp = camp();
    camp.colonists[0].set_skill(Work::Warden, 10);
    assert!(peace_talks::invite(&mut camp, 0, 3));
    let faction = camp.trade.events.peace_talks.unwrap().faction;
    let before = camp.factions.get(faction).unwrap().goodwill;
    let seed = (0..1000)
        .find(|&s| {
            Outcome::of(10, (crate::core::recreation::roll(s) % 100) as u32) == Outcome::Triumph
        })
        .unwrap();
    assert_eq!(
        peace_talks::conclude(&mut camp, 0, faction, seed, 0),
        Outcome::Triumph
    );
    assert!(camp.factions.get(faction).unwrap().goodwill > before);
}

#[test]
fn an_open_invitation_survives_a_save_and_old_saves_load() {
    let state = EventState {
        peace_talks: Some(Invitation {
            faction: 2,
            until: 50,
        }),
        ..EventState::default()
    };
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(loaded.peace_talks, state.peace_talks);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.peace_talks.is_none());
}
