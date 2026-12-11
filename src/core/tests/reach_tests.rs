//! #670: fights only against monsters a colonist can reach, and lost chases end.

use super::*;

fn guard_camp(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    camp.colonists[0].priorities.set(Work::Guard, 1);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    camp
}

fn fighting_any(camp: &Camp) -> bool {
    camp.colonists.iter().any(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Defend { .. }))))
}

fn fleeing_any(camp: &Camp) -> bool {
    camp.colonists.iter().any(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Flee)))
}

#[test]
fn a_skeleton_in_a_closed_cave_below_is_ignored() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.walk_below = Some(60);
    m.creatures.push(creature(9, "minecraft:skeleton", [1.5, 59.0, 3.5], true));
    let acted = run(&mut camp, &mut m, 400, |c, _| fighting_any(c) || fleeing_any(c));
    assert!(!acted, "nobody fights or flees: {:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert!(camp.rt.reach.harmless.contains(&9));
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Defend { .. })), "no fight on the board");
}

#[test]
fn the_same_cave_with_a_stair_is_fought() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.creatures.push(creature(9, "minecraft:skeleton", [1.5, 59.0, 3.5], true));
    let fought = run(&mut camp, &mut m, 400, |c, _| fighting_any(c));
    assert!(fought, "a way down means a fight");
    assert!(camp.rt.board.is_empty() || !camp.rt.reach.blocked.contains(&9));
}

#[test]
fn a_shooter_that_cannot_be_reached_still_sends_melee_colonists_to_cover() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    camp.colonists[1].priorities.set(Work::Guard, 1);
    m.walk_below = Some(62);
    m.creatures.push(creature(9, "minecraft:skeleton", [2.5, 60.0, 3.5], true));
    let victim = camp.colonists[1].id;
    camp.tick(&mut m);
    assert!(!fleeing_any(&camp), "harmless while it hurts nobody");
    camp.attacked(victim, "minecraft:skeleton", None, 2.0, m.time);
    let covered = run(&mut camp, &mut m, 60, |c, _| fleeing_any(c));
    assert!(covered, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert!(!fighting_any(&camp), "no one walks at what it cannot reach");
}

#[test]
fn a_chase_that_loses_its_way_is_given_up() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    let guard = camp.colonists[0].id;
    m.creatures.push(creature(9, "minecraft:zombie", [3.5, 64.0, 3.5], true));
    camp.tick(&mut m);
    assert!(fighting_any(&camp), "the guard sets out");
    m.frozen.extend(camp.colonists.iter().map(|c| c.id));
    m.walk_below = Some(100);
    let gave_up = run(&mut camp, &mut m, 200, |c, _| !fighting_any(c));
    assert!(gave_up, "the chase ends after a few seconds");
    assert!(camp.chase_ignored(guard, 9), "t={} status={} alive={} threats={:?} fails={:?}", m.time, camp.colonists[0].status.to_english(), m.creatures.len(), camp.rt.threats.iter().map(|t| (t.handle, t.pos)).collect::<Vec<_>>(), camp.rt.fails);
    let again = run(&mut camp, &mut m, 200, |c, _| fighting_any(c));
    assert!(!again, "it stays ignored while it stays put");
}
