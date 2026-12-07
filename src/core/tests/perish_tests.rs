//! TS2-rot-ledger: the rate curve, rot lives, the ledger operations (pure, no world).

use super::*;
use crate::core::body::{natural_part_items, Rng, PartItem};

const P: Pos = [1, 64, 1];
const Q: Pos = [5, 64, 5];
const BREAD: &str = "minecraft:bread";
const DAYS: u64 = 24_000;

fn counts(item: &str, n: u32) -> Counts {
    let mut c = Counts::new();
    c.insert(item.to_owned(), n);
    c
}

fn lot(n: u32, rot: f32) -> Lot {
    Lot { n, rot, bad: 0, hp: 1.0, q: None, born: 0 }
}

#[test]
fn rate_curve() {
    assert_eq!(rate(-5.0), 0.0);
    assert_eq!(rate(0.0), 0.0);
    assert_eq!(rate(5.0), 0.5);
    assert_eq!(rate(10.0), 1.0);
    assert_eq!(rate(30.0), 1.0);
}

#[test]
fn rot_days_table() {
    assert_eq!(rot_days(BREAD), Some(4.0));
    assert_eq!(rot_days("minecraft:beef"), Some(2.0));
    assert_eq!(rot_days("minecraft:cod"), Some(2.0));
    assert_eq!(rot_days("minecraft:egg"), Some(15.0));
    assert_eq!(rot_days("minecraft:potato"), Some(30.0));
    assert_eq!(rot_days("minecraft:wheat"), Some(40.0));
    assert_eq!(rot_days("minecraft:apple"), Some(14.0));
    assert_eq!(rot_days("minecraft:hay_block"), Some(60.0));
    assert_eq!(rot_days("minecraft:dried_kelp"), Some(70.0));
    assert_eq!(rot_days("minecraft:golden_apple"), None);
    assert_eq!(rot_days("minecraft:rotten_flesh"), None);
    assert_eq!(rot_days(natural_part_items()[0]), Some(PART_ROT_DAYS));
}

fn bread_box(rate_temp: f32, ticks: u64) -> (BoxLedger, Vec<Spoiled>) {
    let mut b = BoxLedger::new(P, 0);
    b.reconcile(&counts(BREAD, 10), 0);
    let site = Site { roofed: true, ..Site::default() };
    let (s, _) = b.advance(rate_temp, site, ticks);
    (b, s)
}

#[test]
fn advance_meal_at_20c() {
    let (b, s) = bread_box(20.0, 90_000);
    assert!(s.is_empty());
    assert!((b.lots[BREAD][0].rot - 0.9375).abs() < 1e-4);
    let (b, s) = bread_box(20.0, 96_000);
    assert_eq!(s, vec![Spoiled { item: BREAD.into(), n: 10 }]);
    assert!(b.lots.is_empty(), "spoiled food disappears");
}

#[test]
fn advance_half_speed_at_5c() {
    let (b, s) = bread_box(5.0, 96_000);
    assert!(s.is_empty());
    assert!((b.lots[BREAD][0].rot - 0.5).abs() < 1e-4);
    let (_, s) = bread_box(5.0, 192_000);
    assert_eq!(s.len(), 1);
}

#[test]
fn frozen_never_spoils() {
    let mut b = BoxLedger::new(P, 0);
    b.reconcile(&counts(BREAD, 4), 0);
    let site = Site { roofed: true, ..Site::default() };
    for _ in 0..1000 {
        b.advance(-4.0, site, DAYS);
    }
    assert_eq!(b.lots[BREAD][0].rot, 0.0);
}

#[test]
fn take_oldest_first_and_put_keeps_age() {
    let mut l = Ledger::default();
    l.at_mut(P, 0).lots.insert(BREAD.into(), vec![lot(2, 0.7), lot(5, 0.1)]);
    let got = l.take(P, BREAD, 3);
    assert_eq!(got.iter().map(|x| (x.n, x.rot)).collect::<Vec<_>>(), vec![(2, 0.7), (1, 0.1)]);
    l.put(Q, BREAD, got, 0);
    let there = &l.at(Q).unwrap().lots[BREAD];
    assert_eq!(there.iter().map(|x| (x.n, x.rot)).collect::<Vec<_>>(), vec![(2, 0.7), (1, 0.1)]);
    // Within 2 % they merge.
    l.put(Q, BREAD, vec![lot(3, 0.71)], 0);
    assert_eq!(l.at(Q).unwrap().lots[BREAD].len(), 2);
    assert_eq!(l.at(Q).unwrap().lots[BREAD].iter().map(|x| x.n).sum::<u32>(), 6);
    assert_eq!(l.at(P).unwrap().lots[BREAD].iter().map(|x| x.n).sum::<u32>(), 4, "the rest stayed");
}

