//! INSP (#872, #873): who is inspired, for how long, and what each of the seven inspirations does.

use super::*;
use crate::core::garments::{Garment, Quality};
use crate::core::inspirations::{self as insp, FRENZY, HIGH_MOOD, Inspiration, Kind, TOP_MOOD, weight};
use crate::core::jobs::{Action, Stage};
use crate::core::people::Trait;
use crate::core::ranged::loose;
use crate::core::timing::{INSPIRATION, MC_DAY, WAKE_LEAD};
use crate::core::traders::{self, Terms};
use crate::core::weapon_profiles::AccuracyPoint;

const NOW: u64 = 100_000;
const SHIRT: &str = "foundry_settlements:wool_shirt";

/// One colonist good at everything, in full mood.
fn ready() -> (Camp, Mock) {
    let mut m = Mock { time: NOW, ..Mock::default() };
    let mut camp = camp_with(1, &mut m);
    camp.rt.last_tick = Some(NOW);
    let c = &mut camp.colonists[0];
    for w in Work::ALL {
        c.set_skill(w, 5);
        c.priorities.0[w.index()] = 3;
    }
    c.mood = 100;
    (camp, m)
}

fn inspired(kind: Kind) -> (Camp, Mock) {
    let (mut camp, m) = ready();
    assert!(camp.inspire(0, kind, NOW), "{kind:?}");
    (camp, m)
}

fn notes(camp: &Camp) -> String {
    camp.rt.jail.notes.iter().map(|n| n.to_english()).collect::<Vec<_>>().join(" | ")
}

#[test]
fn only_a_high_mood_inspires_and_a_top_one_every_three_days() {
    assert_eq!(insp::mean_days(HIGH_MOOD - 1), None);
    assert_eq!(insp::chance(HIGH_MOOD - 1, MC_DAY), 0.0);
    assert_eq!(insp::mean_days(HIGH_MOOD), Some(12.0));
    assert_eq!(insp::mean_days(TOP_MOOD), Some(3.0));
    assert_eq!(insp::mean_days(100), Some(3.0));
    assert!((3.0..=5.0).contains(&insp::mean_days(80).unwrap()));

    for (mood, expected) in [(100, true), (HIGH_MOOD - 1, false)] {
        let (mut camp, m) = ready();
        camp.colonists[0].mood = mood;
        let got = (0..2_000).any(|k| {
            camp.inspiration_pass(&m, NOW + k * 200);
            camp.colonists[0].inspiration.is_some()
        });
        assert_eq!(got, expected, "mood {mood}");
    }
}

#[test]
fn the_pass_inspires_at_the_mean_rate() {
    let (mut camp, m) = ready();
    let passes = 60_000u64;
    let mut hits = 0;
    for k in 0..passes {
        camp.inspiration_pass(&m, NOW + k * 200);
        hits += u32::from(camp.colonists[0].inspiration.take().is_some());
        camp.rt.jail.notes.clear();
    }
    let days = passes as f32 * 200.0 / MC_DAY as f32 / hits as f32;
    assert!((2.4..=3.6).contains(&days), "one in {days} days");
}

#[test]
fn nobody_asleep_sick_broken_or_held_is_inspired() {
    let blocked: [fn(&mut Camp, &mut Mock); 4] = [
        |c, _| c.colonists[0].asleep = true,
        |c, _| c.colonists[0].sick = true,
        |c, m| assert!(c.start_break(0, m, crate::core::mind::BreakKind::SadWander, crate::core::mind::Tier::Minor, None, crate::core::mind::Cause::Debug, NOW)),
        |_, m| m.pos.clear(),
    ];
    for block in blocked {
        let (mut camp, mut m) = ready();
        block(&mut camp, &mut m);
        for k in 0..3_000 {
            camp.inspiration_pass(&m, NOW + k * 200);
        }
        assert_eq!(camp.colonists[0].inspiration, None);
    }
}

