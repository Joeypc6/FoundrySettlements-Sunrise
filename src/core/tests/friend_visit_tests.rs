//! #748: an idle friend takes a resting patient a meal.

use super::*;

const BED: Pos = [3, 64, 3];
const BREAD: &str = "minecraft:bread";

fn resting_patient(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    ordinary_bed(m, BED);
    replan(&mut camp, m);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    m.health.insert(camp.colonists[1].id, (4.0, 20.0));
    m.night = false;
    assert!(
        run(&mut camp, m, 2000, |c, _| c.colonists[1].asleep),
        "never bedded"
    );
    camp.colonists[0].task = None;
    camp.colonists[1].hunger = 50.0;
    let patient = camp.colonists[1].id;
    camp.colonists[0].bonds.colonists.insert(patient.0, 30);
    camp
}

fn bringing(camp: &Camp) -> bool {
    camp.colonists[0].task.as_ref().is_some_and(|t| {
        t.stages
            .iter()
            .any(|s| matches!(s.action, jobs::Action::Feed { .. }))
    })
}

#[test]
fn a_friend_brings_one_reserved_meal() {
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    stock(&mut m, BREAD, 3);
    assert!(
        run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 55.0),
        "{}",
        camp.colonists[0].status.to_english()
    );
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(total(&m, BREAD), 2);
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn a_friend_brings_a_meal_in_a_work_hour_but_does_not_stay_to_visit() {
    use crate::core::schedule::{DayPlan, HOURS, HourKind};
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    stock(&mut m, BREAD, 3);
    m.day_time = Some(6_000);
    camp.colonists[0].day_plan = DayPlan([HourKind::Work; HOURS]);
    assert!(
        run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].hunger > 55.0),
        "{}",
        camp.colonists[0].status.to_english()
    );
    run(&mut camp, &mut m, 5, |_, _| false);
    assert!(!matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { .. })));
    assert_eq!(total(&m, BREAD), 2);
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn a_stranger_brings_nothing() {
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    camp.colonists[0].bonds.colonists.clear();
    stock(&mut m, BREAD, 3);
    assert!(!run(&mut camp, &mut m, 600, |c, _| bringing(c)));
    assert_eq!(total(&m, BREAD), 3);
}

#[test]
fn an_empty_stock_reserves_nothing() {
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    assert!(!run(&mut camp, &mut m, 600, |c, _| bringing(c)));
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn drafting_the_friend_releases_the_meal() {
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    stock(&mut m, BREAD, 3);
    assert!(run(&mut camp, &mut m, 600, |c, _| bringing(c)));
    assert!(!camp.rt.reserved.is_empty());
    camp.abort(0);
    camp.colonists[0].drafted = true;
    run(&mut camp, &mut m, 200, |_, _| false);
    assert!(camp.rt.reserved.is_empty());
    assert_eq!(total(&m, BREAD), 3);
}

#[test]
fn an_unreachable_bed_releases_the_meal_and_backs_off() {
    let mut m = Mock::default();
    let mut camp = resting_patient(&mut m);
    for dx in -2..=2 {
        for dz in -2..=2 {
            m.unreachable.push([BED[0] + dx, BED[1], BED[2] + dz]);
        }
    }
    stock(&mut m, BREAD, 3);
    let patient = camp.colonists[1].id;
    assert!(run(&mut camp, &mut m, 3000, |c, _| c
        .rt
        .meal_retry
        .contains_key(&patient)));
    assert!(camp.rt.reserved.is_empty());
    assert!(!bringing(&camp));
    assert_eq!(total(&m, BREAD), 3);
}
