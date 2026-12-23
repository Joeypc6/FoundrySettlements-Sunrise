use super::super::body::{Damage, HERBAL_MEDICINE, Kind, Side};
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

const FAR: Pos = [40, 64, 3];

fn civilian(m: &mut Mock) -> Camp {
    let mut camp = guards(1, m);
    camp.colonists[0].hired = Some(Work::Farm);
    camp.colonists[0].priorities = Priorities::starting();
    camp
}

#[test]
fn leave_calls_the_guards_off_and_stops_them_clearing_on_their_own() {
    let mut m = Mock::default();
    let mut camp = guards(2, &mut m);
    assert!(run(&mut camp, &mut m, 4000, |c, _| c.infest_sites[0].gathered));
    let leave = super::super::infest::InfestClick::SetClear { site: 1, clear: false };
    super::super::infest::ui::apply(&mut camp, super::super::screens::Screen::Infestation, &leave);
    run(&mut camp, &mut m, 2000, |_, _| false);
    assert!(!m.broken.contains(&HIVE));
    assert_eq!(camp.infest_sites[0].party, [None, None]);
    assert!(camp.colonists.iter().all(|c| !matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::ClearSite { .. })))));
}

#[test]
fn a_task_whose_later_stage_lies_under_a_hive_is_dropped_with_its_reservation() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    let stages = vec![jobs::Stage::new(FAR, jobs::Action::Watch), jobs::Stage::new(HIVE, jobs::Action::Watch)];
    camp.reserve(STOCK, "minecraft:bread", 1);
    let reserved = vec![(STOCK, "minecraft:bread".to_owned(), 1)];
    camp.colonists[0].task = Some(super::super::camp::Task::new(TaskKind::Deposit, stages, reserved, 0));
    super::super::infest::tick(&mut camp, &mut m, 1);
    assert!(camp.colonists[0].task.is_none());
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn a_civilian_inside_the_keep_out_may_walk_out_of_it() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    let here = [0, 64, 0];
    let stages = vec![
        jobs::Stage::new(here, jobs::Action::Unequip { slot: Slot::MainHand }),
        jobs::Stage::new(FAR, jobs::Action::Watch),
    ];
    camp.colonists[0].task = Some(super::super::camp::Task::new(TaskKind::Deposit, stages, vec![], 0));
    super::super::infest::tick(&mut camp, &mut m, 1);
    assert!(camp.colonists[0].task.is_some());
}

#[test]
fn a_job_that_fetches_from_under_a_hive_is_refused() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:iron_hoe".into(), 1);
    camp.rt.stockpiles = vec![STOCK];
    let job = jobs::Job { key: JobKey::Till { pos: FAR }, at: FAR, urgent: false, detail: jobs::Detail::Till };
    assert_eq!(camp.stage_job(0, &job, &m, 1).err(), Some(Reason::HiveNearby));
    assert!(camp.rt.reserved.is_empty());
    camp.infest_sites.clear();
    assert!(camp.stage_job(0, &job, &m, 1).is_ok());
}

#[test]
fn no_meal_or_bed_leads_a_civilian_under_a_hive() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:bread".into(), 4);
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].hunger = 1.0;
    camp.rt.beds = vec![HIVE];
    camp.rt.home_beds = vec![HIVE];
    camp.colonists[0].bed = Some(HIVE);
    assert!(camp.plan_eat(0, &m, 1).is_none());
    assert!(camp.rt.reserved.is_empty());
    assert!(camp.plan_sleep(0, 1).is_none());
    camp.infest_sites.clear();
    assert!(camp.plan_eat(0, &m, 1).is_some());
    assert!(camp.plan_sleep(0, 1).is_some());
}

#[test]
fn a_walk_that_is_no_task_stops_civilians_short_of_a_hive_but_not_guards() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    let id = camp.colonists[0].id;
    super::super::infest::civil_walk(&camp, 0, &mut m, HIVE, 1.0);
    assert!(!m.target.contains_key(&id));
    super::super::infest::civil_walk(&camp, 0, &mut m, FAR, 1.0);
    assert_eq!(m.target.get(&id), Some(&FAR));
    camp.colonists[0].hired = Some(Work::Guard);
    super::super::infest::civil_walk(&camp, 0, &mut m, HIVE, 1.0);
    assert_eq!(m.target.get(&id), Some(&HIVE));
}