#[test]
fn a_colonist_only_gets_what_it_can_use() {
    let (mut camp, _) = ready();
    let c = &mut camp.colonists[0];
    assert!(Kind::ALL.into_iter().all(|k| weight(c, k, NOW) > 0));

    for (kind, works) in [
        (Kind::InspiredRecruitment, &[Work::Warden][..]),
        (Kind::InspiredTaming, &[Work::Ranch]),
        (Kind::InspiredCreativity, &[Work::Art, Work::Tailor]),
        (Kind::ShootFrenzy, &[Work::Guard, Work::Hunt]),
    ] {
        works.iter().for_each(|w| c.priorities.0[w.index()] = 0);
        assert_eq!(weight(c, kind, NOW), 0, "{kind:?} without the work");
        c.hired = Some(works[0]);
        assert!(weight(c, kind, NOW) > 0, "{kind:?} hired");
        c.hired = None;
        works.iter().for_each(|w| c.priorities.0[w.index()] = 3);
    }
    c.set_skill(Work::Warden, 2);
    assert_eq!(weight(c, Kind::InspiredRecruitment, NOW), 0, "unskilled");
    c.set_skill(Work::Warden, 5);
    c.traits.push(Trait::Brawler);
    assert_eq!(weight(c, Kind::ShootFrenzy, NOW), 0);
    c.traits.clear();
    c.child_until = Some(NOW + 1);
    assert!(Kind::ALL.into_iter().all(|k| weight(c, k, NOW) == 0), "a child");
    c.child_until = None;

    c.priorities = Priorities([0; WORKS]);
    for seed in 0..200 {
        let kind = insp::pick(c, NOW, seed).unwrap();
        assert!(matches!(kind, Kind::InspiredTrade | Kind::GoFrenzy), "{kind:?}");
    }
    c.child_until = Some(NOW + 1);
    assert_eq!(insp::pick(c, NOW, 1), None);
    assert!(!camp.inspire(0, Kind::WorkFrenzy, NOW));
}

#[test]
fn every_kind_is_picked_sooner_or_later() {
    let (camp, _) = ready();
    let mut seen: Vec<Kind> = (0..500).filter_map(|s| insp::pick(&camp.colonists[0], NOW, s)).collect();
    seen.sort_by_key(|k| *k as u8);
    seen.dedup();
    assert_eq!(seen, Kind::ALL);
    assert!(Kind::ALL.into_iter().all(|k| Kind::parse(k.word()) == Some(k)));
}

#[test]
fn it_lasts_two_to_three_days_and_tells_the_settlement() {
    let (mut camp, m) = inspired(Kind::WorkFrenzy);
    let until = camp.colonists[0].inspiration.unwrap().until;
    assert!((NOW + INSPIRATION.min..=NOW + INSPIRATION.max).contains(&until));
    assert!(notes(&camp).contains("C0 is inspired: work frenzy."), "{}", notes(&camp));
    let entry = camp.trade.events.log.last().unwrap();
    assert_eq!((entry.at, entry.kind), (NOW, crate::core::event_registry::LetterKind::Good));

    camp.colonists[0].mood = 0;
    camp.inspiration_pass(&m, until - 1);
    assert!(camp.colonists[0].inspired(Kind::WorkFrenzy, until - 1));
    assert!(!camp.colonists[0].inspired(Kind::WorkFrenzy, until), "over on time, whenever the pass comes");
    camp.inspiration_pass(&m, until);
    assert_eq!(camp.colonists[0].inspiration, None);
    assert!(notes(&camp).contains("C0 is no longer inspired"));
}

#[test]
fn it_waits_while_the_settlement_is_paused_and_a_slept_night_counts() {
    let (mut camp, _) = inspired(Kind::GoFrenzy);
    let until = camp.colonists[0].inspiration.unwrap().until;
    camp.set_running(false, NOW);
    camp.tick_paused(NOW + 90_000);
    camp.set_running(true, NOW + 100_000);
    let later = NOW + 100_000;
    assert_eq!(camp.colonists[0].inspiration.unwrap().until, until + 100_000);

    camp.skip_night(10_000, later, 0);
    assert_eq!(camp.colonists[0].inspiration.unwrap().until, until + 90_000);
    camp.colonists[0].inspiration.as_mut().unwrap().until = later + 3_000;
    camp.skip_night(10_000, later, 0);
    assert_eq!(camp.colonists[0].inspiration.unwrap().until, later + WAKE_LEAD, "not gone overnight");
}

