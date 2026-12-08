//! RAIDS R5: guards and civilians during a raid.

use super::*;
use crate::core::defence;
use crate::core::raids::{Active, Member, NIGHTS_LEFT, Point};

const BED: Pos = [3, 64, 3];
const OWNER: u128 = 7;

/// A camp of `n` colonists (colonist `k` at x = `k`) with a guard hut at the centre.
fn camp(n: usize) -> (Camp, Mock) {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(n, &mut m);
    camp.workplaces.push(Workplace { id: 1, work: Work::Guard, tier: 1, origin: CENTER, rot: 0, station: [2, 64, -2], upgrading: None, style: None, building: String::new() });
    (camp, m)
}

fn hire(camp: &mut Camp, guards: &[usize]) {
    for &i in guards {
        camp.colonists[i].hired = Some(Work::Guard);
        camp.colonists[i].workplace = Some(1);
    }
}

/// A raid whose raiders stand at `at`.
fn raid(camp: &mut Camp, m: &mut Mock, at: &[Vec3]) -> Vec<u64> {
    let members: Vec<Member> = at
        .iter()
        .enumerate()
        .map(|(k, &p)| {
            let uuid = 500 + k as u128;
            m.raid.raiders.insert(uuid, ("foundry_settlements:barbarian", p));
            Member { uuid, kind: "foundry_settlements:barbarian".into(), elite: false, turned_record: None }
        })
        .collect();
    let initial = members.len() as u32;
    let handles = members.iter().map(|r| r.uuid as u64).collect();
    let points = vec![Point { spawn: [100, 64, 0], members, ..Point::default() }];
    camp.raids.active = Some(Active { initial, amount: initial, beds: 8, nights_left: NIGHTS_LEFT, points, ..Active::default() });
    handles
}

fn kind_of(camp: &Camp, i: usize) -> Option<TaskKind> {
    camp.colonists[i].task.as_ref().map(|t| t.kind.clone())
}

fn spot(camp: &Camp, i: usize) -> Option<Pos> {
    camp.colonists[i].task.as_ref().filter(|t| t.kind == TaskKind::Post).and_then(|t| t.stages.front()).map(|s| s.at)
}

fn fighting(camp: &Camp, i: usize, target: u64) -> bool {
    kind_of(camp, i) == Some(TaskKind::Job(JobKey::Defend { target }))
}

#[test]
fn roster_threats_beyond_32() {
    let (mut camp, mut m) = camp(1);
    let handles = raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0], [200.0, 64.0, 0.0]]);
    camp.tick(&mut m);
    let seen: Vec<u64> = camp.rt.threats.iter().map(|t| t.handle).collect();
    assert_eq!(seen, [handles[0]], "60 blocks from the hut counts, 200 does not");
    assert_eq!(camp.rt.defence.raiders, [handles[0]]);
}

#[test]
fn lost_guard_counts_one() {
    let (mut camp, mut m) = camp(2);
    hire(&mut camp, &[0]);
    raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0]]);
    let (guard, civilian) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.raid_lost(guard);
    assert_eq!(camp.raids.active.as_ref().map(|a| a.lost), Some(1));
    camp.raid_lost(civilian);
    assert_eq!(camp.raids.active.as_ref().map(|a| a.lost), Some(3));
}

#[test]
fn surplus_guards_double_up() {
    let (mut camp, mut m) = camp(3);
    hire(&mut camp, &[0, 1, 2]);
    // Past twice the radius no Defend job is posted: the roster alone sends them.
    let handles = raid(&mut camp, &mut m, &[[70.0, 64.0, 0.0]]);
    camp.tick(&mut m);
    assert!((0..3).all(|i| fighting(&camp, i, handles[0])), "{:?}", (0..3).map(|i| kind_of(&camp, i)).collect::<Vec<_>>());
    let key = JobKey::Defend { target: handles[0] };
    let holder = camp.rt.claims.get(&key).copied().expect("one claim");
    let other = (0..3).find(|&i| camp.colonists[i].id != holder).unwrap();
    camp.abort(other);
    assert_eq!(camp.rt.claims.get(&key), Some(&holder), "a doubled-up guard leaving keeps the holder's claim");
}

#[test]
fn guards_stay_up_for_the_whole_raid() {
    let (mut camp, mut m) = camp(2);
    hire(&mut camp, &[0]);
    block(&mut m, BED, "minecraft:red_bed");
    camp.colonists[0].asleep = true;
    m.night = true;
    // No raider near any building: the raid alone keeps the guard up.
    raid(&mut camp, &mut m, &[[300.0, 64.0, 0.0]]);
    run(&mut camp, &mut m, 45, |_, _| false);
    assert!(!camp.colonists[0].asleep);
    assert_ne!(kind_of(&camp, 0), Some(TaskKind::Sleep));
}

