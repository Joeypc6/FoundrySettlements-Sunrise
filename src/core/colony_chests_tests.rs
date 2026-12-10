use super::camp::Camp;
use super::claims::Claim;
use super::colony_chests::ColonyChests;

#[test]
fn use_requires_storage_own_land_and_no_foreign_claim_or_keep_out() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.claim_radius = 0;
    let own = Claim::of(&camp);
    let other = Claim::of(&Camp::new(2, "Other", [0, 64, 0]));
    let mut chests = ColonyChests::default();
    let p = [15, 64, 15];
    assert!(chests.may_use(p, true, &own, false));
    assert!(!chests.may_use([16, 64, 15], true, &own, false));
    assert!(!chests.may_use(p, false, &own, false));
    assert!(!chests.may_use(p, true, &own, other.holds(p)));
    assert!(chests.toggle_keep_out(p));
    assert!(!chests.may_use(p, true, &own, false));
    assert!(!chests.toggle_keep_out(p));
    assert!(chests.may_use(p, true, &own, false));
}

#[test]
fn replacing_a_negative_chunk_keeps_other_chunks_and_exclusions() {
    let mut chests = ColonyChests::default();
    let old = [-1, 64, -16];
    let other = [-17, 64, -16];
    let new = [-16, 80, -1];
    chests.replace_chunk([-1, -1], [old]);
    chests.replace_chunk([-2, -1], [other]);
    chests.toggle_keep_out(old);
    chests.replace_chunk([-1, -1], [new, other]);
    assert_eq!(chests.known.into_iter().collect::<Vec<_>>(), vec![other, new]);
    assert!(chests.kept_out.contains(&old));
}

#[test]
fn saved_camp_preserves_exclusions_but_not_cache_and_old_saves_load() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let p = [1, 64, 2];
    camp.colony_chests.replace_chunk([0, 0], [p]);
    camp.colony_chests.toggle_keep_out(p);
    let mut value = serde_json::to_value(&camp).unwrap();
    let loaded: Camp = serde_json::from_value(value.clone()).unwrap();
    assert!(loaded.colony_chests.kept_out.contains(&p));
    assert!(loaded.colony_chests.known.is_empty());
    value.as_object_mut().unwrap().remove("colony_chests");
    let old: Camp = serde_json::from_value(value).unwrap();
    assert!(old.colony_chests.kept_out.is_empty());
}
