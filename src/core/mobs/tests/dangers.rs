use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::mobs::{DangerKind, dangers::{self, Deed}};

const OWNER: u128 = 1;
const STRANGER: u128 = 2;

fn camp() -> Camp {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.owner = OWNER;
    camp
}

#[test]
fn records_each_site_once_and_persists_clearing() {
    let mut camp = camp();
    assert!(dangers::record_danger(&mut camp, DangerKind::Monument, [100, 0, 100]));
    assert!(!dangers::record_danger(&mut camp, DangerKind::Monument, [100, 0, 100]));
    assert!(dangers::record_danger(&mut camp, DangerKind::AncientCity, [500, 0, 500]));
    assert_ne!(camp.dangers[0].id, camp.dangers[1].id);
    let id = camp.dangers[0].id;
    assert!(dangers::clear_danger(&mut camp, id, 100));
    assert!(!dangers::clear_danger(&mut camp, id, 101));
    assert!(!dangers::in_danger(&camp, [100, 40, 100]));
    assert!(!dangers::record_danger(&mut camp, DangerKind::Monument, [100, 0, 100]));
    let saved = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.dangers, camp.dangers);
}

#[test]
fn zones_follow_structure_bounds_and_leave_the_surface_open() {
    let mut camp = camp();
    dangers::record_danger(&mut camp, DangerKind::Monument, [0, 0, 0]);
    assert!(dangers::in_danger(&camp, [29, 200, -29]));
    assert!(!dangers::in_danger(&camp, [30, 40, 0]));
    dangers::record_danger(&mut camp, DangerKind::TrialChambers, [1000, 0, 1000]);
    assert!(dangers::in_danger(&camp, [1116, 16, 884]));
    assert!(!dangers::in_danger(&camp, [1117, -30, 1000]));
    assert!(!dangers::in_danger(&camp, [1000, 17, 1000]));
    dangers::record_danger(&mut camp, DangerKind::AncientCity, [-1000, 0, -1000]);
    assert!(dangers::in_danger(&camp, [-1000, -40, -1000]));
    assert!(!dangers::in_danger(&camp, [-1000, 64, -1000]));
}

#[test]
fn extreme_coordinates_do_not_overflow() {
    let mut camp = camp();
    dangers::record_danger(&mut camp, DangerKind::TrialChambers, [i32::MIN, 0, i32::MIN]);
    assert!(!dangers::in_danger(&camp, [i32::MAX, 0, i32::MAX]));
}

#[test]
fn rule_toggles_existing_restrictions_without_removing_sites() {
    let mut camp = camp();
    let site = [100, 40, 100];
    dangers::record_danger(&mut camp, DangerKind::Monument, site);
    assert!(camp.restricted(site));
    camp.rt.rules.old_dangers = false;
    assert!(!camp.restricted(site));
    assert_eq!(camp.dangers.len(), 1);
    camp.rt.rules.old_dangers = true;
    assert!(camp.restricted(site));
}

#[test]
fn three_different_elders_clear_a_monument_once() {
    let mut camp = camp();
    dangers::record_danger(&mut camp, DangerKind::Monument, [0, 0, 0]);
    let at = [5, 50, 5];
    assert_eq!(dangers::progress(&mut camp, Deed::ElderDown(10), at, 1), None);
    assert_eq!(dangers::progress(&mut camp, Deed::ElderDown(10), at, 2), None);
    assert_eq!(dangers::progress(&mut camp, Deed::ElderDown(11), at, 3), None);
    let halfway: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(halfway.dangers[0].elders, vec![10, 11]);
    assert_eq!(dangers::progress(&mut camp, Deed::ElderDown(12), at, 4), Some(1));
    assert_eq!(dangers::progress(&mut camp, Deed::ElderDown(13), at, 5), None);
    assert!(camp.dangers[0].cleared);
    assert_eq!(camp.chronicle.iter().filter(|e| e.what == What::OldDanger(DangerKind::Monument)).count(), 1);
}

#[test]
fn only_a_member_clears_chambers_and_cities() {
    let mut camp = camp();
    dangers::record_danger(&mut camp, DangerKind::TrialChambers, [0, 0, 0]);
    dangers::record_danger(&mut camp, DangerKind::AncientCity, [1000, 0, 0]);
    assert_eq!(dangers::progress(&mut camp, Deed::VaultOpened(STRANGER), [8, -30, 8], 1), None);
    assert_eq!(dangers::progress(&mut camp, Deed::WardenSlain(STRANGER), [1000, -40, 0], 1), None);
    assert_eq!(dangers::progress(&mut camp, Deed::VaultOpened(OWNER), [8, -30, 8], 2), Some(1));
    assert_eq!(dangers::progress(&mut camp, Deed::WardenSlain(OWNER), [1000, -40, 0], 3), Some(2));
    assert!(camp.dangers.iter().all(|d| d.cleared));
}

#[test]
fn a_deed_far_from_every_site_or_of_another_kind_clears_nothing() {
    let mut camp = camp();
    dangers::record_danger(&mut camp, DangerKind::AncientCity, [0, 0, 0]);
    assert_eq!(dangers::progress(&mut camp, Deed::WardenSlain(OWNER), [200, -40, 0], 1), None);
    assert_eq!(dangers::progress(&mut camp, Deed::VaultOpened(OWNER), [0, -30, 0], 1), None);
    assert!(!camp.dangers[0].cleared);
}

#[test]
fn a_save_with_the_old_fixed_radius_still_loads() {
    let old = r#"{"id":1,"kind":"monument","pos":[0,0,0],"radius":32,"cleared":false,"warned":true}"#;
    let danger: crate::core::mobs::Danger = serde_json::from_str(old).unwrap();
    assert!(danger.warned && danger.elders.is_empty() && !danger.cleared);
}
