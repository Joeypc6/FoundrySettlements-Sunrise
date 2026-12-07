//! BP2 part items: the component, aging, tooltip lines and body items.

use crate::core::body::*;
use crate::core::part_items::{self, BodyData, PartData};
use crate::core::surgery::{self, Refusal, Setting};

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn item_component_roundtrip() {
    let mut item = PartItem::natural(Kind::Kidney, 0.62).unwrap();
    item.age_days = 1.75;
    let data = part_items::part_component(&item);
    assert_eq!(data, PartData { hp: 0.62, age: 1.75, stamp: 0 });
    assert_eq!(part_items::part_from_component(&item.item, Some(data)), item);
    // Through JSON, as a saved stack's component is.
    let json = serde_json::to_string(&data).unwrap();
    let back: PartData = serde_json::from_str(&json).unwrap();
    assert_eq!(back, data);
    // Out-of-range numbers clamp.
    let wild = part_items::part_from_component("foundry_settlements:part_eye", Some(PartData { hp: 4.0, age: -3.0, stamp: 0 }));
    assert!(near(wild.hp, 1.0) && near(wild.age_days, 0.0));
}

#[test]
fn missing_component_is_fresh_hp1() {
    let item = part_items::part_from_component("foundry_settlements:part_liver", None);
    assert!(near(item.hp, 1.0) && near(item.age_days, 0.0));
    assert_eq!(item.condition(), Condition::Fresh);
    assert_eq!(PartData::default(), PartData { hp: 1.0, age: 0.0, stamp: 0 });
}

#[test]
fn aging_rates_open_container_cold() {
    let id = "foundry_settlements:part_heart";
    // Open air: a day is a day; a chest half; the cold nothing.
    let open = part_items::aged(id, None, 1.0, Storage::Open).unwrap();
    assert!(near(open.age, 1.0));
    let chest = part_items::aged(id, Some(PartData { hp: 0.8, age: 1.0, stamp: 0 }), 1.0, Storage::Container).unwrap();
    assert!(near(chest.age, 1.5) && near(chest.hp, 0.8));
    assert_eq!(part_items::aged(id, None, 3.0, Storage::Cold), None);
    // A prosthetic never ages.
    assert_eq!(part_items::aged("foundry_settlements:bionic_arm", None, 9.0, Storage::Open), None);
    // Four days in the open and it is rotten.
    let rotten = part_items::part_from_component(id, part_items::aged(id, None, 4.0, Storage::Open));
    assert_eq!(rotten.condition(), Condition::Rotten);
    // A game hour is 1/24 day.
    let hour = part_items::aged(id, None, 1.0 / 24.0, Storage::Open).unwrap();
    assert!(near(hour.age, 1.0 / 24.0));
}

#[test]
fn rotten_install_refused() {
    let id = "foundry_settlements:part_eye";
    let rotten = part_items::part_from_component(id, Some(PartData { hp: 1.0, age: 4.0, stamp: 0 }));
    let mut b = Body::new();
    let eye = b.find(Kind::Eye, Side::Left).unwrap();
    b.hurt(eye, 100.0, Damage::Cut);
    assert_eq!(surgery::install(&mut b, &mut Rng::new(1), eye, &rotten, &Setting::good(10)).unwrap_err(), Refusal::Rotten);
    let stale = part_items::part_from_component(id, Some(PartData { hp: 1.0, age: 3.0, stamp: 0 }));
    assert_eq!(stale.condition(), Condition::Stale);
    assert!(surgery::install(&mut b, &mut Rng::new(1), eye, &stale, &Setting::good(10)).is_ok());
}

#[test]
fn tooltip_lines_condition_health_age() {
    let lines = part_items::tooltip_lines("foundry_settlements:part_kidney", Some(PartData { hp: 0.8, age: 2.5, stamp: 0 }));
    let text: Vec<String> = lines.iter().map(|(l, _)| l.to_english().replace("%%", "%")).collect();
    assert_eq!(text, vec!["Condition: Stale", "Health: 80%", "Age: 2.5 days"]);
    assert_eq!(lines[0].1, "#ffff55");
    let fresh = part_items::tooltip_lines("foundry_settlements:part_kidney", None);
    assert_eq!(fresh[0].0.to_english(), "Condition: Fresh");
    assert_eq!(fresh[0].1, "#55ff55");
    let rotten = part_items::tooltip_lines("foundry_settlements:part_kidney", Some(PartData { hp: 1.0, age: 4.0, stamp: 0 }));
    assert_eq!(rotten[0].1, "#ff5555");
    // A prosthetic has health but neither condition nor age; other items nothing.
    let arm = part_items::tooltip_lines("foundry_settlements:bionic_arm", None);
    assert_eq!(arm.len(), 1);
    assert_eq!(arm[0].0.to_english().replace("%%", "%"), "Health: 100%");
    assert!(part_items::tooltip_lines("minecraft:stick", None).is_empty());
}

#[test]
fn corpse_age_from_died_day() {
    let data = BodyData { name: "Ann".into(), parts: vec![], died_day: 3.25 };
    assert!(near(part_items::body_age_days(&data, 5.0), 1.75));
    assert!(near(part_items::body_age_days(&data, 2.0), 0.0), "never negative");
    assert!(!part_items::body_rotten(&data, 7.0));
    assert!(part_items::body_rotten(&data, 7.25));
    assert!(near(surgery::corpse_age_days(1.0, 4.5), 3.5));
}

#[test]
fn body_item_rebuilds_the_body() {
    let mut b = Body::new();
    b.hurt(b.find(Kind::Lung, Side::Left).unwrap(), 6.0, Damage::Stab);
    b.hurt(b.find(Kind::Kidney, Side::Right).unwrap(), 100.0, Damage::Stab);
    let data = part_items::body_data(&b, "Ann", 2.0);
    assert_eq!(data.name, "Ann");
    let json = serde_json::to_string(&data).unwrap();
    let back: BodyData = serde_json::from_str(&json).unwrap();
    let rebuilt = part_items::body_from_data(&back);
    let lung = rebuilt.find(Kind::Lung, Side::Left).unwrap();
    assert!((rebuilt.eff_hp(lung) - 0.6).abs() < 0.01);
    assert!(rebuilt.is_missing(rebuilt.find(Kind::Kidney, Side::Right).unwrap()));
    assert!(!rebuilt.is_missing(rebuilt.find(Kind::Kidney, Side::Left).unwrap()));
    // A corpse patient works on the rebuilt body.
    let k = rebuilt.find(Kind::Kidney, Side::Left).unwrap();
    let r = surgery::remove(&mut rebuilt.clone(), &mut Rng::new(1), k, &Setting::good(0), surgery::Patient::DeadColonist { age_days: 1.0 }).unwrap();
    assert!(r.success);
    assert!(near(r.item.unwrap().age_days, 1.0));
}