#[test]
fn a_civilian_is_not_sent_under_a_hive_by_a_move_order() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    let id = camp.colonists[0].id;
    assert!(camp.command(id, Some(super::super::camp::DirectOrder::MoveTo(HIVE))));
    assert!(run(&mut camp, &mut m, 200, |c, _| c.colonists[0].order.is_none()));
    assert!(!matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Order)));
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

/// Outside the keep-out, within eating range of home.
const SAFE: Pos = [-22, 64, 0];

/// `STOCK` lies under the hive's keep-out; this adds a second store clear of it.
fn safe_store(camp: &mut Camp, m: &mut Mock) {
    m.containers.insert(SAFE, Counts::new());
    camp.rt.stockpiles = vec![STOCK, SAFE];
}

fn takes(camp: &mut Camp, m: &Mock, job: &jobs::Job) -> usize {
    let task = camp.stage_job(0, job, m, 1).unwrap();
    task.stages.iter().filter(|s| matches!(s.action, jobs::Action::Take { .. })).count()
}

#[test]
fn a_job_far_from_the_hive_is_staged_without_the_restock_stop() {
    // Meals, then medicine.
    for item in ["minecraft:bread", HERBAL_MEDICINE] {
        let mut m = Mock::default();
        let mut camp = civilian(&mut m);
        m.cargo.clear();
        camp.rt.stockpiles = vec![STOCK];
        stock(&mut m, item, 20);
        let job = jobs::Job { key: JobKey::Patrol { post: 0 }, at: [500, 64, 0], urgent: false, detail: jobs::Detail::Patrol };
        assert_eq!(takes(&mut camp, &m, &job), 0, "{item}");
        assert!(camp.rt.reserved.is_empty());
        camp.infest_sites.clear();
        assert_eq!(takes(&mut camp, &m, &job), 1, "{item}");
    }
}

#[test]
fn a_doctor_tends_far_from_the_hive_bare_handed_when_the_medicine_is_by_it() {
    let mut m = Mock::default();
    let mut camp = guards(2, &mut m);
    camp.colonists[0].hired = None;
    camp.colonists[0].priorities = Priorities::starting();
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    m.cargo.clear();
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, HERBAL_MEDICINE, 5);
    let patient = camp.colonists[1].id;
    m.pos.insert(patient, [40.5, 64.0, 3.5]);
    let torso = camp.colonists[1].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[1].body.hurt(torso, 8.0, Damage::Cut);
    let job = jobs::Job { key: JobKey::Treat { patient: patient.0 }, at: FAR, urgent: true, detail: jobs::Detail::Treat { medicine: HERBAL_MEDICINE.into() } };
    assert_eq!(takes(&mut camp, &m, &job), 0);
    camp.infest_sites.clear();
    camp.rt.reserved.clear();
    assert!(takes(&mut camp, &m, &job) > 0);
}

#[test]
fn a_colonist_eats_from_the_safe_store_and_else_from_its_own_pack() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.cargo.clear();
    safe_store(&mut camp, &mut m);
    stock(&mut m, "minecraft:bread", 4);
    add(m.containers.get_mut(&SAFE).unwrap(), "minecraft:bread", 4);
    camp.colonists[0].hunger = 1.0;
    let task = camp.plan_eat(0, &m, 1).unwrap();
    assert_eq!(task.reserved, vec![(SAFE, "minecraft:bread".to_owned(), 1)]);
    // Now the only store is the one by the hive.
    camp.rt.reserved.clear();
    m.containers.get_mut(&SAFE).unwrap().clear();
    add(m.cargo.entry(camp.colonists[0].id).or_default(), "minecraft:bread", 1);
    let task = camp.plan_eat(0, &m, 1).unwrap();
    assert!(task.reserved.is_empty());
    assert!(matches!(task.stages.front().map(|s| &s.action), Some(jobs::Action::Eat { .. })));
}

#[test]
fn a_carrier_brings_a_patient_the_meal_from_the_safe_store() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.cargo.clear();
    safe_store(&mut camp, &mut m);
    stock(&mut m, "minecraft:bread", 4);
    let carrier = Some(camp.colonists[0].id);
    assert!(camp.patient_meal(&m, carrier, FAR, 0).is_none());
    add(m.containers.get_mut(&SAFE).unwrap(), "minecraft:bread", 4);
    assert_eq!(camp.patient_meal(&m, carrier, FAR, 0).and_then(|meal| meal.0), Some(SAFE));
}

