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
    assert!(fuses.reserve(7, 64, &rules));
    assert!(!fuses.reserve(7, 64, &rules));
    assert!(fuses.finish(7, [1.0, 2.0, 3.0], 64, 100, &rules, true));
    assert!(!fuses.finish(7, [1.0, 2.0, 3.0], 64, 100, &rules, true));
    assert!(!fuses.reserve(7, 64, &rules));
    assert!(fuses.reserve(8, 1, &rules));
    assert!(!fuses.finish(8, [0.0; 3], 1, 100, &rules, false));
    assert!(fuses.reserve(8, 1, &rules));
    assert!(!fuses.finish(8, [0.0; 3], 1, 100, &rules, false));
    assert!(fuses.due(127).is_empty());
    assert_eq!(fuses.due(160).len(), 1);
    assert!(fuses.due(200).is_empty());
}

#[test]
fn classification_is_bounded_and_only_oil_is_retained() {
    let mut items = volatile_oil::OilItems::default();
    for id in 0..100 { items.joined(id); }
    items.joined(2);
    let first = items.classify_batch(16);
    assert_eq!(first.len(), 16);
    for id in first { items.classified(id, id == 2); }
    assert_eq!(items.tracked(), vec![2]);
    items.left(2);
    items.left(20);
    let remaining = items.classify_batch(100);
    assert_eq!(remaining.len(), 83);
    assert!(!remaining.contains(&20));
    assert!(items.tracked().is_empty());
}
