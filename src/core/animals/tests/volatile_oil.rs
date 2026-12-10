//! `animals_tests::volatile_oil`.

use crate::core::animals::{Settings, volatile_oil};

#[test]
fn fuel_and_blast_boundaries() {
    let rules = Settings::default();
    assert_eq!(volatile_oil::burn_ticks(), 3200);
    assert_eq!(volatile_oil::blast_radius(0, &rules), None);
    assert_eq!(volatile_oil::blast_radius(1, &rules), Some(1.1));
    assert!((volatile_oil::blast_radius(64, &rules).unwrap() - 3.45).abs() < 0.0001);
    assert_eq!(volatile_oil::blast_radius(65, &rules), None);
    assert_eq!(volatile_oil::blast_radius(1, &Settings { volatile_oil_explodes: false, ..rules }), None);
}

#[test]
fn ignition_consumes_each_entity_and_fires_only_once() {
    let mut fuses = volatile_oil::Fuses::default();
    let rules = Settings::default();
    let mut consumed = 0;
    assert!(fuses.consume_and_ignite(7, [1.0, 2.0, 3.0], 64, 100, &rules, || { consumed += 1; true }));
    assert!(!fuses.consume_and_ignite(7, [1.0, 2.0, 3.0], 64, 100, &rules, || { consumed += 1; true }));
    assert_eq!(consumed, 1);
    assert!(fuses.due(127).is_empty());
    assert_eq!(fuses.due(160).len(), 1);
    assert!(fuses.due(200).is_empty());
}
