//! KIDNAP K3 unit tests: kin ties, join ties, lovers, breakups, `foundry kin` and save round-trip.

use super::*;
use crate::core::captivity;
use crate::core::kinship::{self, BROKE_UP, Relation, Tie, TieKind};
use crate::core::thoughts::{DAY, find as find_thought};

fn camp_with_adults(names: &[&str]) -> Camp {
    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    for (i, name) in names.iter().enumerate() {
        camp.enlist(0xA000 + i as u128, name, 100);
    }
    camp
}

fn set_mutual_bond(camp: &mut Camp, a: ColonistId, b: ColonistId, ab: i32, ba: i32) {
    if let Some(ia) = camp.index(a) {
        camp.colonists[ia].bonds.colonists.insert(b.0, ab);
    }
    if let Some(ib) = camp.index(b) {
        camp.colonists[ib].bonds.colonists.insert(a.0, ba);
    }
}

#[test]
fn join_ties_deterministic() {
    let mut c1 = camp_with_adults(&["Ada", "Bram", "Cora"]);
    let mut c2 = camp_with_adults(&["Ada", "Bram", "Cora"]);
    c1.rt.rules.join_couple_percent = 50;
    c1.rt.rules.join_family_percent = 50;
    c2.rt.rules.join_couple_percent = 50;
    c2.rt.rules.join_family_percent = 50;

    let d1 = c1.enlist(0xB001, "Dov", 200);
    let d2 = c2.enlist(0xB001, "Dov", 200);
    kinship::on_join(&mut c1, d1, 0x1234_5678, 0);
    kinship::on_join(&mut c2, d2, 0x1234_5678, 0);

    assert_eq!(c1.kin, c2.kin, "same seed and roster must produce identical join ties");
    assert!(!c1.kin.is_empty(), "100% combined join tie chance must create a tie");

    // Verify bond floor: >= 40 for lover, >= 20 for sibling.
    let tie = c1.kin[0];
    let other = if tie.a == d1 { tie.b } else { tie.a };
    let floor = if tie.kind == TieKind::Lover { 40 } else { 20 };
    let ia = c1.index(d1).unwrap();
    let ib = c1.index(other).unwrap();
    assert!(c1.colonists[ia].bonds.colonist(other.0) >= floor);
    assert!(c1.colonists[ib].bonds.colonist(d1.0) >= floor);
}

#[test]
fn one_lover_each() {
    let mut camp = camp_with_adults(&["Ada", "Bram", "Cora"]);
    let (a, b, c) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
    camp.rt.rules.romance_enabled = true;
    camp.rt.rules.romance_percent = 100;
    camp.rt.rules.romance_min_opinion = 40;
    set_mutual_bond(&mut camp, a, b, 60, 60);
    set_mutual_bond(&mut camp, a, c, 80, 80);
    set_mutual_bond(&mut camp, b, c, 80, 80);

    // Day 1 pairs A and B (lowest ids).
    kinship::daily_pass(&mut camp, DAY, 7);
    assert_eq!(kinship::lover_of(&camp.kin, a), Some(b));
    assert_eq!(kinship::lover_of(&camp.kin, b), Some(a));
    assert_eq!(kinship::lover_of(&camp.kin, c), None);

    // Day 2 cannot give A or B a second lover with C.
    kinship::daily_pass(&mut camp, 2 * DAY, 7);
    let lover_ties: Vec<_> = camp.kin.iter().filter(|t| t.kind == TieKind::Lover).collect();
    assert_eq!(lover_ties.len(), 1, "taken adults must not form a second lover tie");
    assert_eq!(kinship::lover_of(&camp.kin, c), None);

    // `on_join` with 100% couple chance also respects taken adults: only free C is eligible.
    camp.rt.rules.join_couple_percent = 100;
    camp.rt.rules.join_family_percent = 0;
    let d = camp.enlist(0xB002, "Dov", 300);
    kinship::on_join(&mut camp, d, 99, 0);
    assert_eq!(kinship::lover_of(&camp.kin, d), Some(c));
    assert_eq!(kinship::lover_of(&camp.kin, a), Some(b));
}

