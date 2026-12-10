use crate::core::camp::Camp;
use crate::core::mobs::{DangerKind, dangers};

#[test]
fn records_each_site_once_and_persists_clearing() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    assert!(dangers::record_danger(&mut camp, DangerKind::Monument, [100, 40, 100]));
    assert!(!dangers::record_danger(&mut camp, DangerKind::Monument, [100, 40, 100]));
    assert!(dangers::record_danger(&mut camp, DangerKind::AncientCity, [200, -30, 200]));
    assert_ne!(camp.dangers[0].id, camp.dangers[1].id);
    assert!(dangers::in_danger(&camp, [132, 200, 100]));
    assert!(!dangers::in_danger(&camp, [133, 40, 100]));
    let id = camp.dangers[0].id;
    assert!(dangers::clear_danger(&mut camp, id, 100));
    assert!(!dangers::clear_danger(&mut camp, id, 101));
    assert!(!dangers::in_danger(&camp, [100, 40, 100]));
    assert!(!dangers::record_danger(&mut camp, DangerKind::Monument, [100, 40, 100]));
    let saved = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.dangers, camp.dangers);
}
#[test]
fn extreme_coordinates_do_not_overflow() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    dangers::record_danger(&mut camp, DangerKind::TrialChambers, [i32::MIN, 0, i32::MIN]);
    assert!(!dangers::in_danger(&camp, [i32::MAX, 0, i32::MAX]));
}

#[test]
fn rule_toggles_existing_restrictions_without_removing_sites() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let site = [100, 40, 100];
    dangers::record_danger(&mut camp, DangerKind::Monument, site);
    assert!(camp.restricted(site));
    camp.rt.rules.old_dangers = false;
    assert!(!camp.restricted(site));
    assert_eq!(camp.dangers.len(), 1);
    camp.rt.rules.old_dangers = true;
    assert!(camp.restricted(site));
    assert_eq!(camp.dangers.len(), 1);
}