#[test]
fn reconcile_surplus_and_deficit() {
    let mut b = BoxLedger::new(P, 0);
    b.lots.insert(BREAD.into(), vec![lot(6, 0.8), lot(4, 0.1)]);
    b.reconcile(&counts(BREAD, 14), 100);
    let total: u32 = b.lots[BREAD].iter().map(|l| l.n).sum();
    assert_eq!(total, 14);
    assert!(b.lots[BREAD].iter().any(|l| l.n == 4 && l.born == 100 && l.rot == 0.0), "the surplus is a fresh lot of 4 (merged with the 0.1 one or not): {:?}", b.lots);
    b.reconcile(&counts(BREAD, 9), 100);
    let rots: Vec<(u32, f32)> = b.lots[BREAD].iter().map(|l| (l.n, l.rot)).collect();
    assert_eq!(rots.iter().map(|x| x.0).sum::<u32>(), 9);
    assert!(rots.iter().any(|x| x.1 >= 0.79 && x.0 == 6), "the oldest lot is untouched: {rots:?}");
}

#[test]
fn lot_cap_and_save() {
    let mut lots = Vec::new();
    for k in 0..20 {
        merge_into(&mut lots, vec![lot(1, k as f32 * 0.05)]);
    }
    assert!(lots.len() <= MAX_LOTS, "{}", lots.len());
    assert_eq!(lots.iter().map(|l| l.n).sum::<u32>(), 20);
    let mut l = Ledger::default();
    l.put_new(P, BREAD, 5, 7, 2);
    let back: Ledger = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
    assert_eq!(back, l);
    let old: Ledger = serde_json::from_str("{}").unwrap();
    assert!(old.boxes.is_empty());
}

#[test]
fn part_age_from_ledger() {
    let heart = natural_part_items()[0];
    let mut p = PartItem { item: heart.into(), hp: 1.0, age_days: 0.0 };
    let l = lot(1, 0.6);
    p.age_days = l.age_days(heart);
    assert!((p.age_days - 2.4).abs() < 1e-4);
    assert_eq!(p.condition(), crate::core::body::Condition::Stale);
    p.age_days = lot(1, 1.0).age_days(heart);
    assert_eq!(p.condition(), crate::core::body::Condition::Rotten);
    // TS4: no container holds a part, so the ledger tracks none (the part's clock is `part_spoil`'s).
    let mut b = BoxLedger::new(P, 0);
    b.reconcile(&counts(heart, 1), 0);
    assert!(!b.lots.contains_key(heart), "a part in a container (an old save) is not tracked");
}

#[test]
fn eat_chance_spread() {
    let mut hits = 0;
    for seed in 0..4000 {
        let mut lots = vec![Lot { bad: 1, ..lot(4, 0.2) }];
        let m = eat_lot(&mut lots, &mut Rng::new(seed)).unwrap();
        if m.poisoned {
            hits += 1;
            assert_eq!(lots[0].bad, 0, "bad decrements");
        } else {
            assert_eq!(lots[0].bad, 1);
        }
    }
    let p = hits as f32 / 4000.0;
    assert!((p - 0.25).abs() < 0.04, "{p}");
}

#[test]
fn spoiled_food_leaves_the_ledger_through_the_camp_api_shape() {
    // `Ledger::advance` on an unknown container is a no-op.
    let mut l = Ledger::default();
    assert_eq!(l.advance(P, 20.0, Site::default(), 1000), (Vec::new(), Vec::new()));
}

#[test]
fn carry_time_is_one_function_and_a_haul_counts_in_full_since_ts4() {
    assert_eq!(carry_time(5000), 5000);
}

#[test]
fn chill_rank_orders_by_rot_life() {
    let r = |i: &str| chill_rank(i);
    assert!(r("minecraft:cod") < r("minecraft:beef"));
    assert!(r("minecraft:beef") < r("minecraft:cooked_beef"));
    assert!(r("minecraft:cooked_beef") < r("minecraft:egg"));
    assert_eq!(r("minecraft:wheat"), None);
    assert_eq!(r(natural_part_items()[0]), None, "parts are not food");
}
