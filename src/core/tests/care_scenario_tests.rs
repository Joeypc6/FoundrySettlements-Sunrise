//! #752: six colonists from evening to morning, one downed farmer, a ripe field and a mining lesson.

use super::*;
use crate::core::body::{Damage, Kind, Side};
use crate::core::journal::{Milestone, Rescuer};
use crate::core::mentor::MENTOR_SKILL;
use crate::core::screens::{self, Click, Live, Screen};

const START: u64 = 12_000;
const END: u64 = 25_000;
const PATIENT: usize = 0;
const DOCTOR: usize = 1;
const BACKUP: usize = 3;
const SPARE: usize = 5;
const MENTOR: usize = 2;
const APPRENTICE: usize = 4;
/// `camp_with` founds the camp for this player.
const OWNER: u128 = 7;
const CROPS_AT: std::ops::Range<i32> = 2..8;
const BREAD: u32 = 64;

struct Evidence {
    log: Vec<String>,
    /// Who was on which care job, by colonist index, with the tick it started.
    care: Vec<(u64, usize, JobKey)>,
    /// Ticks at which the patient's hunger went up while a helper was feeding them.
    meals: Vec<u64>,
    camp: Camp,
    world: Mock,
}

fn harvested(camp: &Camp, i: usize) -> u64 {
    camp.colonists[i].title_progress.counters.get("crops_harvested").copied().unwrap_or(0)
}

fn who(i: Option<usize>) -> String {
    i.map_or_else(|| "nobody".to_owned(), |i| format!("C{i}"))
}