#[test]
fn four_nearest_alerted() {
    let (mut camp, mut m) = camp(6);
    hire(&mut camp, &[0, 1, 2, 3, 4, 5]);
    for (k, x) in [40.0, 0.0, 30.0, 10.0, 20.0, 200.0].into_iter().enumerate() {
        m.pos.insert(camp.colonists[k].id, [x, 64.0, 0.0]);
    }
    let point = [0, 64, 20];
    defence::alert(&mut camp, &m, [0, 64, 0], point, defence::TARGET_REACH);
    let mut called: Vec<usize> = (0..6).filter(|&i| camp.rt.defence.alerts.contains_key(&camp.colonists[i].id)).collect();
    assert_eq!(called, [1, 2, 3, 4]);
    defence::assign(&mut camp, &mut m);
    assert!(called.iter().all(|&i| spot(&camp, i) == Some(point)));
    assert_eq!((spot(&camp, 0), spot(&camp, 5)), (None, None));
    // Nobody beyond the reach, however few are near.
    camp.rt.defence.alerts.clear();
    defence::alert(&mut camp, &m, [0, 64, 0], point, 15);
    called = (0..6).filter(|&i| camp.rt.defence.alerts.contains_key(&camp.colonists[i].id)).collect();
    assert_eq!(called, [1, 3]);
    // The alert lapses and the post is left.
    m.time += 1200;
    defence::assign(&mut camp, &mut m);
    assert!((0..6).all(|i| spot(&camp, i).is_none()));
}

#[test]
fn civilians_shelter() {
    let (mut camp, mut m) = camp(2);
    hire(&mut camp, &[1]);
    block(&mut m, BED, "minecraft:red_bed");
    raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0]]);
    run(&mut camp, &mut m, 25, |_, _| false);
    camp.colonists[0].bed = Some(BED);
    run(&mut camp, &mut m, 25, |_, _| false);
    assert_eq!(spot(&camp, 0), Some(BED), "home, by the bed");
    assert_eq!(camp.colonists[0].status.key, "status.foundry_settlements.sheltering");
    assert_ne!(spot(&camp, 1), Some(BED), "guards don't shelter");
    // Cornered, it still fights.
    let here = m.pos[&camp.colonists[0].id];
    m.raid.raiders.get_mut(&500).unwrap().1 = [here[0] + 1.0, here[1], here[2]];
    run(&mut camp, &mut m, 25, |c, _| fighting(c, 0, 500));
    assert!(fighting(&camp, 0, 500), "{:?}", kind_of(&camp, 0));
    // The raid over, the shelter is left.
    m.raid.raiders.get_mut(&500).unwrap().1 = [60.0, 64.0, 0.0];
    run(&mut camp, &mut m, 45, |c, _| spot(c, 0) == Some(BED));
    camp.raids.active = None;
    m.raid.raiders.clear();
    camp.tick(&mut m);
    assert_ne!(kind_of(&camp, 0), Some(TaskKind::Post));
}

#[test]
fn a_holding_guard_keeps_its_post() {
    let (mut camp, mut m) = camp(1);
    hire(&mut camp, &[0]);
    crate::core::modules::set(&mut camp, 1, "stance", "hold").unwrap();
    raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0]]);
    run(&mut camp, &mut m, 45, |_, _| false);
    assert_eq!(spot(&camp, 0), Some([2, 64, -2]));
    assert_eq!(defence::rally(&mut camp, OWNER, [20, 64, 0], m.time), Some(0));
    defence::alert(&mut camp, &m, [0, 64, 0], [0, 64, 20], defence::DOOR_REACH);
    defence::assign(&mut camp, &mut m);
    assert!(camp.rt.defence.alerts.is_empty());
    assert_eq!(spot(&camp, 0), Some([2, 64, -2]));
}

#[test]
fn rally_calls_guards_for_its_time() {
    let (mut camp, mut m) = camp(2);
    hire(&mut camp, &[0]);
    let at = [25, 64, 0];
    assert_eq!(defence::rally(&mut camp, 999, at, m.time), None, "a stranger may not");
    assert_eq!(defence::rally(&mut camp, OWNER, at, m.time), Some(1));
    defence::assign(&mut camp, &mut m);
    assert_eq!((spot(&camp, 0), spot(&camp, 1)), (Some(at), None));
    m.time += defence::RALLY_TICKS;
    defence::assign(&mut camp, &mut m);
    assert_eq!((spot(&camp, 0), camp.rt.defence.rally), (None, None));
}

