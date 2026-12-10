use crate::core::camp::Camp;
use crate::core::corpses::Origin;
use crate::core::mobs::risen::{can_rise, risen_kind, restore, RisenPhase, RisenRecord};

#[test]
fn only_old_unheld_human_bodies_in_warm_places_rise() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let body = &mut camp.corpses[0];
    body.placed = true;
    assert!(!can_rise(body, 24_099, 10.0, 24));
    assert!(can_rise(body, 24_100, 10.0, 24));
    assert!(!can_rise(body, 24_100, 0.0, 24));
    body.human = false;
    assert!(!can_rise(body, 24_100, 10.0, 24));
    body.human = true;
    body.risen = true;
    assert!(!can_rise(body, 24_100, 10.0, 24));
    body.risen = false;
    body.held_by = Some(1);
    assert!(!can_rise(body, 24_100, 10.0, 24));
}

#[test]
fn risen_record_round_trips_the_original_body_and_gear_key() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let mut corpse = camp.corpses.remove(0);
    corpse.gear_key = 123;
    corpse.person = Some(42);
    let record = RisenRecord { camp_owner: 1, entity: 2, corpse, phase: RisenPhase::Active };
    let encoded = serde_json::to_string(&record).unwrap();
    let decoded: RisenRecord = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, record);
    let restored = restore(decoded.corpse, [2, 64, 0]);
    assert_eq!((restored.person, restored.gear_key), (Some(42), 123));
    assert!(restored.risen);
}

#[test]
fn recovery_and_death_are_exclusive_and_survive_reload() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let mut corpse = camp.corpses.remove(0);
    corpse.person = Some(42);
    corpse.gear_key = 123;
    let id = corpse.id;
    let mut record = RisenRecord { camp_owner: 1, entity: 2, corpse, phase: RisenPhase::Active };
    assert!(record.begin_recovery());
    assert!(!record.begin_death());
    let mut record: RisenRecord = serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
    assert_eq!(record.phase, RisenPhase::Recovering);
    assert!(!record.begin_recovery());
    let record = record.finish_death([2, 64, 0]).unwrap_err();
    let corpse = record.finish_recovery([2, 64, 0]).unwrap();
    assert_eq!((corpse.id, corpse.person, corpse.gear_key), (id, Some(42), 123));
    assert!(corpse.risen);

    let mut record = RisenRecord { camp_owner: 1, entity: 3, corpse, phase: RisenPhase::Active };
    assert!(record.begin_death());
    let record: RisenRecord = serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
    let corpse = record.finish_death([3, 64, 0]).unwrap();
    assert_eq!((corpse.id, corpse.person, corpse.gear_key), (id, Some(42), 0));
    assert!(corpse.gear.is_empty() && corpse.apparel.is_empty() && corpse.risen);
}

#[test]
fn legacy_record_defaults_to_active() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let record = RisenRecord { camp_owner: 1, entity: 2, corpse: camp.corpses.remove(0), phase: RisenPhase::Active };
    let mut value = serde_json::to_value(&record).unwrap();
    value.as_object_mut().unwrap().remove("phase");
    assert_eq!(serde_json::from_value::<RisenRecord>(value).unwrap(), record);
}

#[test]
fn kind_prioritizes_water_and_restoration_retains_identity_and_gear_key() {
    assert_eq!(risen_kind(true, true), "minecraft:drowned");
    assert_eq!(risen_kind(false, true), "minecraft:husk");
    assert_eq!(risen_kind(false, false), "minecraft:zombie");
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, Some(2), [1, 64, 0], 100);
    let mut body = camp.corpses.remove(0);
    body.person = Some(42);
    body.gear_key = 123;
    let body = restore(body, [3, 64, 0]);
    assert_eq!((body.name.as_str(), body.person, body.faction, body.gear_key), ("Ada", Some(42), Some(2), 123));
    assert!(body.risen);
    assert!(!can_rise(&body, 100_000, 20.0, 0));
}
