//! The Colonists page of a big settlement: everyone is listed, the packet stays under the limit and arrives whole.

use super::build;
use super::paper::{Pill, Tone};
use super::roster::{BUDGET, CitizenRow, Citizens, MAX_CITIZENS};
use super::view::{Body, MAX_BYTES, Txt, View};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::Line;
use crate::line;

/// A settlement of `n` people of every job, some with a title, all doing something of their own.
fn settlement(n: usize, name: impl Fn(usize) -> String) -> (Camp, Live) {
    let mut camp = Camp::new(7, "Ashford", [0, 64, 0]);
    camp.recruit(100, "Ada", 0).unwrap();
    let first = camp.colonists.remove(0);
    let mut live = Live::default();
    for i in 0..n {
        let mut c = first.clone();
        c.id = crate::core::ColonistId(i as u32 + 1);
        c.uuid = 100 + i as u128;
        c.name = name(i);
        c.hired = Some(crate::core::Work::ALL[i % crate::core::Work::ALL.len()]);
        c.status = busy(i);
        match i % 7 {
            0 => c.title_progress.record("patients_treated", 20, 0),
            1 => c.title_progress.record("days_survived", 30, 0),
            _ => {}
        }
        live.health.push((c.id, (i % 21) as f32, 20.0));
        camp.colonists.push(c);
    }
    (camp, live)
}

/// A long status text, one of many.
fn busy(i: usize) -> Line {
    line!("status.foundry_settlements.test", "Carries %s sacks of wheat flour from the northern windmill to barrel %s", i % 90, i % 40)
}

#[test]
fn five_hundred_colonists_are_all_listed_and_the_packet_stays_under_the_limit() {
    let (id, _) = crate::core::research_tree::EFFECT_KEYS.iter().find(|(_, key)| *key == "CITIZEN_CAP").unwrap();
    let caps = &crate::core::research_tree::tree().effect(id).expect("the cap's research").levels;
    assert_eq!(caps.iter().map(|&v| v as usize).max(), Some(MAX_CITIZENS), "as many as research allows");
    let (camp, live) = settlement(MAX_CITIZENS, |i| format!("Brannoch Ashdown {i}"));
    let (view, targets) = build::view(&camp, Screen::Citizens, camp.owner, &live, 0).expect("the page");
    let bytes = view.encode();
    assert!(bytes.len() <= MAX_BYTES, "{} bytes", bytes.len());
    let back = View::decode(&bytes).expect("the client reads it");
    assert_eq!(back, view);
    let Body::Citizens(roster) = &back.body else { panic!("not the colonists page") };
    assert_eq!((roster.rows.len(), roster.more, targets.citizens.len()), (MAX_CITIZENS, 0, MAX_CITIZENS));
    for (row, c) in roster.rows.iter().zip(&camp.colonists) {
        assert_eq!(row.shown_name(), Txt::from(&camp.shown_name(c)));
    }
    // The last card opens the last colonist.
    let last = super::ids::Id::new(super::ids::Act::OpenCitizen, MAX_CITIZENS as u16 - 1);
    assert_eq!(build::resolve(&targets, last), Some(Click::Open(Screen::Colonist(camp.colonists[MAX_CITIZENS - 1].id))));
}

#[test]
fn names_too_long_for_the_packet_end_in_a_count_of_the_rest() {
    let (camp, live) = settlement(MAX_CITIZENS, |i| format!("{i} {}", "ä".repeat(60)));
    let (view, targets) = build::view(&camp, Screen::Citizens, camp.owner, &live, 0).expect("the page");
    let bytes = view.encode();
    assert!(bytes.len() <= MAX_BYTES, "{} bytes", bytes.len());
    assert_eq!(View::decode(&bytes), Some(view.clone()));
    let Body::Citizens(roster) = &view.body else { panic!("not the colonists page") };
    assert!(roster.more > 0 && roster.rows.len() > 100, "{} and {} more", roster.rows.len(), roster.more);
    assert_eq!(roster.rows.len() + usize::from(roster.more), MAX_CITIZENS);
    assert_eq!(targets.citizens.len(), roster.rows.len(), "a press opens who is drawn there");
    assert!(roster.rows.iter().all(|r| r.state.tip.is_none()), "the tooltips go before anybody does");
}

fn row(name: String, label: String, tip: Option<String>) -> CitizenRow {
    CitizenRow { name, title: None, job: Txt::lit("Farmer"), mood: 50, health: None, food: 80, state: Pill { label: Txt::lit(label), tone: Tone::Ink, tip: tip.map(Txt::lit) } }
}

#[test]
fn a_roster_of_odd_texts_never_passes_its_budget() {
    let size = |c: &Citizens| {
        let mut w = super::wire::Writer::default();
        c.write(&mut w);
        w.buf.len()
    };
    // Every text differs, up to the longest a string may be.
    for len in [0, 1, 40, 250, 2_000] {
        let all: Vec<_> = (0..700).map(|i| row(format!("n{i}"), format!("{i}{}", "x".repeat(len)), Some(format!("tip {i}{}", "y".repeat(len))))).collect();
        let c = Citizens::fitting(all);
        assert_eq!(c.rows.len() + usize::from(c.more), 700, "{len}");
        assert!(size(&c) <= BUDGET + 6, "{len}: {}", size(&c));
        assert!(!c.rows.is_empty() && c.rows.len() <= MAX_CITIZENS, "{len}");
    }
}

#[test]
fn a_cut_or_forged_roster_is_refused() {
    let c = Citizens::fitting(vec![row("Ada".into(), "Working".into(), Some("Digs".into())), row("Bram".into(), "Working".into(), None)]);
    let mut w = super::wire::Writer::default();
    c.write(&mut w);
    let read = |bytes: &[u8]| Citizens::read(&mut super::wire::Reader::new(bytes));
    assert_eq!(read(&w.buf), Some(c));
    for cut in 0..w.buf.len() {
        assert_eq!(read(&w.buf[..cut]), None, "cut at {cut}");
    }
    // The job of the last card names a text that isn't there.
    let mut forged = w.buf.clone();
    let at = forged.len() - (2 + 4 + 5 + 1 + 2 + 1 + 2);
    forged[at..at + 2].copy_from_slice(&[9, 9]);
    assert_eq!(read(&forged), None);
}
