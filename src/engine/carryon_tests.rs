use super::*;
use crate::core::camp::Camp;
use crate::core::part_spoil::HeldPart;
use crate::engine::state::{Cargo, State};

const UUID: u128 = 0xCA11;

fn state() -> State {
    let mut camp = Camp::new(7, "Ashford", [0, 64, 0]);
    camp.recruit(UUID, "C0", 0).unwrap();
    camp.colonists[0].hand = Some(HeldPart { item: "foundry_settlements:arm".into(), hp: 1.0, rot: 0.0, stamp: 0 });
    let mut state = State::default();
    state.camps = vec![Camp::new(8, "Brook", [200, 64, 200]), camp];
    state.cargo.insert(UUID, Cargo::default());
    state
}

#[test]
fn a_permitted_pickup_is_allowed_and_each_refusal_has_its_own_message() {
    assert!(matches!(decide(MayCarry::Yes), Pickup::Allow));
    let keys: std::collections::HashSet<_> = [MayCarry::NotYours, MayCarry::NotDowned, MayCarry::NotCarryable]
        .map(|v| match decide(v) {
            Pickup::Refuse(Some(line)) => line.key,
            _ => panic!("a refusal with a message"),
        })
        .into_iter()
        .collect();
    assert_eq!(keys.len(), 3);
}

#[test]
fn a_changed_switch_applies_at_the_next_click_without_a_restart() {
    use crate::engine::state::with_state;
    const WHO: u128 = 0x11FE;
    let id = with_state(|s| {
        let mut camp = Camp::new(7, "Live", [0, 64, 0]);
        let id = camp.recruit(WHO, "C0", 0).unwrap();
        camp.rt.downed.push(id);
        camp.colonists[0].body.blood = 0.15;
        s.camps.push(camp);
        id
    });
    assert!(matches!(ask(7, WHO, false), Pickup::Allow));
    with_state(|s| s.rules.set("carry.downed", "off").map(|_| ())).unwrap();
    assert!(matches!(ask(7, WHO, false), Pickup::Refuse(Some(_))));
    with_state(|s| s.rules.set("carry.downed", "on").map(|_| ())).unwrap();
    assert!(matches!(ask(7, WHO, false), Pickup::Allow));
    with_state(|s| s.camps.retain(|c| c.by_uuid(WHO) != Some(id)));
}

#[test]
fn a_pickup_reaches_only_the_colonists_camp() {
    let mut s = state();
    picked_up(&mut s, 999);
    assert!(!s.dirty, "a stranger changes nothing");
    s.camps[1].colonists[0].asleep = true;
    picked_up(&mut s, UUID);
    assert!(s.dirty);
    assert!(!s.camps[1].colonists[0].asleep);
}

#[test]
fn a_set_down_colonist_keeps_its_cargo_and_waits_for_its_entity() {
    let mut s = state();
    let id = s.camps[1].colonists[0].id;
    assert!(released(&mut s, UUID, SetDown::Bed([1, 64, 1]), [1.5, 64.0, 1.5], 5).is_none());
    assert_eq!(s.camps[1].rt.set_down, vec![(id, SetDown::Bed([1, 64, 1]))]);
    assert!(s.cargo.contains_key(&UUID));
    assert!(s.dirty);
}

#[test]
fn a_thrown_away_colonist_spills_what_it_held() {
    let mut s = state();
    let spill = released(&mut s, UUID, SetDown::Discarded, [1.5, 64.0, 1.5], 5).expect("spills");
    assert_eq!(spill.part.map(|p| p.item), Some("foundry_settlements:arm".into()));
    assert!(!s.cargo.contains_key(&UUID));
    assert!(s.camps[1].colonists.is_empty());
}

#[test]
fn releasing_a_stranger_touches_nothing() {
    let mut s = state();
    assert!(released(&mut s, 999, SetDown::Discarded, [0.0; 3], 5).is_none());
    assert!(!s.dirty);
    assert!(s.cargo.contains_key(&UUID));
}

#[test]
fn a_corpse_the_camps_cannot_follow_is_refused() {
    assert!(matches!(ask_corpse(7, "minecraft:the_nether", [0, 64, 0], true), Pickup::Refuse(Some(_))));
    assert!(matches!(ask_corpse(7, crate::engine::DIMENSION, [31_000, 64, 31_000], true), Pickup::Refuse(Some(_))));
}

#[test]
fn a_release_without_a_held_body_changes_nothing() {
    let mut s = state();
    assert!(!corpse_released(&mut s, 7, SetDown::Elsewhere, [0, 64, 0]));
    corpse_picked_up(&mut s, 7, [0, 64, 0]);
    assert!(!s.dirty);
}

