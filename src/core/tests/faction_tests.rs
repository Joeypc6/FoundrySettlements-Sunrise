//! B-2: factions, status hysteresis, drift and the goodwill table.

use super::*;

fn book() -> FactionBook {
    FactionBook::new(7)
}

fn gw(b: &FactionBook, id: u8) -> f32 {
    b.get(id).unwrap().goodwill
}

#[test]
fn seed_is_deterministic_and_has_every_faction() {
    let a = FactionBook::new(42);
    let b = FactionBook::new(42);
    assert_eq!(a, b);
    assert_eq!(a.list.len(), 12);
    let kinds: Vec<_> = a.list.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, FactionKind::ALL);
    let g: Vec<f32> = a.list.iter().map(|f| f.goodwill).collect();
    assert_eq!(g, [0.0, 0.0, -85.0, -100.0, 0.0, -85.0, -100.0, -100.0, -100.0, -20.0, -100.0, -100.0]);
    assert_eq!(a.list[0].status, Status::Neutral);
    assert_eq!(a.list[2].status, Status::Hostile);
    assert_eq!(a.list[3].status, Status::Hostile);
    // Another seed gives another set of names somewhere.
    assert!((0..16).any(|s| FactionBook::new(s).list.iter().zip(&a.list).any(|(x, y)| x.name != y.name)));
}

#[test]
fn a_faction_is_found_by_the_word_a_command_can_hold() {
    let mut b = book();
    b.list[0].name = "Willow Song Tribe".into();
    b.list[1].name = "Tinkers' League".into();
    for (word, id) in [("Willow_Song_Tribe", 0), ("willow song tribe", 0), ("Tinkers_League", 1), ("Tinkers' League", 1), ("1", 1)] {
        assert_eq!(b.find(word).map(|f| f.id), Some(id), "{word}");
    }
    assert!(b.find("Willow").is_none());
}

#[test]
fn status_hysteresis() {
    let mut b = book();
    let st = |b: &mut FactionBook, v: f32| b.set(0, v).unwrap();
    assert_eq!(st(&mut b, -80.0), Status::Hostile);
    assert_eq!(st(&mut b, -30.0), Status::Hostile);
    assert_eq!(st(&mut b, 0.0), Status::Neutral);
    assert_eq!(st(&mut b, 75.0), Status::Ally);
    assert_eq!(st(&mut b, 40.0), Status::Ally);
    assert_eq!(st(&mut b, 0.0), Status::Neutral);
    assert_eq!(st(&mut b, -75.0), Status::Hostile);
}

#[test]
fn drift() {
    let mut b = book();
    // Beliefs change the upward rate; diplomacy_tests covers them.
    b.list.iter_mut().for_each(|f| f.beliefs.clear());
    b.set(0, 60.0);
    b.set(1, -60.0);
    b.set(2, -95.0);
    b.daily(5 * DAY);
    b.daily(6 * DAY);
    assert!((gw(&b, 0) - 59.6).abs() < 1e-4);
    assert!((gw(&b, 1) + 59.8).abs() < 1e-4);
    assert_eq!(gw(&b, 2), -95.0);
    assert_eq!(gw(&b, 3), -100.0);
    // Several days at once, and it stops at the natural edge.
    b.set(0, 51.0);
    b.daily(16 * DAY);
    assert_eq!(gw(&b, 0), 50.0);
    // Drift does not run twice for the same day.
    b.set(0, 60.0);
    b.daily(16 * DAY);
    assert_eq!(gw(&b, 0), 60.0);
    // A rough union that was improved falls back toward its range.
    b.set(2, 0.0);
    b.daily(17 * DAY);
    assert!((gw(&b, 2) + 0.4).abs() < 1e-4);
}

#[test]
fn release_table() {
    let mut b = book();
    b.set(0, 60.0);
    assert_eq!(b.release(0, 0), 12.0);
    assert_eq!(gw(&b, 0), 72.0);
    assert_eq!(b.release(2, 0), 15.0);
    assert_eq!(gw(&b, 2), -70.0);
    assert_eq!(b.get(2).unwrap().status, Status::Hostile);
    assert_eq!(b.release(3, 0), 0.0);
    assert_eq!(gw(&b, 3), -100.0);
}

#[test]
fn gift_curve() {
    let mut b = book();
    b.list.iter_mut().for_each(|f| f.beliefs.clear());
    b.set(0, -10.0);
    assert!((b.gift_silver(0, 40.0, 0) - 1.25).abs() < 1e-5);
    b.set(0, 75.0);
    assert!((b.gift_silver(0, 160.0, 0) - 1.0).abs() < 1e-5);
    // Monotone taper between: the same silver buys fewer points as goodwill rises.
    let mut last = f32::MAX;
    for g in (0..=75).step_by(5) {
        let per = gift_silver_per_point(g as f32);
        assert!(per >= 40.0 && per <= 160.0);
        let pts = 160.0 / per;
        assert!(pts <= last + 1e-5);
        last = pts;
    }
    // Silver ratio: 40 silver below zero = +1 (+25% toward natural), 160 at 75+.
    b.set(1, -20.0);
    assert!((b.gift(1, 40, 0) - 1.25).abs() < 1e-5);
    b.set(1, 80.0);
    assert!((b.gift(1, 160, 0) - 1.0).abs() < 1e-5);
    assert_eq!(b.gift(3, 1_000, 0), 0.0);
}