#[test]
fn lovers_need_40_both_ways() {
    let mut camp = camp_with_adults(&["Ada", "Bram"]);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.rt.rules.romance_enabled = true;
    camp.rt.rules.romance_percent = 100;
    camp.rt.rules.romance_min_opinion = 40;

    // One-sided >= 40 is not enough.
    set_mutual_bond(&mut camp, a, b, 50, 39);
    kinship::daily_pass(&mut camp, DAY, 1);
    assert!(camp.kin.is_empty(), "39 on one side must not form a couple");

    // Reversed one-sided >= 40 is still not enough.
    set_mutual_bond(&mut camp, a, b, 39, 50);
    kinship::daily_pass(&mut camp, 2 * DAY, 1);
    assert!(camp.kin.is_empty(), "39 on the other side must not form a couple");

    // 40 both ways succeeds.
    set_mutual_bond(&mut camp, a, b, 40, 40);
    kinship::daily_pass(&mut camp, 3 * DAY, 1);
    assert_eq!(kinship::relation(&camp.kin, a, b), Some(Relation::Lover));
}

#[test]
fn never_kin() {
    let mut camp = camp_with_adults(&["Parent", "Child", "Sib1", "Sib2"]);
    let (p, ch, s1, s2) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id, camp.colonists[3].id);
    camp.kin.push(Tie { a: p, b: ch, kind: TieKind::ParentOf });
    camp.kin.push(Tie { a: s1, b: s2, kind: TieKind::Sibling });
    // Also share a parent between ch and s1 to check implicit siblings.
    camp.kin.push(Tie { a: p, b: s1, kind: TieKind::ParentOf });

    camp.rt.rules.romance_enabled = true;
    camp.rt.rules.romance_percent = 100;
    camp.rt.rules.romance_min_opinion = 40;
    set_mutual_bond(&mut camp, p, ch, 80, 80);
    set_mutual_bond(&mut camp, s1, s2, 80, 80);
    set_mutual_bond(&mut camp, ch, s1, 80, 80);

    kinship::daily_pass(&mut camp, DAY, 42);
    assert!(
        !camp.kin.iter().any(|t| t.kind == TieKind::Lover),
        "parent/child, siblings, and shared-parent kin must never become lovers"
    );

    // Debug command also refuses kin as lovers.
    assert!(kinship::set_tie_by_name(&mut camp, "Parent", "Child", "lover").is_err());
    assert!(kinship::set_tie_by_name(&mut camp, "Sib1", "Sib2", "lover").is_err());
}

#[test]
fn one_couple_a_day() {
    let mut camp = camp_with_adults(&["Ada", "Bram", "Cora", "Dov"]);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    camp.rt.rules.romance_enabled = true;
    camp.rt.rules.romance_percent = 100;
    camp.rt.rules.romance_min_opinion = 40;
    for i in 0..ids.len() {
        for j in (i + 1)..ids.len() {
            set_mutual_bond(&mut camp, ids[i], ids[j], 60, 60);
        }
    }

    // Day 1: at most one new couple (sorted by ids -> Ada & Bram).
    kinship::daily_pass(&mut camp, DAY, 11);
    let lovers_day1: Vec<_> = camp.kin.iter().filter(|t| t.kind == TieKind::Lover).collect();
    assert_eq!(lovers_day1.len(), 1);
    assert_eq!(lovers_day1[0].a, ids[0]);
    assert_eq!(lovers_day1[0].b, ids[1]);

    // Day 2: the second pair (Cora & Dov) can form.
    kinship::daily_pass(&mut camp, 2 * DAY, 11);
    let lovers_day2: Vec<_> = camp.kin.iter().filter(|t| t.kind == TieKind::Lover).collect();
    assert_eq!(lovers_day2.len(), 2);
}

#[test]
fn break_up_below_zero() {
    let mut camp = camp_with_adults(&["Ada", "Bram"]);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });
    camp.rt.rules.romance_enabled = false;
    set_mutual_bond(&mut camp, a, b, -1, 50);

    let now = 3 * DAY;
    kinship::daily_pass(&mut camp, now, 5);

    assert_eq!(kinship::relation(&camp.kin, a, b), None, "couple must part when either opinion < 0");
    assert!(find_thought(BROKE_UP.key).is_some(), "broke_up must be registered in thoughts::KNOWN");
    for &(who, other) in &[(a, b), (b, a)] {
        let i = camp.index(who).unwrap();
        let t = camp.colonists[i]
            .thoughts
            .list
            .iter()
            .find(|t| t.key == BROKE_UP.key && t.source == Some(other.0))
            .expect("both partners get broke_up thought");
        assert_eq!(t.raw, camp.rt.rules.mood_broke_up);
        assert_eq!(t.until, now + 10 * DAY);
    }
}

