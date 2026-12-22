//! I5 clearing rules; the guard party runs against the mock world in `core::tests::infest_clear`.

use super::super::clear::*;
use super::super::*;
use crate::core::camp::Camp;

#[test]
fn a_nest_needs_one_guard_and_only_hives_clear_themselves() {
    assert_eq!([SiteKind::Hive, SiteKind::Spawner, SiteKind::Nest].map(slots_needed), [2, 2, 1]);
    let rules = Settings::default();
    assert!(auto_clear(SiteKind::Hive, &rules));
    assert!(!auto_clear(SiteKind::Spawner, &rules) && !auto_clear(SiteKind::Nest, &rules));
    assert!(!auto_clear(SiteKind::Hive, &Settings { auto_clear: false, ..rules }));
}

#[test]
fn an_outbreak_is_rewarded_once_after_its_last_hive() {
    let mut camp = Camp::new(1, "Mine", [0, 64, 0]);
    let n = super::super::event::record_outbreak(&mut camp, &[[1, 2, 3], [4, 2, 3]], 10);
    assert!(hiveless(&camp).is_empty());
    assert!(drop_site_at(&mut camp, [1, 2, 3]));
    assert!(hiveless(&camp).is_empty());
    assert!(drop_site_at(&mut camp, [4, 2, 3]));
    assert_eq!(hiveless(&camp), [Open { outbreak: n, min: [1, 2, 3], max: [4, 2, 3] }]);
    assert!(reward(&mut camp, n, 20));
    assert!(!reward(&mut camp, n, 21));
}