fn evening() -> (Camp, Mock) {
    let mut m = Mock::default();
    m.time = START;
    let mut camp = camp_with(6, &mut m);
    for c in &mut camp.colonists {
        c.priorities = Priorities([0; WORKS]);
        m.health.insert(c.id, (20.0, 20.0));
    }
    camp.colonists[PATIENT].priorities.set(Work::Farm, 1);
    camp.colonists[DOCTOR].priorities.set(Work::Doctor, 1);
    camp.colonists[MENTOR].priorities.set(Work::Mine, 1);
    camp.colonists[MENTOR].priorities.set(Work::Haul, 2);
    camp.colonists[BACKUP].priorities.set(Work::Farm, 3);
    camp.colonists[APPRENTICE].priorities.set(Work::Mine, 1);
    camp.colonists[APPRENTICE].priorities.set(Work::Haul, 3);
    camp.colonists[MENTOR].set_skill(Work::Mine, MENTOR_SKILL as i64);
    let (mentor, apprentice) = (camp.colonists[MENTOR].id, camp.colonists[APPRENTICE].id);
    camp.pair_mentor(OWNER, apprentice, mentor, START).unwrap();
    camp.add_zone(ZoneKind::Mine, [2, 62, -4], [5, 63, -3]).unwrap();
    stock(&mut m, "minecraft:wooden_shovel", 2);
    for k in 0..6 {
        ordinary_bed(&mut m, [2 * k - 6, 64, 6]);
    }
    for x in CROPS_AT {
        m.blocks.insert([x, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
        m.blocks.insert([x, 64, 2], BlockView::Block { id: "minecraft:wheat".into(), mature: true });
    }
    camp.add_zone(ZoneKind::Farm, [CROPS_AT.start, 63, 2], [CROPS_AT.end - 1, 63, 2]).unwrap();
    stock(&mut m, "minecraft:bread", BREAD);
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[PATIENT].body.find(Kind::Leg, side).unwrap();
        camp.colonists[PATIENT].body.hurt(leg, 1000.0, Damage::Cut);
    }
    camp.colonists[PATIENT].hunger = 25.0;
    camp.update_downed(PATIENT, &mut m, START);
    (camp, m)
}

/// The player opens the spare colonist's skills tab and switches Farm on.
fn order_spare_to_farm(camp: &mut Camp) {
    let id = camp.colonists[SPARE].id;
    let click = Click::Priority { id, work: Work::Farm };
    let skills = crate::core::ui::body::open(id, &crate::core::ui::body::SKILLS);
    let (_, targets) = crate::core::ui::paper_tests::built(camp, skills, &Live::default());
    assert!(targets.rows.contains(&click), "the skills tab offers the Farm priority");
    assert_eq!(screens::apply(camp, Screen::Colonist(id), &click, false), Some(Screen::Colonist(id)));
    assert_eq!(camp.colonists[SPARE].priorities.get(Work::Farm), Some(1));
}

fn night_shift(player_order: bool) -> Evidence {
    let (mut camp, mut m) = evening();
    let patient = camp.colonists[PATIENT].id;
    let mut log = vec![format!("t={START} C0 is down with {} untended wounds; 6 ripe wheat", camp.colonists[PATIENT].body.needing_tend().len())];
    let mut care: Vec<(u64, usize, JobKey)> = Vec::new();
    let mut meals = Vec::new();
    let mut jobs: Vec<Option<JobKey>> = vec![None; 6];
    let mut crops = [0u64; 6];
    let (mut laid, mut treatments, mut wheat) = (0, 0, 0);
    let mut taught = false;
    while m.time < END {
        let t = m.time;
        m.night = (13_000..23_000).contains(&m.day_time());
        if player_order && t == START + 1 {
            order_spare_to_farm(&mut camp);
            log.push(format!("t={t} player: C5 Farm priority off -> 1"));
        }
        let hunger = camp.colonists[PATIENT].hunger;
        let feeder = jobs.iter().position(|j| matches!(j, Some(JobKey::FeedPatient { .. })));
        camp.tick(&mut m);
        for i in 0..6 {
            let job = match camp.colonists[i].task.as_ref().map(|task| &task.kind) {
                Some(TaskKind::Job(key @ (JobKey::Rescue { .. } | JobKey::Treat { .. } | JobKey::FeedPatient { .. } | JobKey::Harvest { .. }))) => Some(key.clone()),
                _ => None,
            };
            if job != jobs[i] {
                if let Some(key) = &job {
                    log.push(format!("t={t} C{i} starts {key:?}"));
                    care.push((t, i, key.clone()));
                }
                jobs[i] = job;
            }
            if harvested(&camp, i) > crops[i] {
                crops[i] = harvested(&camp, i);
                log.push(format!("t={t} C{i} harvested a crop ({} so far)", crops[i]));
            }
        }
        if m.laid.len() > laid {
            laid = m.laid.len();
            let carrier = care.iter().rev().find(|(_, _, k)| matches!(k, JobKey::Rescue { .. })).map(|c| c.1);
            log.push(format!("t={t} C0 laid in bed {:?}, carried by {}", m.laid[laid - 1].1, who(carrier)));
        }
        let treated = camp.colonists[PATIENT].memory.count("treatments");
        if treated > treatments {
            treatments = treated;
            let by = camp.colonists[PATIENT].memory.recent.iter().rev().find_map(|e| match &e.kind {
                EventKind::Treated { by } => Some(by.clone()),
                _ => None,
            });
            log.push(format!("t={t} C0 tended by {}, {} wounds left", by.as_deref().unwrap_or("nobody"), camp.colonists[PATIENT].body.needing_tend().len()));
        }
        let now_hunger = camp.colonists[PATIENT].hunger;
        if now_hunger > hunger {
            let helper = jobs.iter().position(|j| matches!(j, Some(JobKey::FeedPatient { .. }))).or(feeder);
            if helper.is_some() {
                meals.push(t);
            }
            log.push(format!("t={t} C0 ate: hunger {hunger:.0} -> {now_hunger:.0}, fed by {}", who(helper)));
        }
        if !taught && camp.colonists[APPRENTICE].journal.entries.iter().any(|e| matches!(e.what, Milestone::FirstLesson { .. })) {
            taught = true;
            log.push(format!("t={t} C{APPRENTICE} learned mining beside C{MENTOR}, xp {}", camp.colonists[APPRENTICE].xp.0[Work::Mine.index()]));
        }
        let stored = m.containers[&STOCK].get("minecraft:wheat").copied().unwrap_or(0);
        if stored != wheat {
            wheat = stored;
            log.push(format!("t={t} stockpile wheat {wheat}"));
        }
        m.advance();
    }
    assert!(m.laid.iter().all(|(c, _)| *c == patient), "only the patient was carried");
    for (i, c) in camp.colonists.iter().enumerate() {
        log.extend(c.journal.entries.iter().map(|e| format!("journal C{i} day {}: {:?}", e.day(), e.what)));
    }
    Evidence { log, care, meals, camp, world: m }
}

/// Runs the night twice, prints the evidence and checks what really changed.
fn assert_care(player_order: bool) -> Evidence {
    let run = night_shift(player_order);
    assert_eq!(run.log, night_shift(player_order).log, "the same camp gives the same night");
    for line in &run.log {
        println!("{line}");
    }
    let (camp, m, log) = (&run.camp, &run.world, run.log.join("\n"));
    let patient = &camp.colonists[PATIENT];
    let doctor = camp.colonists[DOCTOR].id;
    assert_eq!(camp.colonists.len(), 6, "{log}");
    assert!(patient.body.death().is_none(), "{log}");

    let helped = |wanted: fn(&JobKey) -> bool| run.care.iter().filter(|(_, _, k)| wanted(k)).map(|c| c.1).collect::<Vec<_>>();
    let carriers = helped(|k| matches!(k, JobKey::Rescue { .. }));
    assert!(!carriers.is_empty() && !carriers.contains(&PATIENT), "{log}");
    assert_eq!(m.laid.first().map(|l| l.0), Some(patient.id), "{log}");
    assert!(helped(|k| matches!(k, JobKey::Treat { .. })).contains(&DOCTOR), "{log}");
    assert!(patient.body.needing_tend().is_empty(), "{log}");
    assert!(patient.bonds.colonist(doctor.0) > 0, "{log}");

    assert!(!run.meals.is_empty(), "{log}");
    assert!(total(m, "minecraft:bread") < BREAD, "{log}");

    assert!(CROPS_AT.all(|x| m.block([x, 64, 2]).id().is_none()), "{log}");
    assert_eq!(m.containers[&STOCK].get("minecraft:wheat"), Some(&12), "{log}");
    assert_eq!(harvested(camp, PATIENT), 0, "{log}");
    assert_eq!((0..6).map(|i| harvested(camp, i)).sum::<u64>(), 6, "{log}");
    assert!(harvested(camp, BACKUP) > 0, "{log}");

    let kept = |i: usize| camp.colonists[i].journal.entries.iter().map(|e| e.what.clone()).collect::<Vec<_>>();
    let carrier = camp.colonists[carriers[0]].name.clone();
    assert_eq!(kept(PATIENT), [Milestone::Rescued { by: Rescuer::Colonist(carrier) }], "{log}");
    for i in (0..6).filter(|&i| i != PATIENT) {
        let mut first = if harvested(camp, i) > 0 { vec![Milestone::FirstHarvest] } else { Vec::new() };
        if i == APPRENTICE {
            first.push(Milestone::FirstLesson { mentor: camp.colonists[MENTOR].name.clone() });
        }
        assert_eq!(kept(i), first, "C{i}: {log}");
    }
    run
}

/// The next morning the patient can get up but still rests; a friend brings one more meal.
fn friend_visit(evidence: &mut Evidence) {
    let (camp, m) = (&mut evidence.camp, &mut evidence.world);
    let patient = camp.colonists[PATIENT].id;
    camp.colonists[PATIENT].body = camp.colonists[SPARE].body.clone();
    let now = m.time;
    camp.update_downed(PATIENT, m, now);
    camp.colonists[PATIENT].hunger = 50.0;
    m.health.insert(patient, (4.0, 20.0));
    m.night = false;
    camp.abort(SPARE);
    camp.colonists[SPARE].hunger = 100.0;
    camp.colonists[SPARE].bonds.colonists.insert(patient.0, 30);
    let (visitor, stocked) = (std::cell::Cell::new(None), total(m, "minecraft:bread"));
    let fed = run(camp, m, 3000, |c, _| {
        let carrying = (0..6).find(|&i| c.colonists[i].task.as_ref().is_some_and(|t| t.stages.iter().any(|s| matches!(s.action, jobs::Action::Feed { .. }))));
        visitor.set(visitor.get().or(carrying));
        c.colonists[PATIENT].hunger > 55.0
    });
    let log = evidence.log.join("\n");
    assert!(fed, "no friend brought a meal: {log}");
    let visitor = visitor.get().expect("someone carried the meal");
    assert_eq!(stocked - total(m, "minecraft:bread"), 1, "{log}");
    assert!(camp.colonists[visitor].bonds.colonist(patient.0) > 0, "{log}");
    let line = format!("t={} C0 visited by C{visitor}: hunger {:.0}", m.time, camp.colonists[PATIENT].hunger);
    println!("{line}");
    evidence.log.push(line);
}

#[test]
fn care_scenario_without_intervention() {
    let mut run = assert_care(false);
    assert_eq!(harvested(&run.camp, SPARE), 0);
    friend_visit(&mut run);
}

#[test]
fn care_scenario_with_a_player_priority_order() {
    let mut run = assert_care(true);
    assert!(harvested(&run.camp, SPARE) > 0, "{}", run.log.join("\n"));
    friend_visit(&mut run);
}
