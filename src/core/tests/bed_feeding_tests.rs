//! A downed colonist in bed is brought their meals (`core/bed_feeding.rs`).

use super::*;
use crate::core::bed_feeding::NO_FOOD_NOTE;
use crate::core::body::{Damage, Kind, Side};
use crate::core::camp::{STARVING, STORE_RETRY};
use crate::core::perish::Lot;

const BED: Pos = [3, 64, 3];

/// Two colonists, C0 the doctor, C1 downed (no legs), asleep in a bed and hungry.
fn patient_in_bed(m: &mut Mock) -> Camp {
    patient_among(2, m)
}

fn patient_among(n: usize, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    m.blocks.insert(BED, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
    m.blocks.insert([BED[0], BED[1], BED[2] + 1], BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[1].body.find(Kind::Leg, side).unwrap();
        camp.colonists[1].body.hurt(leg, 1000.0, Damage::Cut);
    }
    camp.update_downed(1, m, 0);
    assert!(run(&mut camp, m, 2000, |c, m| !m.laid.is_empty() && c.colonists[1].asleep), "never bedded");
    camp.colonists[1].hunger = 25.0;
    camp
}

#[test]
fn a_hungry_patient_in_bed_is_fed_from_stock() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    let patient = camp.colonists[1].id;
    stock(&mut m, "minecraft:bread", 3);
    let mut fed_by_doctor = false;
    let fed = {
        let mut done = false;
        for _ in 0..2000 {
            camp.tick(&mut m);
            fed_by_doctor |= matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::FeedPatient { patient: p })) if *p == patient.0);
            if camp.colonists[1].hunger > 35.0 {
                done = true;
                break;
            }
            m.advance();
        }
        done
    };
    assert!(fed, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert!(fed_by_doctor);
    assert!(camp.colonists[1].asleep, "ate in bed");
    assert_eq!(total(&m, "minecraft:bread"), 2);
}

#[test]
fn a_prepared_meal_is_preferred_over_raw_stock() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    stock(&mut m, "minecraft:carrot", 4);
    stock(&mut m, "minecraft:cooked_cod", 2);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 35.0));
    assert_eq!(total(&m, "minecraft:cooked_cod"), 1);
    assert_eq!(total(&m, "minecraft:carrot"), 4);
}

#[test]
fn rotten_food_is_not_brought() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    stock(&mut m, "minecraft:cooked_beef", 2);
    stock(&mut m, "minecraft:carrot", 2);
    let now = m.time;
    camp.ledger.put(STOCK, "minecraft:cooked_beef", vec![Lot { rot: 1.0, ..Lot::fresh(2, now, 0) }], now);
    for _ in 0..2000 {
        // No ledger pass: it would remove the spoiled lot itself.
        camp.rt.last_ledger = Some(m.time);
        camp.tick(&mut m);
        if camp.colonists[1].hunger > 30.0 {
            break;
        }
        m.advance();
    }
    assert!(camp.colonists[1].hunger > 30.0, "fed the carrot");
    assert_eq!(total(&m, "minecraft:cooked_beef"), 2);
    assert_eq!(total(&m, "minecraft:carrot"), 1);
}

#[test]
fn with_no_food_the_reason_is_shown_and_the_camp_told_once() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    camp.rt.jail.notes.clear();
    let note = "message.foundry_settlements.patient_no_food";
    let mut notes = 0;
    let mut on_feeder = false;
    let start = m.time;
    while m.time < start + NO_FOOD_NOTE * 3 {
        camp.colonists[0].hunger = 100.0;
        camp.tick(&mut m);
        notes += camp.rt.jail.notes.drain(..).filter(|l| l.key == note).count();
        on_feeder |= camp.colonists[0].status.to_english() == "No food for C1";
        m.advance();
    }
    assert!(on_feeder, "{}", camp.colonists[0].status.to_english());
    assert_eq!(camp.colonists[1].status.to_english(), "Hungry in bed: no food");
    assert_eq!(notes, 1);
}

#[test]
fn a_patient_who_can_walk_feeds_themselves() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    stock(&mut m, "minecraft:bread", 2);
    camp.colonists[1].sick = true;
    camp.colonists[1].hunger = 5.0;
    for _ in 0..600 {
        camp.tick(&mut m);
        assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::FeedPatient { .. })));
        if m.eaten == 1 {
            break;
        }
        m.advance();
    }
    assert_eq!(m.eaten, 1);
    assert!(camp.colonists[1].hunger > 15.0);
}

/// With no doctor, someone with free time brings it; a rescue still comes first.
#[test]
fn with_no_doctor_an_idle_colonist_brings_it() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    camp.colonists[0].priorities.set(Work::Doctor, 0);
    stock(&mut m, "minecraft:bread", 1);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 35.0));
}