#[test]
fn it_is_saved_and_old_saves_load() {
    let (camp, _) = inspired(Kind::InspiredTaming);
    let mut json = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back.colonists[0].inspiration, camp.colonists[0].inspiration);
    let old = json["colonists"][0].as_object_mut().unwrap();
    assert!(old.remove("inspiration").is_some());
    let back: Camp = serde_json::from_value(json).unwrap();
    assert_eq!(back.colonists[0].inspiration, None);
}

#[test]
fn a_mental_break_ends_it() {
    let (mut camp, mut m) = inspired(Kind::WorkFrenzy);
    camp.start_break(0, &mut m, crate::core::mind::BreakKind::SadWander, crate::core::mind::Tier::Minor, None, crate::core::mind::Cause::Debug, NOW);
    assert_eq!(camp.colonists[0].inspiration, None);
}

#[test]
fn creativity_lifts_the_next_garment_two_steps() {
    let make = |now: u64, inspire: bool| {
        let (mut camp, mut m) = ready();
        if inspire {
            assert!(camp.inspire(0, Kind::InspiredCreativity, NOW));
        }
        let who = camp.colonists[0].id;
        add(m.cargo.entry(who).or_default(), SHIRT, 1);
        camp.garment_crafted(0, &mut m, SHIRT, now);
        (camp.wardrobe.last().map(|g: &Garment| g.quality).unwrap(), camp.colonists[0].inspiration.is_some())
    };
    for now in NOW..NOW + 100 {
        let (plain, _) = make(now, false);
        let (better, left) = make(now, true);
        assert_eq!(better, Quality::from_index(i32::from(plain.index()) + 2));
        assert!(!left, "used up");
    }
}

#[test]
fn a_refused_stack_keeps_the_creativity() {
    let (mut camp, mut m) = inspired(Kind::InspiredCreativity);
    let who = camp.colonists[0].id;
    camp.colonists[0].set_skill(Work::Tailor, 10);
    m.cargo.remove(&who);
    camp.garment_crafted(0, &mut m, SHIRT, NOW);
    assert_eq!(camp.wardrobe.last().unwrap().quality, Quality::Normal);
    assert!(camp.colonists[0].inspired(Kind::InspiredCreativity, NOW));
}

#[test]
fn inspired_terms_are_a_tenth_better_and_never_a_money_loop() {
    let (plain, better) = (Terms::from(1), Terms { level: 1, inspired: true });
    assert!((better.mult() / plain.mult() - 1.1).abs() < 1e-9);
    assert_eq!(traders::sell_price("minecraft:diamond", 100, better), traders::sell_price("minecraft:diamond", 110, plain));
    assert!(traders::buy_price("minecraft:diamond", 100, better) < traders::buy_price("minecraft:diamond", 100, plain));
    let best = Terms { level: 10, inspired: true };
    for k in traders::Kind::ALL {
        for o in traders::make_offers(k, 12_345) {
            assert!(traders::sell_price(&o.item, o.lot, best) <= traders::buy_price(&o.item, o.lot, best), "{}", o.item);
        }
    }
}

#[test]
fn a_sick_trader_makes_no_deal() {
    let (mut camp, _) = inspired(Kind::InspiredTrade);
    assert!(camp.trade_terms().inspired);
    camp.colonists[0].sick = true;
    assert!(!camp.trade_terms().inspired);
    camp.colonists[0].sick = false;
    assert!(camp.trade_terms().inspired);
}

