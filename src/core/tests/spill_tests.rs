//! Spill decals (blood and vomit blocks), TS2's food poisoning lines and the lots' quality.

use super::*;
use crate::core::body::{Damage, Kind, Side};
use crate::core::perish;
use crate::core::poison;

const BLOOD: &str = "foundry_settlements:filth_blood";
const VOMIT: &str = "foundry_settlements:filth_vomit";
const BODY: &str = "foundry_settlements:corpse";
const WOOL: &str = "minecraft:white_wool";

fn decals(m: &Mock, id: &str) -> usize {
    m.blocks.values().filter(|b| b.id() == Some(id)).count()
}

/// The levels of blood lying within two blocks of `at`.
fn pool(m: &Mock, at: [i32; 2]) -> u32 {
    m.blocks.keys().filter(|p| (p[0] - at[0]).abs() <= 2 && (p[2] - at[1]).abs() <= 2).filter_map(|p| m.filth_at(*p)).map(|(_, level)| u32::from(level)).sum()
}

fn block(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

#[test]
fn a_spill_lands_on_a_free_floor_cell_and_never_overwrites() {
    let mut m = Mock::default();
    let at = [10, 64, 10];
    m.spill(at, BODY).unwrap();
    assert_eq!(m.block(at).id(), Some(BODY), "the spot itself first");
    // Nine cells are all there is: the ninth works, the tenth is refused and nothing changes.
    for _ in 0..8 {
        m.spill(at, BODY).unwrap();
    }
    assert_eq!(decals(&m, BODY), 9);
    let before = m.blocks.clone();
    assert!(m.spill(at, BODY).is_err());
    assert_eq!(m.blocks, before);
}

#[test]
fn a_spill_needs_floor_and_only_the_body_marker_spills() {
    let mut m = Mock::default();
    assert!(m.spill([10, 64, 10], "minecraft:stone").is_err(), "only the body marker");
    assert!(m.spill([10, 64, 10], "foundry_settlements:filth").is_err(), "filth goes through add_filth");
    // Over open air (nothing below) and over lava: refused.
    assert!(m.spill([10, 80, 10], BODY).is_err());
    for x in 9..=11 {
        for z in 9..=11 {
            m.blocks.insert([x, 63, z], block("minecraft:lava"));
        }
    }
    assert!(m.spill([10, 64, 10], BODY).is_err());
    assert_eq!(decals(&m, BODY), 0);
}

#[test]
fn a_vomit_leaves_its_decal() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [20.5, 64.0, 20.5]);
    camp.colonists[0].body_rng = body::Rng::new(7);
    camp.poison_colonist(0, m.time);
    let start = m.time;
    for _ in 0..200 {
        m.time += perish::PASS;
        let now = m.time;
        camp.poison_pass(&mut m, now);
        if decals(&m, VOMIT) > 0 {
            break;
        }
    }
    assert!(decals(&m, VOMIT) > 0, "it vomited within the day");
    assert!(m.time - start < poison::DURATION, "while sick");
    assert!(camp.rt.vomits.is_empty(), "the queue is spent");
    let at = *m.blocks.iter().find(|(_, b)| b.id() == Some(VOMIT)).map(|(p, _)| p).unwrap();
    assert!((at[0] - 20).abs() <= 1 && at[1] == 64 && (at[2] - 20).abs() <= 1, "at the feet: {at:?}");
    // Rooms see it as litter a cleaner clears.
    assert!(crate::core::chores::is_litter(VOMIT, Some("minecraft:dirt")));
}

#[test]
fn a_bleeding_downed_colonist_drips_blood_at_the_spec_rate_and_cap() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (hurt, fine) = (camp.colonists[0].id, camp.colonists[1].id);
    m.pos.insert(hurt, [30.5, 64.0, 30.5]);
    m.pos.insert(fine, [40.5, 64.0, 40.5]);
    for c in &mut camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
        // Nobody tends or carries: the wound keeps bleeding.
        c.priorities = Priorities([0; WORKS]);
    }
    let torso = camp.colonists[0].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 11.0, Damage::Cut);
    camp.colonists[0].body.blood = 0.15;
    assert!(camp.colonists[0].body.bleed_rate() > 0.0);
    for _ in 0..39 {
        camp.tick(&mut m);
        m.advance();
    }
    assert_eq!(decals(&m, BLOOD), 0, "nothing before the first 40 ticks pass");
    for _ in 0..45 {
        camp.tick(&mut m);
        m.advance();
    }
    assert!(camp.colonist_downed(hurt));
    assert_eq!(pool(&m, [30, 30]), 2, "one drop per 40 ticks (at 40 and 80)");
    for _ in 0..600 {
        camp.tick(&mut m);
        m.advance();
    }
    assert_eq!((decals(&m, BLOOD), pool(&m, [30, 30])), (1, 5), "one pool, five levels deep");
    assert!(m.blocks.iter().filter(|(_, b)| b.id() == Some(BLOOD)).all(|(p, _)| p[0] <= 31 && p[0] >= 29));
    // Tended: the count restarts when it bleeds again, and the unhurt one never dripped.
    camp.colonists[0].body.tend_all(&mut body::Rng::new(1), 5, body::Medicine::Medicine, body::TendCtx::default());
    camp.tick(&mut m);
    m.advance();
    m.time += 40;
    camp.tick(&mut m);
    assert!(m.blocks.iter().all(|(p, _)| p[0] < 35), "nothing under the unhurt colonist");
}