#[test]
fn ties_survive_save() {
    let mut camp = camp_with_adults(&["Ada", "Bram", "Cora", "Dov"]);
    let (a, b, c, d) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id, camp.colonists[3].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });
    camp.kin.push(Tie { a: c, b: d, kind: TieKind::ParentOf });
    camp.kin.push(Tie { a: a, b: c, kind: TieKind::Sibling });

    let json = serde_json::to_string(&camp).expect("serialize camp");
    let loaded: Camp = serde_json::from_str(&json).expect("deserialize camp");

    assert_eq!(loaded.kin, camp.kin);
    assert_eq!(kinship::relation(&loaded.kin, a, b), Some(Relation::Lover));
    assert_eq!(kinship::relation(&loaded.kin, c, d), Some(Relation::Child));
    assert_eq!(kinship::relation(&loaded.kin, d, c), Some(Relation::Parent));
    assert_eq!(kinship::relation(&loaded.kin, a, c), Some(Relation::Sibling));
}

#[test]
fn join_sibling_propagates_to_existing_siblings() {
    let mut camp = camp_with_adults(&["Ada", "Bram"]);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Sibling });
    camp.rt.rules.join_couple_percent = 0;
    camp.rt.rules.join_family_percent = 100;

    let c = camp.enlist(0xB003, "Cora", 200);
    kinship::on_join(&mut camp, c, 77, 0);

    assert_eq!(kinship::relation(&camp.kin, c, a), Some(Relation::Sibling));
    assert_eq!(kinship::relation(&camp.kin, c, b), Some(Relation::Sibling));
    let ic = camp.index(c).unwrap();
    assert!(camp.colonists[ic].bonds.colonist(a.0) >= 20);
    assert!(camp.colonists[ic].bonds.colonist(b.0) >= 20);
}

#[test]
fn couple_gains_bond_daily_and_captive_stays_lover() {
    let mut m = Mock::default();
    let mut camp = camp_with_adults(&["Ada", "Bram"]);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });
    set_mutual_bond(&mut camp, a, b, 10, 10);

    // Both present: each gains +1 bond.
    kinship::daily_pass(&mut camp, DAY, 1);
    assert_eq!(camp.colonists[camp.index(a).unwrap()].bonds.colonist(b.0), 11);
    assert_eq!(camp.colonists[camp.index(b).unwrap()].bonds.colonist(a.0), 11);

    // Kidnap Bram: lover tie stays intact even across daily passes.
    assert!(captivity::take_colonist(&mut camp, &mut m, b, 6, DAY + 100).is_ok());
    set_mutual_bond(&mut camp, a, b, -50, -50);
    kinship::daily_pass(&mut camp, 2 * DAY, 1);
    assert_eq!(kinship::lover_of(&camp.kin, a), Some(b), "captive stays lover");
    assert!(kinship::has_live_tie(&camp, b));

    // `captive truth` shows the kin tie.
    let truth = captivity::truth_lines(&camp)[0].to_english();
    assert!(truth.contains("kin: Ada (lover)"), "{truth}");
}

#[test]
fn death_ends_lover_tie() {
    let mut camp = camp_with_adults(&["Ada", "Bram"]);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a, b, kind: TieKind::Lover });

    camp.died(b, "wounds", [0, 64, 0], 500);
    assert_eq!(kinship::lover_of(&camp.kin, a), None, "death must end lover tie");
}

#[test]
fn foundry_kin_command_sets_and_clears_ties() {
    let mut camp = camp_with_adults(&["Ada", "Bram", "Cora"]);
    let (a, b, c) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);

    assert!(kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").is_ok());
    assert_eq!(kinship::relation(&camp.kin, a, b), Some(Relation::Lover));

    // Setting Ada & Cora as lovers replaces Ada & Bram (one lover each).
    assert!(kinship::set_tie_by_name(&mut camp, "Ada", "Cora", "lover").is_ok());
    assert_eq!(kinship::lover_of(&camp.kin, a), Some(c));
    assert_eq!(kinship::lover_of(&camp.kin, b), None);

    // Parent and sibling.
    assert!(kinship::set_tie_by_name(&mut camp, "Bram", "Cora", "parent").is_ok());
    assert_eq!(kinship::relation(&camp.kin, b, c), Some(Relation::Child));
    assert_eq!(kinship::relation(&camp.kin, c, b), Some(Relation::Parent));

    // Clearing removes the tie.
    assert!(kinship::set_tie_by_name(&mut camp, "Bram", "Cora", "none").is_ok());
    assert_eq!(kinship::relation(&camp.kin, b, c), None);

    // Self and invalid tie refused.
    assert!(kinship::set_tie_by_name(&mut camp, "Ada", "Ada", "sibling").is_err());
    assert!(kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "cousin").is_err());
}
