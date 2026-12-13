//! `animals_tests::volatile_oil`.

use crate::core::animals::{Settings, volatile_oil};
use crate::core::animals::volatile_oil::{Source, blast_plan, fire_allowed, may_burn, reach_columns, thrower_uuid};
use crate::core::camp::Camp;
use crate::core::claims::Claim;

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
    assert!(fuses.finish(7, [1.0, 2.0, 3.0], 64, 100, &rules, true, Source::Thrown(None)));
    assert!(!fuses.finish(7, [1.0, 2.0, 3.0], 64, 100, &rules, true, Source::Thrown(None)));
    assert!(!fuses.reserve(7, 64, &rules));
    assert!(fuses.reserve(8, 1, &rules));
    assert!(!fuses.finish(8, [0.0; 3], 1, 100, &rules, false, Source::Thrown(None)));
    assert!(fuses.reserve(8, 1, &rules));
    assert!(!fuses.finish(8, [0.0; 3], 1, 100, &rules, false, Source::Thrown(None)));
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

#[test]
fn puddles_cover_the_blast_floor() {
    let small = volatile_oil::puddle_cells([0.5, 64.2, 0.5], 1.1);
    assert_eq!(small.len(), 5);
    assert!(small.iter().all(|c| c[1] == 64));
    let full = volatile_oil::puddle_cells([0.5, 64.0, 0.5], 3.45);
    assert!(full.len() > 30 && full.len() < 45);
}

#[test]
fn puddles_wait_then_light_once_or_give_up() {
    let mut puddles = volatile_oil::Puddles::default();
    puddles.add([0, 64, 0], 100);
    puddles.add([0, 64, 0], 100);
    puddles.add([1, 64, 0], 100);
    let mut asked = Vec::new();
    puddles.step(101, |c| { asked.push(c); true });
    assert!(asked.is_empty());
    puddles.step(102, |c| { asked.push(c); c[0] == 0 });
    assert_eq!(asked.len(), 2);
    asked.clear();
    puddles.step(120, |c| { asked.push(c); false });
    assert_eq!(asked, [[1, 64, 0]]);
    asked.clear();
    puddles.step(121, |c| { asked.push(c); true });
    assert!(asked.is_empty());
}

#[test]
fn only_a_fuel_puddle_is_lit() {
    use crate::core::filth::Kind;
    assert!(volatile_oil::is_fuel_puddle(Some((Kind::Fuel, 1))));
    for kind in Kind::ALL.into_iter().filter(|k| *k != Kind::Fuel) {
        assert!(!volatile_oil::is_fuel_puddle(Some((kind, 1))), "{kind:?}");
    }
    assert!(!volatile_oil::is_fuel_puddle(None));
}

fn protected() -> (Vec<Claim>, u128, u128) {
    let mut camp = Camp::new(1, "Home", [0, 64, 0]);
    camp.permissions.set_rank(2, crate::core::permissions::Rank::Officer);
    let other = Camp::new(3, "Other", [1000, 64, 0]);
    (vec![Claim::of(&camp), Claim::of(&other)], 2, 9)
}

#[test]
fn a_stranger_burns_nothing_in_a_claim_but_a_member_does() {
    let (claims, member, stranger) = protected();
    let inside = [0, 64, 0];
    assert!(!may_burn(&claims, Source::Thrown(Some(stranger)), inside, false));
    assert!(!may_burn(&claims, Source::Thrown(None), inside, false));
    assert!(may_burn(&claims, Source::Thrown(Some(member)), inside, false));
    assert!(may_burn(&claims, Source::Thrown(Some(1)), inside, false));
    assert!(may_burn(&claims, Source::Thrown(Some(stranger)), inside, true));
    let wild = [500, 64, 0];
    assert!(may_burn(&claims, Source::Thrown(Some(stranger)), wild, false));
    assert!(may_burn(&claims, Source::Thrown(None), wild, false));
}

#[test]
fn stored_oil_burns_only_the_claim_that_stored_it() {
    let (claims, ..) = protected();
    assert!(may_burn(&claims, Source::Stored([1, 64, 1]), [0, 64, 0], false));
    assert!(!may_burn(&claims, Source::Stored([1, 64, 1]), [1000, 64, 0], false));
    assert!(!may_burn(&claims, Source::Stored([500, 64, 0]), [0, 64, 0], false));
}

#[test]
fn each_disabled_setting_leaves_no_fire() {
    assert!(fire_allowed(true, 128, true));
    assert!(fire_allowed(true, -1, true));
    assert!(!fire_allowed(false, 128, true));
    assert!(!fire_allowed(true, 0, true));
    assert!(!fire_allowed(true, 128, false));
    let rules = Settings { volatile_oil_explodes: false, ..Settings::default() };
    assert!(!volatile_oil::Fuses::default().ignite(1, [0.0; 3], 64, 0, &rules, Source::Thrown(None)));
}

#[test]
fn the_saved_thrower_reads_back_as_a_uuid() {
    let uuid = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210u128;
    let ints = [96, 64, 32, 0].map(|shift| (uuid >> shift) as u32 as i32);
    assert_eq!(thrower_uuid(&ints), Some(uuid));
    assert_eq!(thrower_uuid(&ints[..3]), None);
}

#[test]
fn a_blast_beside_a_border_is_checked_to_the_edge_of_its_reach() {
    let camp = Camp::new(1, "Home", [80, 64, 0]);
    let claims = vec![Claim::of(&camp)];
    let border = (0..).find(|x| claims[0].holds([*x, 64, 0])).unwrap();
    let at = [f64::from(border) - 0.8, 64.0, 0.5];
    assert!(!volatile_oil::puddle_cells(at, 1.1).iter().any(|c| claims[0].holds(*c)), "no puddle centre is inside");
    assert!(reach_columns(at, 1.1).iter().any(|c| c[0] == border), "but the rays reach it");
    let stranger = Source::Thrown(Some(9));
    let refused = blast_plan(&claims, stranger, at, 1.1, false, true);
    assert!(!refused.allowed && !refused.fire && refused.puddles.is_empty());
    let owner = blast_plan(&claims, Source::Thrown(Some(1)), at, 1.1, false, true);
    assert!(owner.allowed && owner.fire && !owner.puddles.is_empty());
    assert!(blast_plan(&claims, stranger, at, 1.1, true, true).fire, "an op bypasses");
    let calm = blast_plan(&claims, Source::Thrown(Some(1)), at, 1.1, false, false);
    assert!(calm.allowed && !calm.fire && calm.puddles.is_empty());
}

#[test]
fn placing_without_breaking_is_not_enough() {
    use crate::core::permissions::{Action, Rank};
    let mut camp = Camp::new(1, "Home", [0, 64, 0]);
    camp.permissions.set_rank(2, Rank::Friend);
    camp.permissions.set(Rank::Friend, Action::PlaceBlocks, true).unwrap();
    assert!(!may_burn(&[Claim::of(&camp)], Source::Thrown(Some(2)), [0, 64, 0], false));
}
