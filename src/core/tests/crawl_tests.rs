//! Crawling in the camp (the colony sim 1.5): the legless are down and drag themselves to a bed when left
//! alone, away from danger at once, never to work; a fitted leg stands them up.

use super::*;
use crate::core::body::{Kind, Side};
use crate::core::body_debug::{Want, parse_state};
use crate::core::crawl::{self, WAIT_TICKS};

const CRAWL: u8 = 7;
const LIE: u8 = 3;
const BED: Pos = [8, 64, 0];

fn bed(m: &mut Mock, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
    m.blocks.insert([at[0], at[1], at[2] + 1], BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
}

fn lose(camp: &mut Camp, m: &mut Mock, i: usize, kind: Kind) {
    for side in [Side::Left, Side::Right] {
        let now = m.time;
        camp.debug_set_part(i, m, kind, Some(side), Want::Missing, now).expect("part");
    }
}

/// The walk order for 0.6 blocks a second times colonist 0's manipulation.
fn reference_pace(camp: &Camp) -> f64 {
    crawl::walk_modifier(0.6 * camp.colonists[0].capacities().manipulation)
}

/// One legless colonist, nobody to help, a bed eight blocks off.
fn alone(m: &mut Mock) -> (Camp, ColonistId) {
    let mut camp = camp_with(1, m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    bed(m, BED);
    lose(&mut camp, m, 0, Kind::Leg);
    (camp, id)
}

#[test]
fn the_legless_are_down_wait_for_help_then_crawl_to_bed() {
    let mut m = Mock::default();
    let (mut camp, id) = alone(&mut m);
    assert!(camp.colonist_downed(id), "at once");
    // #346: keep the wound untreated; no self-tend.
    assert!(camp.set_medicine_policy(id, crate::core::medical_policy::MedicinePolicy::NoCare));
    stock(&mut m, "minecraft:oak_log", 4);
    for _ in 0..WAIT_TICKS {
        camp.tick(&mut m);
        assert!(!camp.colonist_crawling(id), "waits for help first");
        assert!(camp.colonists[0].task.is_none(), "the downed do no work");
        m.advance();
    }
    assert_eq!(m.poses.get(&id), Some(&LIE));
    assert!(run(&mut camp, &mut m, 100, |c, _| c.colonist_crawling(id)), "{}", camp.colonists[0].status.to_english());
    assert_eq!(m.poses.get(&id), Some(&CRAWL));
    assert_eq!(camp.colonists[0].status.to_english(), "Crawling");
    assert_eq!(m.bodies_down.get(&id), Some(&(true, true)), "low box, no jumping");
    assert_eq!(m.speeds.get(&id), Some(&1.0));
    let pace = m.walk_speeds[&id];
    assert!((pace - reference_pace(&camp)).abs() < 1e-6 && pace < 0.3, "{pace}: well under a walk's {}", crate::core::camp::SPEED);
    assert!(camp.colonists[0].task.is_none());
    assert!(run(&mut camp, &mut m, 500, |c, _| c.colonists[0].asleep), "{}", camp.colonists[0].status.to_english());
    assert_eq!(m.laid, vec![(id, BED)]);
    assert!(!camp.colonist_crawling(id));
    assert!(camp.colonist_downed(id), "in bed, still down");
    assert_eq!(m.bodies_down.get(&id), Some(&(false, false)));
}

#[test]
fn one_arm_crawls_half_as_fast_and_no_arm_not_at_all() {
    let mut m = Mock::default();
    let (mut camp, id) = alone(&mut m);
    camp.debug_set_part(0, &mut m, Kind::Arm, Some(Side::Left), Want::Missing, 0).unwrap();
    assert!(run(&mut camp, &mut m, 600, |c, _| c.colonist_crawling(id)));
    assert!((m.walk_speeds[&id] - reference_pace(&camp)).abs() < 1e-6);
    assert!(camp.colonists[0].capacities().manipulation < 0.55);
    let now = m.time;
    camp.debug_set_part(0, &mut m, Kind::Arm, Some(Side::Right), Want::Missing, now).unwrap();
    assert!(!run(&mut camp, &mut m, 100, |c, _| c.colonist_crawling(id)));
    assert_eq!(m.poses.get(&id), Some(&LIE));
    assert_eq!(m.speeds.get(&id), Some(&0.0));
}

#[test]
fn the_unconscious_stay_where_they_fell() {
    let mut m = Mock::default();
    let (mut camp, id) = alone(&mut m);
    camp.colonists[0].body.blood = 0.15;
    assert!(!run(&mut camp, &mut m, WAIT_TICKS + 200, |c, _| c.colonist_crawling(id)));
    assert!(m.laid.is_empty());
}

#[test]
fn they_hold_still_for_a_rescuer() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    bed(&mut m, BED);
    lose(&mut camp, &mut m, 1, Kind::Leg);
    for _ in 0..2000 {
        camp.tick(&mut m);
        assert!(!camp.colonist_crawling(patient), "someone came");
        m.advance();
    }
    assert_eq!(m.laid, vec![(patient, BED)], "carried as before");
}

#[test]
fn away_from_a_monster_or_a_fire_at_once() {
    for fire in [false, true] {
        let mut m = Mock::default();
        let (mut camp, id) = alone(&mut m);
        if fire {
            m.blocks.insert([1, 64, 0], BlockView::Block { id: "minecraft:fire".into(), mature: false });
        } else {
            camp.rt.threats = vec![Creature { handle: 9, kind: "minecraft:zombie".into(), pos: [3.0, 64.0, 0.0], hostile: true, can_breed: false, woolly: false, ..Default::default() }];
        }
        let pos = m.pos[&id];
        camp.crawl_step(0, &mut m, pos, 1);
        assert!(camp.colonist_crawling(id), "no waiting from danger (fire {fire})");
        assert!(m.target[&id][0] < pos[0] as i32, "heads away: {:?}", m.target[&id]);
        // Danger past: the wait for help starts over only from when they went down.
        m.blocks.remove(&[1, 64, 0]);
        camp.rt.threats.clear();
        camp.crawl_step(0, &mut m, pos, 2);
        assert!(!camp.colonist_crawling(id));
        assert!(!m.target.contains_key(&id));
    }
}

#[test]
fn a_way_they_cannot_go_is_given_up_for_a_while() {
    let mut m = Mock::default();
    let (mut camp, id) = alone(&mut m);
    m.unreachable.push(BED);
    assert!(run(&mut camp, &mut m, 600, |c, _| c.colonist_crawling(id)));
    assert!(run(&mut camp, &mut m, crawl::STUCK_TICKS + 20, |c, _| !c.colonist_crawling(id)));
    assert_eq!(m.poses.get(&id), Some(&LIE));
    assert!(!run(&mut camp, &mut m, crawl::RETRY_TICKS - 50, |c, _| c.colonist_crawling(id)));
    assert!(run(&mut camp, &mut m, 100, |c, _| c.colonist_crawling(id)), "tries again");
}

#[test]
fn a_peg_leg_stands_them_up_at_once() {
    let mut m = Mock::default();
    let (mut camp, id) = alone(&mut m);
    assert!(run(&mut camp, &mut m, 600, |c, _| c.colonist_crawling(id)));
    let peg = parse_state("peg").unwrap();
    let now = m.time;
    camp.debug_set_part(0, &mut m, Kind::Leg, Some(Side::Left), peg, now).unwrap();
    assert!(!camp.colonist_downed(id));
    assert!(!camp.colonist_crawling(id));
    assert_eq!(m.poses.get(&id), Some(&0));
    assert_eq!(m.bodies_down.get(&id), Some(&(false, false)));
    // One peg, one stump: Moving 30 %, walking at that share of a healthy pace.
    assert!((m.speeds[&id] - 0.3).abs() < 0.01, "{}", m.speeds[&id]);
    assert!(!m.target.contains_key(&id), "the crawl's walk order is gone");
}

#[test]
fn moving_of_fifteen_percent_or_less_is_down() {
    let mut b = crate::core::body::Body::new();
    let spine = b.find(Kind::Spine, Side::Center).unwrap();
    b.parts[spine].scar = 0.86;
    assert!(crate::core::downed::status(&b).is, "{}", b.capacities().moving);
    b.parts[spine].scar = 0.8;
    assert!(!crate::core::downed::status_with(&b, true).is, "{}: up at once above it", b.capacities().moving);
}