/// PC game 1639: the feeder had lately failed to walk to the only food chest (a haul into it), and the
/// camp said it had no food.
#[test]
fn a_failed_walk_to_the_only_food_chest_does_not_mean_no_food() {
    let mut m = Mock::default();
    let mut camp = patient_in_bed(&mut m);
    camp.colonists[0].hunger = 100.0;
    stock(&mut m, "minecraft:carrot", 4);
    stock(&mut m, "minecraft:cooked_cod", 2);
    camp.rt.no_path.insert((camp.colonists[0].id, STOCK), m.time + STORE_RETRY);
    let mut said_none = false;
    let mut fed = false;
    for _ in 0..2000 {
        camp.tick(&mut m);
        said_none |= camp.colonists[1].status.to_english() == "Hungry in bed: no food";
        if camp.colonists[1].hunger > 35.0 {
            fed = true;
            break;
        }
        m.advance();
    }
    assert!(!said_none, "the chest holds food");
    assert!(fed, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert_eq!(total(&m, "minecraft:cooked_cod"), 1);
}

/// A doctor who cannot get to the food leaves it to someone who has not failed to.
#[test]
fn a_feeder_who_can_get_to_the_food_goes_first() {
    let mut m = Mock::default();
    let mut camp = patient_among(3, &mut m);
    stock(&mut m, "minecraft:bread", 1);
    let (doctor, other) = (camp.colonists[0].id, camp.colonists[2].id);
    camp.rt.no_path.insert((doctor, STOCK), m.time + STORE_RETRY);
    let patient = camp.colonists[1].id;
    for i in [0, 2] {
        camp.colonists[i].hunger = 100.0;
    }
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.rt.claims.contains_key(&JobKey::FeedPatient { patient: patient.0 })));
    assert_eq!(camp.rt.claims[&JobKey::FeedPatient { patient: patient.0 }], other);
}

/// C0 the doctor, C1 downed (no legs) on the ground and hungry; `bed` adds a bed to carry them to.
fn patient_on_ground(m: &mut Mock, bed: bool) -> Camp {
    let mut camp = camp_with(2, m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    if bed {
        m.blocks.insert(BED, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
        m.blocks.insert([BED[0], BED[1], BED[2] + 1], BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
    }
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[1].body.find(Kind::Leg, side).unwrap();
        camp.colonists[1].body.hurt(leg, 1000.0, Damage::Cut);
    }
    camp.update_downed(1, m, 0);
    camp.colonists[1].hunger = 25.0;
    camp
}

#[test]
fn with_no_bed_a_downed_colonist_is_fed_on_the_ground() {
    let mut m = Mock::default();
    let mut camp = patient_on_ground(&mut m, false);
    stock(&mut m, "minecraft:bread", 3);
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 35.0), "{}", camp.colonists[0].status.to_english());
    assert!(!camp.colonists[1].asleep, "still on the ground");
    assert!(m.laid.is_empty());
    assert_eq!(total(&m, "minecraft:bread"), 2);
}

#[test]
fn a_rescue_comes_before_a_meal_on_the_ground() {
    let mut m = Mock::default();
    let mut camp = patient_on_ground(&mut m, true);
    stock(&mut m, "minecraft:bread", 3);
    for _ in 0..2000 {
        camp.tick(&mut m);
        if camp.colonists[1].asleep {
            break;
        }
        assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::FeedPatient { .. })), "fed before the rescue");
        m.advance();
    }
    assert!(camp.colonists[1].asleep, "never bedded");
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 35.0), "fed in bed afterwards");
}

#[test]
fn a_starving_colonist_on_the_ground_is_fed_even_with_a_rescue_possible() {
    let mut m = Mock::default();
    let mut camp = patient_on_ground(&mut m, true);
    camp.tick(&mut m); // finds the bed
    assert!(!camp.needs_feeding(&m, 1), "hungry only: the rescue first");
    camp.colonists[1].hunger = STARVING - 1.0;
    assert!(camp.needs_feeding(&m, 1));
    // On someone's shoulders they are not fed.
    let (patient, carrier) = (camp.colonists[1].id, camp.colonists[0].id);
    camp.rt.carrying.push((patient, carrier));
    assert!(!camp.needs_feeding(&m, 1));
}

#[test]
fn with_no_food_the_ground_patient_says_so() {
    let mut m = Mock::default();
    let mut camp = patient_on_ground(&mut m, false);
    camp.rt.jail.notes.clear();
    let note = "message.foundry_settlements.patient_no_food_ground";
    let mut notes = 0;
    let start = m.time;
    while m.time < start + NO_FOOD_NOTE * 3 {
        camp.colonists[0].hunger = 100.0;
        camp.tick(&mut m);
        notes += camp.rt.jail.notes.drain(..).filter(|l| l.key == note).count();
        m.advance();
    }
    assert_eq!(camp.colonists[1].status.to_english(), "Hungry on the ground: no food");
    assert_eq!(notes, 1);
}