#[test]
fn dying_entities_are_refused_for_carryon_pickup() {
    assert!(is_dying_state(Some(false), Some(10.0), 0));
    assert!(is_dying_state(Some(true), Some(0.0), 0));
    assert!(is_dying_state(Some(true), Some(-1.0), 0));
    assert!(is_dying_state(Some(true), Some(1.0), 1));
    assert!(!is_dying_state(Some(true), Some(1.0), 0));
    assert!(!is_dying_state(None, None, 0));
}

fn off(key: &str) -> CarryRules {
    let mut r = CarryRules::default();
    match key {
        "carry.animals_downed" => r.animals_downed = false,
        "carry.animal_corpses" => r.animal_corpses = false,
        "carry.animals_tamed" => r.animals_tamed = false,
        _ => panic!("unknown animal switch {key}"),
    }
    r
}

#[test]
fn mob_pickup_allows_only_a_downed_corpse_or_tamed_animal() {
    use crate::core::carried::Animal;
    let on = CarryRules::default();
    for a in [
        Animal { downed: true, ..Animal::default() },
        Animal { corpse: true, ..Animal::default() },
        Animal { tamed: true, ..Animal::default() },
    ] {
        assert!(matches!(mob_pickup(false, &on, a), Pickup::Allow));
    }
    match mob_pickup(false, &on, Animal::default()) {
        Pickup::Refuse(Some(line)) => assert_eq!(line.key, "message.foundry_settlements.carry_not_downed_mob"),
        _ => panic!("a healthy animal is refused"),
    }
}

#[test]
fn each_animal_switch_refuses_its_own_state() {
    use crate::core::carried::Animal;
    let cases = [
        (Animal { downed: true, ..Animal::default() }, "carry.animals_downed"),
        (Animal { corpse: true, ..Animal::default() }, "carry.animal_corpses"),
        (Animal { tamed: true, ..Animal::default() }, "carry.animals_tamed"),
    ];
    for (a, key) in cases {
        let Pickup::Refuse(Some(line)) = mob_pickup(false, &off(key), a) else { panic!("{key} off refuses") };
        assert_eq!(line.key, "message.foundry_settlements.carry_off", "{key}");
    }
}

#[test]
fn any_mob_switch_lets_carry_on_own_every_mob() {
    use crate::core::carried::Animal;
    let mut rules = CarryRules::default();
    rules.any_mob = true;
    assert!(matches!(mob_pickup(true, &rules, Animal::default()), Pickup::CarryOn));
    assert!(matches!(mob_pickup(true, &rules, Animal { downed: true, ..Animal::default() }), Pickup::Allow));
    assert!(matches!(mob_pickup(false, &CarryRules::default(), Animal::default()), Pickup::Refuse(Some(_))));
}

#[test]
fn animal_pickup_respects_ownership_and_animal_switch() {
    use crate::core::carried::Animal;
    let rules = CarryRules::default();
    let tamed = Animal { tamed: true, downed: true, ..Animal::default() };
    assert!(matches!(animal_pickup(false, &rules, tamed, false, false), Pickup::CarryOn));
    let Pickup::Refuse(Some(line)) = animal_pickup(true, &rules, tamed, false, false) else { panic!("another owner's animal is refused") };
    assert_eq!(line.key, "message.foundry_settlements.animal_not_yours");
    assert!(matches!(animal_pickup(true, &rules, tamed, true, false), Pickup::Allow));
    assert!(matches!(animal_pickup(true, &rules, tamed, false, true), Pickup::Allow));
    let Pickup::Refuse(Some(line)) = animal_pickup(true, &rules, Animal::default(), false, false) else { panic!("wild animal is refused") };
    assert_eq!(line.key, "message.foundry_settlements.animal_no_carry");
    assert!(matches!(animal_pickup(true, &rules, Animal { downed: true, ..Animal::default() }, false, false), Pickup::Allow));
}

#[test]
fn animal_ownership_uses_colony_permissions_and_player_identity() {
    use crate::core::animals::Owner;
    let mut camp = Camp::new(7, "Owners", [0, 64, 0]);
    camp.colony_id = 42;
    assert!(may_manage_animal(&[camp], Some(Owner::Colony(42)), 7, false));
    assert!(!may_manage_animal(&[], Some(Owner::Colony(42)), 7, false));
    assert!(may_manage_animal(&[], Some(Owner::Player(7)), 7, false));
    assert!(!may_manage_animal(&[], Some(Owner::Player(8)), 7, false));
    assert!(may_manage_animal(&[], None, 7, true));
}
