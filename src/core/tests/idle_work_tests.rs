//! #679: the reason an idle colonist gives, and the work the player switched off.

use super::*;
use crate::core::jobs::{Detail, Job};
use crate::core::idle_work::{is_idle_status, work_reason};

const EN: &str = include_str!("../../../assets/foundry_settlements/lang/en_us.json");
const DE: &str = include_str!("../../../assets/foundry_settlements/lang/de_de.json");

fn one() -> Camp {
    let mut m = Mock::default();
    camp_with(1, &mut m)
}

fn job(key: JobKey) -> Job {
    Job { key, at: [3, 64, 3], urgent: false, detail: Detail::Tidy { block: "minecraft:dirt".into(), rank: 0 } }
}

#[test]
fn every_profession_has_its_own_reason_in_both_languages() {
    let mut keys = std::collections::HashSet::new();
    for w in Work::ALL {
        let line = work_reason(w);
        assert!(keys.insert(line.key.clone()), "{} shares a key", w.name());
        assert!(is_idle_status(&line.key));
        assert!(EN.contains(&format!("\"{}\"", line.key)), "{} missing in en_us", line.key);
        assert!(DE.contains(&format!("\"{}\"", line.key)), "{} missing in de_de", line.key);
    }
}

#[test]
fn a_hired_profession_names_what_it_lacks() {
    for w in Work::ALL {
        let mut camp = one();
        camp.colonists[0].priorities.set(w, 1);
        camp.colonists[0].hired = Some(w);
        assert_eq!(camp.idle_reason(0).key, work_reason(w).key);
    }
}

#[test]
fn all_work_off_says_so() {
    let mut camp = one();
    for w in Work::ALL {
        camp.colonists[0].priorities.set(w, 0);
    }
    assert_eq!(camp.idle_reason(0).key, "status.foundry_settlements.idle_why_all_off");
}

#[test]
fn a_profession_the_player_switched_off_is_not_named() {
    let mut camp = one();
    camp.colonists[0].hired = Some(Work::Farm);
    camp.colonists[0].priorities.set(Work::Farm, 0);
    camp.colonists[0].priorities.set(Work::Haul, 3);
    assert_eq!(camp.idle_reason(0).key, "status.foundry_settlements.idle_why_none");
}

#[test]
fn open_work_for_others_is_reported_as_taken() {
    let mut camp = one();
    camp.colonists[0].hired = Some(Work::Farm);
    camp.rt.board.push(job(JobKey::Tidy { pos: [3, 64, 3] }));
    assert_eq!(camp.idle_reason(0).key, "status.foundry_settlements.idle_why_taken");
}

#[test]
fn work_switched_off_is_never_offered() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.board.push(job(JobKey::Tidy { pos: [3, 64, 3] }));
    camp.colonists[0].priorities.set(Work::Clean, 0);
    assert!(camp.choose(0, &m).is_none());
    camp.colonists[0].priorities.set(Work::Clean, 2);
    assert!(camp.choose(0, &m).is_some());
}

#[test]
fn a_wait_nothing_records_any_more_is_not_kept() {
    let mut camp = one();
    let why = Reason::WaitingFor("ae2:silicon".into());
    camp.colonists[0].status = why.line();
    camp.rt.backoff.insert(JobKey::Tidy { pos: [3, 64, 3] }, (400, why.clone()));
    camp.note_idle(0);
    assert_eq!(camp.colonists[0].status, why.line());
    // The item arrived and the job's retry time ran out.
    camp.rt.backoff.clear();
    camp.note_idle(0);
    assert!(is_idle_status(&camp.colonists[0].status.key));
}

#[test]
fn an_earlier_failure_keeps_its_status() {
    let mut camp = one();
    camp.colonists[0].status = Reason::NoPath.line();
    camp.note_idle(0);
    assert_eq!(camp.colonists[0].status.key, "status.foundry_settlements.no_path");
    camp.colonists[0].status = crate::core::camp::idle();
    camp.note_idle(0);
    assert!(is_idle_status(&camp.colonists[0].status.key));
    assert_ne!(camp.colonists[0].status.key, "status.foundry_settlements.idle");
}