#[test]
fn doctors_stay_on_duty_during_raid_and_rule_overrides_it() {
    let (mut camp, mut m) = camp(2);
    let bed2 = [5, 64, 3];
    block(&mut m, BED, "minecraft:red_bed");
    block(&mut m, bed2, "minecraft:red_bed");
    stock(&mut m, "minecraft:glistering_melon_slice", 3);
    camp.colonists[0].hired = Some(Work::Doctor);
    camp.colonists[0].bed = Some(BED);
    camp.colonists[1].bed = Some(bed2);
    let leg = camp.colonists[1].body.find(crate::core::body::Kind::Leg, crate::core::body::Side::Left).unwrap();
    camp.colonists[1].body.hurt(leg, 4.0, crate::core::body::Damage::Cut);
    raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0]]);
    run(&mut camp, &mut m, 45, |_, _| false);
    assert_ne!(spot(&camp, 0), Some(BED), "doctor does not shelter by default");
    assert_eq!(spot(&camp, 1), Some(bed2), "civilian shelters by its bed");
    // The doctor actually treats the sheltering patient during the raid.
    let tended = run(&mut camp, &mut m, 3000, |c, _| c.colonists[1].body.needing_tend().is_empty());
    assert!(tended, "doctor treats patient in shelter during raid: {}", camp.colonists[0].status);
    // Owner override: when raid_doctors_shelter is on, the doctor shelters too.
    camp.rt.raid_settings.doctors_shelter = true;
    run(&mut camp, &mut m, 45, |c, _| spot(c, 0) == Some(BED));
    assert_eq!(spot(&camp, 0), Some(BED), "doctor shelters when rule is enabled");
    // Turning the rule back off releases the doctor, and when cornered the doctor still fights.
    camp.rt.raid_settings.doctors_shelter = false;
    run(&mut camp, &mut m, 5, |c, _| spot(c, 0).is_none());
    assert_eq!(spot(&camp, 0), None, "doctor leaves shelter when rule is off");
    let here = m.pos[&camp.colonists[0].id];
    m.raid.raiders.get_mut(&500).unwrap().1 = [here[0] + 1.0, here[1], here[2]];
    run(&mut camp, &mut m, 25, |c, _| fighting(c, 0, 500));
    assert!(fighting(&camp, 0, 500), "{:?}", kind_of(&camp, 0));
}

#[test]
fn doctors_only_take_patients_in_shelter_during_raid() {
    let (mut camp, mut m) = camp(3);
    let bed2 = [5, 64, 3];
    block(&mut m, BED, "minecraft:red_bed");
    block(&mut m, bed2, "minecraft:red_bed");
    stock(&mut m, "minecraft:glistering_melon_slice", 3);
    camp.colonists[0].hired = Some(Work::Doctor);
    camp.colonists[1].bed = Some(bed2);
    hire(&mut camp, &[2]);
    // Put the guard far outside the shelter and wound both colonist 1 and guard 2.
    m.pos.insert(camp.colonists[2].id, [50.0, 64.0, 0.0]);
    for i in [1, 2] {
        let leg = camp.colonists[i].body.find(crate::core::body::Kind::Leg, crate::core::body::Side::Left).unwrap();
        camp.colonists[i].body.hurt(leg, 4.0, crate::core::body::Damage::Cut);
    }
    raid(&mut camp, &mut m, &[[60.0, 64.0, 0.0]]);
    run(&mut camp, &mut m, 30, |c, _| spot(c, 1) == Some(bed2));
    camp.plan(&m);
    let p1 = camp.colonists[1].id.0;
    let p2 = camp.colonists[2].id.0;
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: p1 }), "patient in shelter is offered");
    assert!(!camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: p2 }), "guard outside shelter is not offered during raid");
}

#[test]
fn a_guard_told_to_ignore_is_not_called_to_the_raid() {
    let (mut camp, mut m) = camp(2);
    hire(&mut camp, &[0, 1]);
    let quiet = camp.colonists[1].id;
    camp.set_response(quiet, Some(crate::core::hostility::Response::Ignore));
    let handles = raid(&mut camp, &mut m, &[[70.0, 64.0, 0.0]]);
    camp.tick(&mut m);
    assert!(fighting(&camp, 0, handles[0]), "{:?}", kind_of(&camp, 0));
    assert!(!fighting(&camp, 1, handles[0]), "{:?}", kind_of(&camp, 1));
}
