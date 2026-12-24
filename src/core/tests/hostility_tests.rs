//! #192: hostility responses in the camp tick.

use super::*;
use crate::core::hostility::Response;

const HUT: Pos = [-12, 64, 0];

fn camp() -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.workplaces.push(Workplace { id: 1, work: Work::Farm, tier: 1, origin: HUT, rot: 0, station: HUT, upgrading: None, style: None, building: String::new() });
    (camp, m)
}

fn zombie(m: &mut Mock) {
    m.creatures.push(creature(9, "minecraft:zombie", [4.5, 64.0, 0.5], true));
}

fn kind(camp: &Camp) -> Option<TaskKind> {
    camp.colonists[0].task.as_ref().map(|t| t.kind.clone())
}

fn defending(camp: &Camp) -> bool {
    matches!(kind(camp), Some(TaskKind::Job(JobKey::Defend { target: 9 })))
}

#[test]
fn an_unarmed_civilian_attacks_by_default() {
    let (mut camp, mut m) = camp();
    zombie(&mut m);
    camp.tick(&mut m);
    assert!(defending(&camp), "{:?}", kind(&camp));
}

#[test]
fn flee_runs_to_the_hut_not_straight_away() {
    let (mut camp, mut m) = camp();
    let id = camp.colonists[0].id;
    camp.set_response(id, Some(Response::Flee));
    zombie(&mut m);
    camp.tick(&mut m);
    assert_eq!(kind(&camp), Some(TaskKind::Flee));
    assert_eq!(camp.colonists[0].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at), Some(HUT));
}

#[test]
fn ignore_carries_on_and_changing_the_response_drops_the_fight() {
    let (mut camp, mut m) = camp();
    let id = camp.colonists[0].id;
    zombie(&mut m);
    camp.tick(&mut m);
    assert!(defending(&camp));
    camp.set_default_response(Response::Ignore);
    assert!(!defending(&camp));
    camp.tick(&mut m);
    assert!(!matches!(kind(&camp), Some(TaskKind::Flee | TaskKind::Job(JobKey::Defend { .. }))), "{:?}", kind(&camp));
    camp.set_response(id, Some(Response::Attack));
    camp.tick(&mut m);
    assert!(defending(&camp), "its own choice beats the colony's: {:?}", kind(&camp));
}

#[test]
fn a_downed_colonist_stops_fighting() {
    let (mut camp, mut m) = camp();
    let id = camp.colonists[0].id;
    zombie(&mut m);
    camp.tick(&mut m);
    assert!(defending(&camp));
    camp.colonists[0].body.blood = 0.15;
    camp.update_downed(0, &mut m, 0);
    assert!(camp.rt.downed.contains(&id));
    m.advance();
    camp.tick(&mut m);
    assert!(!matches!(kind(&camp), Some(TaskKind::Flee | TaskKind::Job(JobKey::Defend { .. }))), "{:?}", kind(&camp));
}

#[test]
fn a_fleeing_colonist_sprints_only_on_sound_legs() {
    use crate::core::body::{Damage, Kind};
    let (mut camp, mut m) = camp();
    let id = camp.colonists[0].id;
    camp.set_response(id, Some(Response::Flee));
    zombie(&mut m);
    camp.tick(&mut m);
    let pos = m.pos[&id];
    camp.run_stage(0, &mut m, pos, 1);
    assert_eq!(kind(&camp), Some(TaskKind::Flee));
    assert_eq!(m.sprinting.get(&id), Some(&true));
    let leg = camp.colonists[0].body.all(Kind::Leg)[0];
    camp.colonists[0].body.hurt(leg, 18.0, Damage::Stab);
    camp.run_stage(0, &mut m, pos, 2);
    assert_eq!(m.sprinting.get(&id), Some(&false));
}
