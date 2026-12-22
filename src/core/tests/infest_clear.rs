use super::super::infest::{HIVE_BLOCK, Site, SiteKind};
use super::*;

const HIVE: Pos = [5, 64, 3];

fn guards(n: usize, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    for c in &mut camp.colonists {
        c.hired = Some(Work::Guard);
        c.priorities.set(Work::Guard, 1);
        m.cargo
            .entry(c.id)
            .or_default()
            .insert("minecraft:iron_sword".into(), 1);
    }
    m.blocks.insert(
        HIVE,
        BlockView::Block {
            id: HIVE_BLOCK.into(),
            mature: false,
        },
    );
    camp.infest_sites.push(Site {
        id: 1,
        kind: SiteKind::Hive,
        pos: HIVE,
        outbreak: Some(1),
        ..Default::default()
    });
    camp
}

#[test]
fn a_lone_guard_waits_for_a_second_one() {
    let mut m = Mock::default();
    let mut camp = guards(1, &mut m);
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!camp.infest_sites[0].gathered);
    assert!(!m.broken.contains(&HIVE));
    assert_eq!(camp.colonists[0].status.to_english(), "Needs 2 guards");
}

#[test]
fn two_guards_gather_then_smash_the_hive() {
    let mut m = Mock::default();
    let mut camp = guards(2, &mut m);
    let together = run(&mut camp, &mut m, 4000, |c, _| c.infest_sites[0].gathered);
    assert!(
        together,
        "{} / {}",
        camp.colonists[0].status, camp.colonists[1].status
    );
    assert!(!m.broken.contains(&HIVE));
    for c in &camp.colonists {
        assert!(c.task.as_ref().is_some_and(|t| {
            t.stages
                .iter()
                .any(|s| s.action == jobs::Action::Smash { pos: HIVE })
        }));
    }
    let smashed = run(&mut camp, &mut m, 4000, |_, m| m.broken.contains(&HIVE));
    assert!(
        smashed,
        "{} / {}",
        camp.colonists[0].status, camp.colonists[1].status
    );
}

#[test]
fn guards_without_weapons_leave_the_hive() {
    let mut m = Mock::default();
    let mut camp = guards(2, &mut m);
    m.cargo.clear();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!m.broken.contains(&HIVE));
    assert_eq!(camp.infest_sites[0].party, [None, None]);
}

#[test]
fn civilians_keep_away_from_a_living_hive() {
    let mut m = Mock::default();
    let camp = {
        let mut camp = guards(1, &mut m);
        camp.colonists[0].hired = Some(Work::Farm);
        camp.colonists[0].priorities = Priorities::starting();
        camp
    };
    let job = |x| jobs::Job {
        key: JobKey::Patrol { post: 0 },
        at: [x, 64, HIVE[2]],
        urgent: false,
        detail: jobs::Detail::Patrol,
    };
    let out = |x| super::super::infest::civilian_keep_out(&camp, &camp.colonists[0], &job(x));
    assert!(out(HIVE[0] + 12));
    assert!(!out(HIVE[0] + 13));
}

#[test]
fn a_civilian_drops_routine_work_a_hive_covers() {
    let mut m = Mock::default();
    let mut camp = guards(1, &mut m);
    camp.colonists[0].hired = Some(Work::Farm);
    camp.colonists[0].priorities = Priorities::starting();
    let key = JobKey::Patrol { post: 0 };
    camp.rt.board = vec![jobs::Job { key: key.clone(), at: HIVE, urgent: false, detail: jobs::Detail::Patrol }];
    let id = camp.colonists[0].id;
    camp.colonists[0].task = Some(super::super::camp::Task::new(TaskKind::Job(key.clone()), vec![], vec![], 0));
    camp.rt.claims.insert(key.clone(), id);
    camp.colonists[0].order = Some(super::super::camp::DirectOrder::Prioritize(key.clone()));
    super::super::infest::tick(&mut camp, &mut m, 1);
    assert!(camp.colonists[0].task.is_none());
    assert!(!camp.rt.claims.contains_key(&key));
    assert!(camp.choose(0, &m).is_none());
}

#[test]
fn a_civilian_flees_hive_insects_it_would_otherwise_fight() {
    for hive in [false, true] {
        let mut m = Mock::default();
        let mut camp = guards(1, &mut m);
        camp.colonists[0].hired = Some(Work::Farm);
        camp.colonists[0].priorities = Priorities::starting();
        if !hive {
            camp.infest_sites.clear();
        }
        m.creatures.push(creature(9, "minecraft:spider", [4.5, 64.0, 0.5], true));
        let reacted = |c: &Camp| match c.colonists[0].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Flee) => Some(true),
            Some(TaskKind::Job(JobKey::Defend { .. })) => Some(false),
            _ => None,
        };
        assert!(run(&mut camp, &mut m, 100, |c, _| reacted(c).is_some()));
        assert_eq!(reacted(&camp), Some(hive));
    }
}
