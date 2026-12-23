use super::*;
use crate::core::Work;
use crate::core::events::{Guest, Rescue, Role};

fn camp_with_wild() -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    let role = Role::Wild {
        skill: Work::Farm,
        level: 2,
        next_try: 0,
    };
    camp.trade.guests.push(Guest {
        uuid: 7,
        name: "Ash".into(),
        role,
        ..Guest::default()
    });
    camp
}

#[test]
fn a_mob_or_a_player_knocks_a_wild_person_down_and_fire_does_not() {
    for by in [Attacker::Player, Attacker::Mob] {
        assert_eq!(blow(false, by, 20.0, 14.0), Blow::KnocksDown);
        assert_eq!(blow(false, by, 20.0, 40.0), Blow::KnocksDown);
        assert_eq!(blow(false, by, 20.0, 4.0), Blow::Lands);
    }
    assert_eq!(blow(false, Attacker::Other, 20.0, 40.0), Blow::Lands);
}

#[test]
fn a_mob_cannot_finish_off_a_downed_wild_person_but_a_player_can() {
    assert_eq!(blow(true, Attacker::Mob, 6.0, 40.0), Blow::Shrugged);
    assert_eq!(blow(true, Attacker::Player, 6.0, 40.0), Blow::Lands);
    assert_eq!(blow(true, Attacker::Other, 6.0, 40.0), Blow::Lands);
}

#[test]
fn the_downed_wild_person_is_remembered_and_old_guests_are_not_wild() {
    let mut camp = camp_with_wild();
    assert!(camp.knock_down_wild(7));
    let guest = &camp.trade.guests[0];
    assert!(guest.wild);
    assert!(matches!(
        guest.role,
        Role::Survivor {
            rescue: Rescue::Down,
            ..
        }
    ));
    let mut old = serde_json::to_value(guest).unwrap();
    assert!(serde_json::from_value::<Guest>(old.clone()).unwrap().wild);
    old.as_object_mut().unwrap().remove("wild");
    assert!(!serde_json::from_value::<Guest>(old).unwrap().wild);
}