#[test]
fn the_body_sheet_shows_the_food_poisoning_stage_and_the_town_hall_the_spoiled_count() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let now = 500_000;
    camp.rt.last_tick = Some(now);
    // The body sheet's overview says the stage while the poisoning lasts.
    let lines = |camp: &Camp| crate::core::ui::paper_tests::texts_of(&crate::core::ui::paper_tests::built(camp, screens::Screen::Colonist(id), &screens::Live::default()).0);
    let poisoned = |camp: &Camp| lines(camp).into_iter().find(|l| l.starts_with("Food poisoning"));
    assert_eq!(poisoned(&camp), None, "healthy: no line");
    camp.poison_colonist(0, now - 5000);
    let major = crate::core::poison::PStage::Major.line().to_english();
    assert_eq!(poisoned(&camp), Some(format!("Food poisoning ({major})")), "4000..20000 is the major stage");
    // Over after the day.
    camp.rt.last_tick = Some(now + 30_000);
    assert_eq!(poisoned(&camp), None);
    // The town hall's overview counts what rotted.
    let spoiled = |camp: &Camp| match crate::core::ui::build::view(camp, screens::Screen::Camp, camp.owner, &screens::Live::default(), 0).unwrap().0.body {
        crate::core::ui::view::Body::Overview(o) => o.spoiled,
        other => panic!("{other:?}"),
    };
    assert_eq!(spoiled(&camp), 0);
    camp.rt.spoiled = 6;
    assert_eq!(spoiled(&camp), 6);
}

#[test]
fn lots_read_their_quality_from_the_stacks() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    camp.plan(&m);
    stock(&mut m, WOOL, 5);
    let lots = |camp: &Camp| -> Vec<(u32, Option<u8>)> {
        let mut v: Vec<_> = camp.ledger.at(STOCK).and_then(|b| b.lots.get(WOOL)).map(|ls| ls.iter().map(|l| (l.n, l.q)).collect()).unwrap_or_default();
        v.sort();
        v
    };
    m.time += perish::PASS;
    camp.step_ledger(&mut m);
    assert_eq!(lots(&camp), vec![(5, None)], "plain stacks are Normal");
    // Two of the five are Excellent (index 4).
    m.container_q.insert(STOCK, vec![(WOOL.into(), 4, 2)]);
    m.time += perish::PASS;
    camp.step_ledger(&mut m);
    assert_eq!(lots(&camp), vec![(2, Some(4)), (3, None)]);
    // The same report again changes nothing; a report of none returns them to Normal.
    m.time += perish::PASS;
    camp.step_ledger(&mut m);
    assert_eq!(lots(&camp), vec![(2, Some(4)), (3, None)]);
    m.container_q.clear();
    m.time += perish::PASS;
    camp.step_ledger(&mut m);
    assert_eq!(lots(&camp), vec![(5, None)]);
}

#[test]
fn a_walking_bleeder_drips_too_at_the_same_rate_and_cap_and_stops_when_tended() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (hurt, fine) = (camp.colonists[0].id, camp.colonists[1].id);
    m.pos.insert(hurt, [50.5, 64.0, 50.5]);
    m.pos.insert(fine, [70.5, 64.0, 70.5]);
    for c in &mut camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
        c.priorities = Priorities([0; WORKS]);
    }
    // A cut that bleeds, blood nearly full: on its feet, not downed.
    let torso = camp.colonists[0].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 11.0, Damage::Cut);
    // #346: keep the wound untreated; no self-tend.
    assert!(camp.set_medicine_policy(hurt, crate::core::medical_policy::MedicinePolicy::NoCare));
    // Over half its blood a day: every 40 ticks drips.
    assert!(camp.colonists[0].body.bleed_rate() * 2400.0 >= 50.0);
    for _ in 0..85 {
        camp.tick(&mut m);
        m.advance();
    }
    assert!(!camp.colonist_downed(hurt), "walking, not downed");
    assert_eq!(pool(&m, [50, 50]), 2, "one drop per 40 ticks (at 40 and 80)");
    for _ in 0..600 {
        camp.tick(&mut m);
        m.advance();
    }
    assert_eq!(pool(&m, [50, 50]), 5, "one pool, five levels deep");
    assert_eq!(pool(&m, [70, 70]), 0, "the unhurt colonist leaves none");
    // Tended: the wound closes, the count is forgotten, nothing more falls.
    camp.colonists[0].body.tend_all(&mut body::Rng::new(1), 5, body::Medicine::Medicine, body::TendCtx::default());
    assert_eq!(camp.colonists[0].body.bleed_rate(), 0.0);
    for _ in 0..200 {
        camp.tick(&mut m);
        m.advance();
    }
    assert_eq!(pool(&m, [50, 50]), 5);
}
