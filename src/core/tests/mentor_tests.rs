//! REL: mining mentorship.

use super::*;
use crate::core::journal::Milestone;
use crate::core::mentor::{INDEPENDENT_SKILL, MENTOR_SKILL};
use crate::core::people;

const AT: Pos = [3, 64, 3];
/// `camp_with` founds the camp for this player.
const OWNER: u128 = 7;

/// C0 is the mentor, C1 the apprentice.
fn pair(m: &mut Mock) -> (Camp, ColonistId, ColonistId) {
    let mut camp = camp_with(2, m);
    let (mentor, apprentice) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[0].set_skill(Work::Mine, MENTOR_SKILL as i64);
    camp.pair_mentor(OWNER, apprentice, mentor, 0).unwrap();
    (camp, mentor, apprentice)
}

fn xp(camp: &Camp) -> u32 {
    camp.colonists[1].xp.0[Work::Mine.index()]
}

#[test]
fn only_two_fresh_nearby_completions_teach_and_each_counts_once() {
    let mut m = Mock::default();
    let (mut camp, ..) = pair(&mut m);
    camp.note_mentored_work(1, Work::Mine, AT, 100);
    camp.note_mentored_work(1, Work::Mine, AT, 110);
    assert_eq!(xp(&camp), 0, "an idle mentor beside it teaches nothing");
    camp.note_mentored_work(0, Work::Haul, AT, 120);
    camp.note_mentored_work(0, Work::Mine, [40, 64, 3], 130);
    assert_eq!(xp(&camp), 0, "another job or a distant one does not count");
    camp.note_mentored_work(0, Work::Mine, AT, 140);
    let taught = xp(&camp);
    assert!(taught > 0);
    camp.note_mentored_work(0, Work::Mine, AT, 140);
    camp.note_mentored_work(1, Work::Mine, AT, 110);
    camp.note_mentored_work(0, Work::Mine, AT, 150);
    assert_eq!(xp(&camp), taught, "a repeated event grants nothing");
    camp.note_mentored_work(1, Work::Mine, AT, 1000);
    assert_eq!(xp(&camp), taught, "the mentor's job is too old");
    assert_eq!(camp.colonists[1].journal.entries.len(), 1);
    assert_eq!(
        camp.colonists[1].journal.entries[0].what,
        Milestone::FirstLesson {
            mentor: "C0".into()
        }
    );
}

#[test]
fn the_pairing_ends_at_independence() {
    let mut m = Mock::default();
    let (mut camp, mentor, apprentice) = pair(&mut m);
    camp.colonists[1].xp.0[Work::Mine.index()] = people::xp_for(INDEPENDENT_SKILL) - 1;
    camp.note_mentored_work(0, Work::Mine, AT, 100);
    camp.note_mentored_work(1, Work::Mine, AT, 100);
    assert_eq!(camp.colonists[1].skill(Work::Mine), INDEPENDENT_SKILL);
    assert!(camp.colonists[1].mentorship.is_none());
    assert!(camp.pair_mentor(OWNER, apprentice, mentor, 0).is_err());
}

#[test]
fn a_pairing_survives_a_save_and_ends_by_order_or_departure() {
    let mut m = Mock::default();
    let (mut camp, mentor, apprentice) = pair(&mut m);
    camp.note_mentored_work(0, Work::Mine, AT, 100);
    camp.note_mentored_work(1, Work::Mine, AT, 100);
    let saved = serde_json::to_string(&camp.colonists[1]).unwrap();
    let loaded: Colonist = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.mentorship, camp.colonists[1].mentorship);
    assert!(loaded.mentorship.is_some());
    assert!(camp.end_mentorship(OWNER, apprentice).unwrap());
    assert!(!camp.end_mentorship(OWNER, apprentice).unwrap());
    camp.pair_mentor(OWNER, apprentice, mentor, 0).unwrap();
    camp.remove(mentor);
    assert!(camp.colonists[0].mentorship.is_none());
}

#[test]
fn an_unqualified_or_own_mentor_is_refused() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    assert!(camp.pair_mentor(OWNER, b, a, 0).is_err());
    camp.colonists[0].set_skill(Work::Mine, MENTOR_SKILL as i64);
    assert!(camp.pair_mentor(OWNER, a, a, 0).is_err());
    assert!(camp.pair_mentor(OWNER, b, a, 0).is_ok());
}

#[test]
fn only_a_player_who_manages_huts_pairs_or_unpairs() {
    const STRANGER: u128 = 99;
    let mut m = Mock::default();
    let (mut camp, mentor, apprentice) = pair(&mut m);
    assert!(camp.end_mentorship(STRANGER, apprentice).is_err());
    assert!(camp.colonists[1].mentorship.is_some());
    assert!(camp.end_mentorship(OWNER, apprentice).unwrap());
    assert!(camp.pair_mentor(STRANGER, apprentice, mentor, 0).is_err());
    assert!(camp.colonists[1].mentorship.is_none());
}

#[test]
fn an_apprentice_without_passion_still_gains_from_every_lesson() {
    let mut m = Mock::default();
    let (mut camp, ..) = pair(&mut m);
    camp.colonists[1]
        .passions
        .set(Work::Mine, crate::core::passions::Passion::None);
    for k in 1..=4 {
        let before = xp(&camp);
        camp.note_mentored_work(0, Work::Mine, AT, k * 100);
        camp.note_mentored_work(1, Work::Mine, AT, k * 100);
        assert!(xp(&camp) > before, "lesson {k}");
    }
    assert_eq!(camp.colonists[1].journal.entries.len(), 1);
}
