//! `mobs_tests::predator`.
use crate::core::animals::allegiance::Relations;
use crate::core::animals::data::AnimalDef;
use crate::core::animals::{AnimalData, Owner};
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::claims::Claim;
use crate::core::mobs::predator::*;
use crate::core::permissions::Rank;

fn def(json: &str) -> AnimalDef {
    serde_json::from_str(json).unwrap()
}

fn wolf() -> AnimalDef {
    def(r#"{"predator":{"max_prey_size":1.4}}"#)
}

fn colony() -> Camp {
    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    camp.colony_id = 7;
    camp.hall = Some([0, 64, 0]);
    camp
}

fn animal(size: f32, tamed: bool, penned: bool) -> Prey {
    Prey::Animal { size, tamed, penned }
}

#[test]
fn prey_is_limited_by_size_and_never_taken_by_a_non_predator() {
    let table = Relations::default();
    assert!(may_take(&wolf(), None, animal(1.4, false, false), &table));
    assert!(!may_take(&wolf(), None, animal(1.5, false, false), &table));
    assert!(!may_take(&def("{}"), None, animal(0.5, false, false), &table));
    assert!(!may_take(&def("{}"), None, Prey::Colonist { colony: 7 }, &table));
}

#[test]
fn tamed_animals_are_prey_only_as_penned_colony_stock_of_a_wild_hunter() {
    let table = Relations::default();
    assert!(!may_take(&wolf(), None, animal(1.0, true, false), &table));
    assert!(may_take(&wolf(), None, animal(1.0, true, true), &table));
    assert!(!may_take(&wolf(), Some(Owner::Colony(7)), animal(1.0, true, true), &table));
    assert!(!may_take(&wolf(), Some(Owner::Player(3)), animal(1.0, true, false), &table));
}

#[test]
fn a_tamed_hunter_never_takes_an_allied_colonist() {
    let mut camp = colony();
    camp.owner = 5;
    camp.permissions.set_rank(6, Rank::Friend);
    let table = Relations::build(&[camp]);
    let downed = Prey::Colonist { colony: 7 };
    assert!(may_take(&wolf(), None, downed, &table));
    for ally in [Owner::Colony(7), Owner::Player(5), Owner::Player(6)] {
        assert!(!may_take(&wolf(), Some(ally), downed, &table), "{ally:?}");
    }
    assert!(may_take(&wolf(), Some(Owner::Player(99)), downed, &table));
}

#[test]
fn pens_need_the_owning_colony_a_pasture_and_a_penned_kind() {
    let mut camp = colony();
    camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [0, 60, 0], max: [8, 70, 8], ..Default::default() });
    let sheep = def(r#"{"pen":true}"#);
    let own = Some(Owner::Colony(7));
    assert!(penned(&camp, own, &sheep, [4, 64, 4]));
    assert!(!penned(&camp, own, &sheep, [20, 64, 4]));
    assert!(!penned(&camp, Some(Owner::Colony(8)), &sheep, [4, 64, 4]));
    assert!(!penned(&camp, Some(Owner::Player(7)), &sheep, [4, 64, 4]));
    assert!(!penned(&camp, own, &def("{}"), [4, 64, 4]));
}

#[test]
fn hunting_picks_the_nearest_prey_in_reach_and_only_lone_colonists() {
    let points = [[30.0, 0.0, 0.0], [10.0, 0.0, 0.0], [5.0, 0.0, 0.0]];
    assert_eq!(nearest([0.0; 3], HUNT_REACH, points), Some(2));
    assert_eq!(nearest([0.0; 3], HUNT_REACH, [points[0]]), None);
    assert!(alone([0.0; 3], [[17.0, 0.0, 0.0]]));
    assert!(!alone([0.0; 3], [[16.0, 0.0, 0.0]]));
    assert!(alone([0.0; 3], []));
}

#[test]
fn the_daily_roll_is_a_quarter() {
    let hits = (0..4000u64).filter(|&day| hunt_roll(9, day)).count();
    assert!((800..1200).contains(&hits), "{hits}");
}

#[test]
fn theft_caps_are_one_per_fox_and_three_per_colony_a_night() {
    assert!(may_steal(0, 2));
    assert!(!may_steal(1, 0));
    assert!(!may_steal(0, 3));
    let mut thefts = FoxThefts::default();
    for _ in 0..3 {
        thefts.record(4);
    }
    assert_eq!((thefts.tonight(4), thefts.tonight(5)), (3, 0));
    thefts.record(5);
    assert_eq!(thefts.tonight(5), 1);
}

#[test]
fn foxes_take_one_food_from_own_stockpiles_in_the_claim_only() {
    let camp = colony();
    let far = [(camp.claim_radius + 1) * 16, 64, 0];
    assert_eq!(own_stockpiles(&[[2, 64, 2], far], &Claim::of(&camp)), vec![[2, 64, 2]]);
    assert_eq!(fox_amount("minecraft:bread", false, true), 1);
    assert_eq!(fox_amount("minecraft:cobblestone", false, false), 0);
    assert_eq!(fox_amount("foundry_settlements:part_heart", false, true), 0);
}

#[test]
fn switches_peaceful_day_and_mob_griefing_stop_theft() {
    assert!(robbing_allowed(true, false, true, true));
    for (on, peaceful, night, griefing) in [(false, false, true, true), (true, true, true, true), (true, false, false, true), (true, false, true, false)] {
        assert!(!robbing_allowed(on, peaceful, night, griefing));
    }
}

#[test]
fn peaceful_taming_and_knock_out_make_a_fox_let_go() {
    assert!(!lets_go(false, false, false));
    assert!(lets_go(true, false, false) && lets_go(false, true, false) && lets_go(false, false, true));
}

#[test]
fn old_saves_load_and_new_fields_round_trip() {
    let old: AnimalData = serde_json::from_str("{}").unwrap();
    assert_eq!(old.hunt_day, 0);
    let mut camp = colony();
    let saved = serde_json::to_value(&camp).unwrap();
    assert!(saved.get("fox_thefts").is_none());
    assert_eq!(serde_json::from_value::<Camp>(saved).unwrap().fox_thefts, FoxThefts::default());
    camp.fox_thefts.record(3);
    let back: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    assert_eq!(back.fox_thefts.tonight(3), 1);
}

#[test]
fn a_penned_victim_names_the_hunter() {
    assert_eq!(warning("minecraft:wolf").to_english(), "A Wolf is hunting your animals!");
    assert_eq!(warning("minecraft:polar_bear").to_english(), "A Polar Bear is hunting your animals!");
}