#[test]
fn rescue_sickbed_and_sleep_use_the_second_safe_bed() {
    const BY_HIVE: Pos = [6, 64, 3];
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    camp.rt.beds = vec![BY_HIVE, SAFE];
    camp.rt.doctor_beds = vec![BY_HIVE, SAFE];
    assert_eq!(camp.rescue_dest(&camp.colonists[0], FAR), Some(SAFE));
    let sick = camp.plan_sickbed(0, 1).unwrap();
    assert_eq!(sick.stages.front().map(|s| s.at), Some(SAFE));
    assert_eq!(camp.colonists[0].sickbed, Some(SAFE));

    camp.colonists[0].sickbed = None;
    camp.rt.doctor_beds.clear();
    camp.rt.home_beds = vec![BY_HIVE, SAFE];
    camp.colonists[0].bed = Some(BY_HIVE);
    let sleep = camp.plan_sleep(0, 1).unwrap();
    assert_eq!(sleep.stages.front().map(|s| s.at), Some(SAFE));
    assert_eq!(camp.colonists[0].bed, Some(SAFE));

    // With no safe bed, its own stays its own, and a guard may still be told to carry there.
    camp.rt.beds = vec![BY_HIVE];
    camp.rt.home_beds = vec![BY_HIVE];
    camp.colonists[0].bed = Some(BY_HIVE);
    assert!(camp.plan_sleep(0, 1).is_none());
    assert_eq!(camp.colonists[0].bed, Some(BY_HIVE));
    assert_eq!(camp.rescue_dest(&camp.colonists[0], FAR), Some(BY_HIVE));
}

#[test]
fn one_civilians_hive_refusal_with_task_queue_off_does_not_block_a_guard() {
    let mut m = Mock::default();
    let mut camp = guards(2, &mut m);
    m.cargo.clear();
    camp.colonists[0].hired = None;
    camp.colonists[0].priorities = Priorities::starting();
    camp.colonists[0].priorities.set(Work::Research, 1);
    camp.colonists[1].priorities.set(Work::Research, 1);
    camp.rt.rules.task_queue = false;
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, "minecraft:paper", 4);
    let key = JobKey::Study { desk: FAR };
    camp.rt.board = vec![jobs::Job { key: key.clone(), at: FAR, urgent: false, detail: jobs::Detail::Study }];
    camp.rt.last_plan = Some(m.time);
    camp.rt.replan = false;
    camp.tick(&mut m);
    let (civilian, guard) = (camp.colonists[0].id, camp.colonists[1].id);
    assert!(camp.rt.backoff.is_empty());
    assert_eq!(camp.rt.claims.get(&key), Some(&guard));
    assert!(camp.retry_later(civilian, &key) && !camp.retry_later(guard, &key));
    m.advance();
    camp.tick(&mut m);
    assert!(camp.retry_later(civilian, &key), "held past the next tick");
}

#[test]
fn overflow_cargo_goes_to_the_safe_store() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.cargo.clear();
    safe_store(&mut camp, &mut m);
    m.overflow.insert(camp.colonists[0].id, vec![("minecraft:dirt".into(), Some(vec![1]))]);
    camp.rt.last_plan = Some(m.time);
    camp.rt.replan = false;
    camp.tick(&mut m);
    let to = camp.colonists[0].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at);
    assert_eq!(to, Some(SAFE), "{}", camp.colonists[0].status);
}

#[test]
fn a_haul_far_from_the_hive_takes_no_further_stack_from_under_it() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.cargo.clear();
    safe_store(&mut camp, &mut m);
    camp.rt.rules.task_queue = false;
    for (handle, x) in [(1, 18.5), (2, 14.5)] {
        m.loose.push(Loose { handle, item: "minecraft:dirt".into(), count: 1, pos: [x, 64.0, 3.5] });
    }
    let job = jobs::Job { key: JobKey::Collect { handle: 1 }, at: [18, 64, 3], urgent: false, detail: jobs::Detail::Collect { item: "minecraft:dirt".into() } };
    assert!(camp.stage_job(0, &job, &m, 1).unwrap().extra.is_empty());
    camp.infest_sites.clear();
    assert_eq!(camp.stage_job(0, &job, &m, 1).unwrap().extra, vec![JobKey::Collect { handle: 2 }]);
}