#[test]
fn a_work_frenzy_works_and_a_go_frenzy_walks_half_again_as_fast() {
    let (mut camp, mut m) = ready();
    let id = camp.colonists[0].id;
    let speed = |camp: &Camp, m: &mut Mock| {
        camp.apply_body_speed(0, m, NOW);
        m.speeds[&id]
    };
    let before = speed(&camp, &mut m);
    camp.inspire(0, Kind::WorkFrenzy, NOW);
    assert_eq!(speed(&camp, &mut m), before);
    camp.inspire(0, Kind::GoFrenzy, NOW);
    assert!((speed(&camp, &mut m) / before - FRENZY).abs() < 1e-5);

    let sleep = Action::Sleep { bed: [1, 64, 1] };
    let hit = Action::Attack { target: 1 };
    let work = |kind: Option<Kind>, action: &Action| {
        let (mut camp, m) = ready();
        if let Some(kind) = kind {
            camp.inspire(0, kind, NOW);
        }
        let stage = Stage::timed([1, 64, 1], action.clone(), 20);
        camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::Plant { pos: [1, 64, 1] }), vec![stage.clone()], vec![], NOW));
        camp.stage_speed(0, &m, &stage, NOW)
    };
    assert!((work(Some(Kind::WorkFrenzy), &sleep) / work(None, &sleep) - FRENZY).abs() < 1e-5);
    assert_eq!(work(Some(Kind::GoFrenzy), &sleep), work(None, &sleep));
    assert_eq!(work(Some(Kind::WorkFrenzy), &hit), work(None, &hit), "no faster blows");
}

#[test]
fn a_taken_colonist_loses_it() {
    let (mut camp, _) = inspired(Kind::GoFrenzy);
    crate::core::kidnap::slim(&mut camp.colonists[0]);
    assert_eq!(camp.colonists[0].inspiration, None);
}

#[test]
fn the_events_tab_names_who_is_inspired_and_to_what() {
    let (camp, _) = inspired(Kind::GoFrenzy);
    let entry = camp.trade.events.log.last().unwrap();
    let shown = format!("{:?}", crate::core::ui::event_log::text(entry));
    assert!(shown.contains(camp.colonists[0].name.as_str()) && shown.contains("inspiration.foundry_settlements.go"), "{shown}");
    let saved = serde_json::to_string(entry).unwrap();
    assert_eq!(&serde_json::from_str::<crate::core::event_log::Entry>(&saved).unwrap(), entry);
    let old = r#"{"key":"message.foundry_settlements.x","fallback":"x"}"#;
    assert!(serde_json::from_str::<crate::core::event_log::Letter>(old).unwrap().args.is_empty());
}

#[test]
fn a_shoot_frenzy_loses_fewer_shots() {
    let curve = [AccuracyPoint { distance: 0.0, chance: 0.4 }];
    let lost = |steady: f64| {
        let flat = loose([0.0, 65.0, 0.0], [10.0, 65.0, 0.0], 1.6, 0.0, &[], 1.0, 0)[1];
        (0..2_000u64).filter(|&s| loose([0.0, 65.0, 0.0], [10.0, 65.0, 0.0], 1.6, 0.0, &curve, steady, s)[1] > flat + 0.05).count() as f32 / 2_000.0
    };
    assert!((lost(1.0) - 0.6).abs() < 0.05, "{}", lost(1.0));
    assert!((lost(f64::from(FRENZY)) - 0.4).abs() < 0.05, "{}", lost(f64::from(FRENZY)));
}

#[test]
fn the_sheet_shows_what_a_colonist_is_inspired_to() {
    let (camp, _) = inspired(Kind::ShootFrenzy);
    let x: Inspiration = camp.colonists[0].inspiration.unwrap();
    assert_eq!(x.hours_left(x.until - 1), 1);
    let screen = crate::core::screens::Screen::Colonist(camp.colonists[0].id);
    let (view, _) = crate::core::ui::build::view(&camp, screen, 7, &Default::default(), 0).unwrap();
    assert!(format!("{view:?}").contains("body_inspired"));
}
