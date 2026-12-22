//! REL5: the milestone journal.

use super::*;
use crate::core::journal::{JOURNAL_CAP, Journal, Milestone, Rescuer};
use crate::core::thoughts::DAY;

fn what(camp: &Camp, i: usize) -> Vec<Milestone> {
    camp.colonists[i].journal.shown().map(|e| e.what.clone()).collect()
}

#[test]
fn only_the_first_harvest_is_a_milestone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].record_harvest(2 * DAY);
    camp.colonists[0].record_harvest(3 * DAY);
    assert_eq!(what(&camp, 0), [Milestone::FirstHarvest]);
    assert_eq!(camp.colonists[0].journal.entries[0].day(), 3);
    camp.colonists[0].journal = Journal::default();
    camp.colonists[0].record_harvest(9 * DAY);
    assert!(what(&camp, 0).is_empty(), "an old hand has no new first harvest");
}

#[test]
fn a_carried_colonist_records_one_rescue_with_the_carrier() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let patient = camp.colonists[1].id;
    camp.rt.downed.push(patient);
    let bed = [4, 64, 4];
    assert_eq!(camp.carry_downed(0, &mut m, patient, bed, 500), Ok(true));
    assert_eq!(camp.carry_downed(0, &mut m, patient, bed, 510), Ok(true));
    camp.on_colonist_rescued(patient, 520);
    assert_eq!(what(&camp, 1), [Milestone::Rescued { by: Rescuer::Colonist("C0".into()) }]);
    assert!(what(&camp, 0).is_empty());
    camp.on_colonist_rescued(patient, 510 + DAY);
    assert_eq!(what(&camp, 1).len(), 2, "a later rescue is its own milestone");
}

#[test]
fn losing_a_friend_is_recorded_once_and_only_for_friends() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let dead = camp.colonists[0].id;
    camp.colonists[1].bonds.colonists.insert(dead.0, 60);
    camp.colonists[2].bonds.colonists.insert(dead.0, 0);
    camp.on_colonist_lost(dead, "C0", 100);
    camp.apply_death_mourning(dead, None, 200);
    assert_eq!(what(&camp, 1), [Milestone::FriendLost { id: dead.0, name: "C0".into() }]);
    assert!(what(&camp, 2).is_empty());
    camp.died(dead, "minecraft:zombie", [0, 64, 0], 300);
    let survivor = camp.index(camp.colonists[0].id).unwrap();
    assert_eq!(what(&camp, survivor).len(), 1);
}

#[test]
fn the_cap_drops_the_oldest_and_the_journal_survives_a_save() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for k in 0..JOURNAL_CAP as u32 + 2 {
        camp.colonists[0].journal.record(u64::from(k), Milestone::FriendLost { id: k, name: format!("F{k}") });
    }
    assert_eq!(camp.colonists[0].journal.entries.len(), JOURNAL_CAP);
    assert_eq!(camp.colonists[0].journal.entries[0].time, 2);

    let saved = serde_json::to_value(&camp.colonists[0]).unwrap();
    let back: crate::core::camp::Colonist = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back.journal, camp.colonists[0].journal);
    let mut old = saved;
    old.as_object_mut().unwrap().remove("journal");
    let back: crate::core::camp::Colonist = serde_json::from_value(old).unwrap();
    assert!(back.journal.entries.is_empty());
}
