//! B-1: the timed-thought engine and the doubled trait offsets.

use crate::core::mind;
use crate::core::people::{Memory, Trait};
use crate::core::thoughts::*;
use crate::core::traits::{self, MoodCtx};

const INSULT: ThoughtDef = ThoughtDef { key: "insult", lang: "thought.foundry_settlements.insult", en: "Insulted", raw: -5, span: DAY, stack_limit: 10, stack_mult: 0.9, nullified_by: &[] };
const COLD: ThoughtDef = ThoughtDef { key: "cold_blooded", lang: "x", en: "Cold", raw: -4, span: DAY, stack_limit: 1, stack_mult: 0.9, nullified_by: &[Trait::Psychopath] };

#[test]
fn scale_is_two() {
    let mut b = ThoughtBook::default();
    b.add_raw("t", 4, DAY, 1, 0.9, 0, None);
    assert_eq!(b.total(0, &[]), 8);
}

#[test]
fn stack_multiplier() {
    let mut b = ThoughtBook::default();
    for _ in 0..3 {
        b.add(&INSULT, 0, &[]);
    }
    assert_eq!(b.total(0, &[]), -(2.0f32 * (5.0 + 4.5 + 4.05)).round() as i32);
    for _ in 0..8 {
        b.add(&INSULT, 0, &[]);
    }
    assert_eq!(b.list.len(), 10);
}

#[test]
fn expiry() {
    let mut b = ThoughtBook::default();
    b.add(&SLEPT_OUTSIDE, 100, &[]);
    assert_eq!(b.total(100 + DAY - 1, &[]), -8);
    assert_eq!(b.total(100 + DAY, &[]), 0);
    assert!(b.lines(100 + DAY).is_empty());
    assert_eq!(b.list.len(), 1);
    b.prune(100 + DAY);
    assert!(b.list.is_empty());
    let b2 = {
        let mut b = ThoughtBook::default();
        b.add(&SLEPT_OUTSIDE, 0, &[]);
        b
    };
    let l = b2.lines(0);
    assert_eq!(l[0].0.to_english(), "Slept outside");
    assert_eq!(l[0].1, -8);
}

#[test]
fn nullified_by_trait() {
    let mut b = ThoughtBook::default();
    assert!(!b.add(&COLD, 0, &[Trait::Psychopath]));
    assert!(b.list.is_empty());
    assert!(b.add(&COLD, 0, &[Trait::Kind]));
    assert_eq!(b.list.len(), 1);
}

#[test]
fn catharsis_matches_old_total() {
    // Totals carry the x2 scale: 80, 140, 185, 219, 244 (falloff 0.75, mind::CATHARSIS_FALLOFF).
    let mut b = ThoughtBook::default();
    for n in 1..=5 {
        b.add(&CATHARSIS, 0, &[]);
        assert_eq!(b.total(0, &[]), mind::catharsis_total(n));
    }
    assert_eq!(b.total(0, &[]), 244);
    b.add(&CATHARSIS, 0, &[]);
    assert_eq!(b.list.len(), 5);
    assert_eq!(b.total(0, &[]), 244);
}

#[test]
fn cap_64() {
    let mut b = ThoughtBook::default();
    for i in 0..64 {
        b.add_raw(&format!("k{i}"), 1, 10 + i as u64, 1, 0.9, 0, None);
    }
    assert_eq!(b.list.len(), 64);
    // k0 and k1 have expired by now 12: the oldest expired goes first.
    b.add_raw("new", 1, 1000, 1, 0.9, 12, None);
    assert_eq!(b.list.len(), 64);
    assert!(b.list.iter().all(|t| t.key != "k0") && b.list.iter().any(|t| t.key == "k1"));
    // Nothing expired: the oldest goes.
    b.add_raw("newer", 1, 1000, 1, 0.9, 0, None);
    // k1 expired (until 11 <= 12 not yet at now 0), so oldest k1 goes.
    assert_eq!(b.list.len(), 64);
    assert!(b.list.iter().all(|t| t.key != "k1"));
}

#[test]
fn save_round_trip_and_old_save() {
    let mut b = ThoughtBook::default();
    b.add(&CATHARSIS, 5, &[]);
    b.add_raw("room", -3, 100, 1, 0.9, 5, Some(7));
    let json = serde_json::to_string(&b).unwrap();
    assert_eq!(serde_json::from_str::<ThoughtBook>(&json).unwrap(), b);
    assert_eq!(serde_json::from_str::<ThoughtBook>("{}").unwrap(), ThoughtBook::default());
}

#[test]
fn trait_offsets_doubled() {
    let memory = Memory::default();
    let cx = |size| MoodCtx { night: false, awake: false, open_sky: None, has_bed: true, others_have_beds: false, camp_size: size, now: 0, memory: &memory };
    assert_eq!(traits::mood_offset(&[Trait::Sanguine], &cx(5)), 24);
    assert_eq!(traits::mood_offset(&[Trait::Optimist], &cx(5)), 12);
    assert_eq!(traits::mood_offset(&[Trait::Pessimist], &cx(5)), -12);
    assert_eq!(traits::mood_offset(&[Trait::Depressive], &cx(5)), -24);
    assert_eq!(traits::mood_offset(&[Trait::Recluse], &cx(1)), 24);
}