#[test]
fn a_farmer_whose_seeds_lie_by_a_hive_goes_on_to_the_harvest() {
    for queue in [true, false] {
        let mut m = Mock::default();
        let mut camp = civilian(&mut m);
        m.cargo.clear();
        camp.rt.rules.task_queue = queue;
        m.pos.insert(camp.colonists[0].id, [24.5, 64.0, 3.5]);
        stock(&mut m, "minecraft:wheat_seeds", 8);
        for x in 25..=31 {
            let id = if x <= 27 || x == 31 { "minecraft:farmland" } else { "minecraft:stone" };
            m.blocks.insert([x, 63, 3], BlockView::Block { id: id.into(), mature: false });
        }
        m.blocks.insert([31, 64, 3], BlockView::Block { id: "minecraft:wheat".into(), mature: true });
        camp.add_zone(ZoneKind::Farm, [25, 63, 3], [31, 63, 3]).unwrap();
        let harvests = |c: &Camp, _: &Mock| matches!(c.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Harvest { .. })));
        assert!(run(&mut camp, &mut m, 2 * DISPATCH_EVERY + 1, harvests), "queue {queue}: {}", camp.colonists[0].status);

        // Held off planting only as long as a hive stands.
        let plant = camp.rt.board.iter().find(|j| matches!(j.key, JobKey::Plant { .. })).unwrap().clone();
        assert!(super::super::infest::lacking(&camp, &camp.colonists[0], &plant, &m));
        camp.infest_sites.clear();
        assert!(!super::super::infest::lacking(&camp, &camp.colonists[0], &plant, &m));
    }
}

#[test]
fn a_block_or_tool_found_only_by_a_hive_holds_off_the_other_jobs_that_need_it() {
    let block = |part: u32, x: i32| jobs::Job {
        key: JobKey::Place { order: 1, part },
        at: [x, 64, 3],
        urgent: false,
        detail: jobs::Detail::Place { pos: [x, 64, 3], item: "minecraft:stone".into(), block: "minecraft:stone".into(), yaw: None, stand: [x - 1, 64, 3], props: vec![] },
    };
    let till = |_: u32, x: i32| jobs::Job { key: JobKey::Till { pos: [x, 64, 3] }, at: [x, 64, 3], urgent: false, detail: jobs::Detail::Till };
    // An iron ore names its shortage by the pickaxe tier.
    let dig = |_: u32, x: i32| jobs::Job { key: JobKey::Dig { pos: [x, 64, 3] }, at: [x, 64, 3], urgent: false, detail: jobs::Detail::Dig { tool: ToolKind::Pickaxe, ticks: 20 } };
    let cases: [(&str, &dyn Fn(u32, i32) -> jobs::Job); 3] = [("minecraft:stone", &block), ("minecraft:iron_hoe", &till), ("minecraft:iron_pickaxe", &dig)];
    for (item, job) in cases {
        for queue in [true, false] {
            let mut m = Mock::default();
            let mut camp = civilian(&mut m);
            m.cargo.clear();
            camp.rt.rules.task_queue = queue;
            camp.colonists[0].priorities.set(Work::Build, 1);
            camp.colonists[0].priorities.set(Work::Mine, 1);
            for x in [40, 41] {
                m.blocks.insert([x, 64, 3], BlockView::Block { id: "minecraft:iron_ore".into(), mature: false });
            }
            stock(&mut m, item, 8);
            camp.rt.stockpiles = vec![STOCK];
            assert_eq!(camp.stage_job(0, &job(0, 40), &m, 1).err(), Some(Reason::HiveNearby), "{item}");
            camp.rt.board = vec![job(1, 41)];
            assert!(camp.choose(0, &m).is_none(), "{item}");
            camp.infest_sites.clear();
            assert!(camp.choose(0, &m).is_some(), "{item}");
        }
    }
}

#[test]
fn a_shortage_the_hive_did_not_cause_keeps_its_name() {
    let mut m = Mock::default();
    let mut camp = civilian(&mut m);
    m.cargo.clear();
    safe_store(&mut camp, &mut m);
    stock(&mut m, "minecraft:beef", 4);
    add(m.containers.get_mut(&SAFE).unwrap(), "minecraft:beef", 4);
    let job = jobs::Job { key: JobKey::CookLoad { station: FAR }, at: FAR, urgent: false, detail: jobs::Detail::CookLoad { raw: "minecraft:beef".into(), fuel: "minecraft:coal".into() } };
    assert_eq!(camp.stage_job(0, &job, &m, 1).err(), Some(Reason::WaitingFor("minecraft:coal".into())));
    stock(&mut m, "minecraft:coal", 4);
    assert_eq!(camp.stage_job(0, &job, &m, 1).err(), Some(Reason::HiveNearby));
}