#[test]
fn trade_adds_per_500_silver() {
    let mut b = book();
    b.list.iter_mut().for_each(|f| f.beliefs.clear());
    assert_eq!(b.add_trade(0, 499, 0), 0.0);
    assert_eq!(b.get(0).unwrap().trade_rest, 499);
    assert_eq!(gw(&b, 0), 0.0);
    assert_eq!(b.add_trade(0, 1, 0), 1.0);
    assert_eq!(gw(&b, 0), 1.0);
    assert_eq!(b.get(0).unwrap().trade_rest, 0);
    assert_eq!(b.add_trade(3, 5_000, 0), 0.0);
}

#[test]
fn visit_chance_table() {
    let want = [0.0, 0.6, 0.7333, 0.8667, 1.0];
    for (n, w) in want.iter().enumerate() {
        assert!((visit_chance(n) - w).abs() < 1e-3, "{n}");
    }
    let b = book();
    assert_eq!(b.non_hostile(), 3);
    assert_eq!(b.hostile_ids(), vec![2, 3, 5, 6, 7, 8, 10, 11]);
}

#[test]
fn call_cooldown() {
    let mut b = book();
    assert!(b.call(0, 10 * DAY));
    assert_eq!(gw(&b, 0), -15.0);
    assert!(!b.call(0, 12 * DAY));
    assert_eq!(gw(&b, 0), -15.0);
    assert!(b.call(0, 14 * DAY));
    assert_eq!(gw(&b, 0), -30.0);
    assert!(!b.can_call(3, 0));
    assert!(!b.call(3, 0));
    // Another faction is not held by the first one's cooldown.
    assert!(b.call(1, 12 * DAY));
}

#[test]
fn arrest_sets_hostile() {
    let mut b = book();
    b.set(0, 10.0);
    b.arrest(0, 0);
    assert_eq!(gw(&b, 0), -76.0);
    assert_eq!(b.get(0).unwrap().status, Status::Hostile);
    b.set(1, -90.0);
    b.arrest(1, 0);
    assert_eq!(gw(&b, 1), -90.0);
}

#[test]
fn legacy_migration() {
    for (old, want) in [(50, 0.0), (100, 50.0), (0, -50.0), (-10, -50.0), (500, 50.0)] {
        let b = FactionBook::from_legacy(old);
        assert_eq!(gw(&b, 0), want, "{old}");
        assert_eq!(gw(&b, 1), want, "{old}");
        assert_eq!(gw(&b, 2), -85.0);
    }
    let mut e = FactionBook::default();
    e.ensure(9, 100);
    assert_eq!(e.list.len(), 12);
    assert_eq!(gw(&e, 0), 50.0);
    // A filled book is left alone.
    e.set(0, 5.0);
    e.ensure(10, 0);
    assert_eq!(gw(&e, 0), 5.0);
}

#[test]
fn save_round_trip_and_empty_default() {
    let mut b = book();
    b.change_goodwill(0, 33.5, Why::Gift, 0);
    b.call(1, DAY);
    b.add_trade(0, 120, DAY);
    b.daily(3 * DAY);
    let json = serde_json::to_string(&b).unwrap();
    let back: FactionBook = serde_json::from_str(&json).unwrap();
    assert_eq!(back, b);
    let empty: FactionBook = serde_json::from_str("{}").unwrap_or_default();
    assert!(empty.list.is_empty());
}

#[test]
fn table_values_and_trader_kinds() {
    assert_eq!(damage_delta(true, 4.0), -6.0);
    assert_eq!(damage_delta(false, 4.0), -8.0);
    assert_eq!(STRIP_DOWNED, -40.0);
    assert_eq!(TAKE_ORGANS, -20.0);
    assert_eq!(KILL_ALLIED_VISITOR, -5.0);
    assert_eq!(RESCUED_RETURNED, 16.0);
    assert_eq!(REQUEST_FULFILLED, 12.0);
    assert!(FactionKind::Pirates.trader_kinds().is_empty());
    assert_eq!(FactionKind::RoughUnion.trader_kinds(), &[Kind::Combat]);
    // Locked pirates never move.
    let mut b = book();
    assert_eq!(b.change_goodwill(3, 50.0, Why::Gift, 0).after, Status::Hostile);
    assert_eq!(gw(&b, 3), -100.0);
}
