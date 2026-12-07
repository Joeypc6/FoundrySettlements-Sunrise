//! TS2-deterioration: rates, multipliers, lifetimes (pure).

use super::*;
use crate::core::perish::Lot;

const OPEN: Site = Site { roofed: false, shelf: false, raining: false };
const RAIN: Site = Site { roofed: false, shelf: false, raining: true };
const DAYS: u64 = 24_000;

fn lot(n: u32, q: Option<u8>) -> Lot {
    Lot { n, rot: 0.0, bad: 0, hp: 1.0, q, born: 0 }
}

/// Days until the first lot dies (in 1/10 day steps).
fn lifetime(item: &str, s: Site, q: Option<u8>) -> f32 {
    let mut lots = vec![lot(1, q)];
    let mut t = 0u64;
    loop {
        let gone = advance(&mut lots, item, s, DAYS / 10);
        t += DAYS / 10;
        if !gone.is_empty() || t > 1000 * DAYS {
            return t as f32 / DAYS as f32;
        }
    }
}

#[test]
fn base_rates() {
    for (item, r) in [("bread", 10.0), ("beef", 6.0), ("cod", 3.0), ("egg", 2.0), ("oak_planks", 0.5), ("white_wool", 3.4), ("book", 5.0), ("iron_ingot", 0.0), ("stone", 0.0), ("glass", 0.0)] {
        assert_eq!(base_rate(&format!("minecraft:{item}")), r, "{item}");
    }
    assert_eq!(base_rate("foundry_settlements:ice_box"), 0.0);
}

#[test]
fn quality_multipliers() {
    let got: Vec<f32> = (0..7).map(|i| quality_mult(Some(i))).collect();
    assert_eq!(got, vec![2.0, 1.5, 1.0, 0.8, 0.6, 0.3, 0.1]);
    assert_eq!(quality_mult(None), 1.0);
}

#[test]
fn multiplier_cases() {
    assert_eq!(multiplier(Site { roofed: true, ..OPEN }), 0.0);
    assert_eq!(multiplier(Site { shelf: true, ..OPEN }), 0.0);
    assert_eq!(multiplier(OPEN), 1.0);
    assert_eq!(multiplier(RAIN), 5.0);
    assert_eq!(multiplier(Site { roofed: true, raining: true, shelf: false }), 0.0);
}

#[test]
fn lifetimes() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.2;
    assert!(near(lifetime("minecraft:bread", OPEN, None), 10.0));
    assert!(near(lifetime("minecraft:bread", RAIN, None), 2.0));
    assert!(near(lifetime("minecraft:white_wool", OPEN, None), 29.4));
    assert!(near(lifetime("minecraft:oak_planks", OPEN, None), 200.0));
    let normal = lifetime("minecraft:white_wool", OPEN, None);
    let master = lifetime("minecraft:white_wool", OPEN, Some(5));
    assert!((master / normal - 10.0 / 3.0).abs() < 0.15, "normal 10 : masterwork 3 -> the masterwork lasts 10/3 as long: {}", master / normal);
}

#[test]
fn lot_destroyed_whole() {
    let mut lots = vec![Lot { hp: 0.01, ..lot(32, None) }, lot(5, None)];
    let gone = advance(&mut lots, "minecraft:bread", OPEN, DAYS);
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].n, 32);
    assert_eq!(lots.len(), 1);
    assert_eq!(lots[0].n, 5);
    assert!(lots[0].hp < 1.0 && lots[0].hp > 0.8, "the neighbour only wore: {}", lots[0].hp);
}

#[test]
fn roof_scan_cases() {
    assert!(!roof_scan(|_| false));
    assert!(roof_scan(|dy| dy == 1));
    assert!(roof_scan(|dy| dy == 24));
    assert!(!roof_scan(|dy| dy == 25));
}

#[test]
fn merge_key_includes_hp() {
    let a = lot(3, None);
    let b = Lot { hp: 0.9, ..lot(3, None) };
    assert!(!a.mergeable(&b));
    assert!(a.mergeable(&Lot { hp: 0.99, ..lot(1, None) }));
}

#[test]
fn shelves() {
    assert!(is_shelf("minecraft:bookshelf") && is_shelf("minecraft:chiseled_bookshelf") && is_shelf("minecraft:oak_shelf"));
    assert!(!is_shelf("minecraft:chest") && !is_shelf("minecraft:barrel"));
}
