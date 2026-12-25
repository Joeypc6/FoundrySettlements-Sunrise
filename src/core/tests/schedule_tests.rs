use super::*;
use crate::core::camp::DirectOrder;
use crate::core::jobs::JobKey;
use crate::core::permissions::Rank;
use crate::core::schedule::{Change, DayPlan, EXHAUSTED, HOURS, HourKind, Preset, RESTED, hour_of};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::build::{self, Targets};
use crate::core::ui::compose::{Env, Target, compose_at};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::view::{Body, View};

const FRIEND: u128 = 0xF41E7D;
const WEB: Pos = [-3, 65, 2];

fn all_day(kind: HourKind) -> DayPlan {
    DayPlan([kind; HOURS])
}

/// Sets the clock and the sky to `hour`.
fn at_hour(m: &mut Mock, hour: u64) {
    m.day_time = Some((hour + 18) % 24 * 1_000);
    m.night = !(6..18).contains(&hour);
}

/// One colonist at noon with a cobweb to clean.
fn cleaner(kind: HourKind) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    at_hour(&mut m, 12);
    block(&mut m, WEB, "minecraft:cobweb");
    camp.colonists[0].day_plan = all_day(kind);
    (m, camp)
}

fn job_of(camp: &Camp, i: usize) -> Option<&JobKey> {
    match camp.colonists[i].task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Job(key)) => Some(key),
        _ => None,
    }
}

#[test]
fn day_time_reads_as_the_clock_and_the_two_shifts_never_work_together() {
    assert_eq!(
        [0, 6_000, 12_000, 18_000, 23_999].map(hour_of),
        [6, 12, 18, 0, 5]
    );
    let (day, night) = (Preset::DayShift.plan(), Preset::NightShift.plan());
    for h in 0..HOURS {
        assert!(
            !(day.0[h] == HourKind::Work && night.0[h] == HourKind::Work),
            "hour {h}"
        );
    }
    assert_eq!(day.0.iter().filter(|k| **k == HourKind::Work).count(), 12);
    assert_eq!(night.0.iter().filter(|k| **k == HourKind::Sleep).count(), 8);
    assert!(Preset::Clear.plan().is_clear());
}

#[test]
fn anything_keeps_night_and_day_and_an_unscheduled_colonist_costs_no_clock_read() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].rest = 1.0;
    camp.schedule_step(0, &m);
    assert_eq!(camp.hour_kind(0, &m), HourKind::Anything);
    assert!(!camp.off_hours(0, &m));
    assert_eq!(camp.scheduled_bedtime(0, &m), None);
    assert_eq!(m.clock_reads.get(), 0);
    assert!(!camp.bedtime(0, &m));
    m.night = true;
    assert!(camp.bedtime(0, &m));
    camp.colonists[0].traits.push(Trait::NightOwl);
    assert!(!camp.bedtime(0, &m));
}

#[test]
fn a_sleep_hour_sends_to_bed_by_day() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    at_hour(&mut m, 12);
    assert!(!run(&mut camp, &mut m, 200, |c, _| c.colonists[0].asleep));
    camp.colonists[0].day_plan = all_day(HourKind::Sleep);
    assert!(
        run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep),
        "{}",
        camp.colonists[0].status
    );
}

#[test]
fn the_night_shift_sleeps_by_day_and_is_up_at_night() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    let id = camp.colonists[0].id;
    camp.change_schedule(
        Change::Preset {
            id,
            preset: Preset::NightShift,
        },
        false,
    );
    at_hour(&mut m, 13);
    assert!(
        run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep),
        "{}",
        camp.colonists[0].status
    );
    at_hour(&mut m, 22);
    camp.tick(&mut m);
    assert!(!camp.colonists[0].asleep);
    assert!(!run(&mut camp, &mut m, 200, |c, _| c.colonists[0].asleep));
}

#[test]
fn a_work_hour_works_through_the_night_until_exhausted() {
    let (mut m, mut camp) = cleaner(HourKind::Work);
    ordinary_bed(&mut m, [3, 64, 3]);
    at_hour(&mut m, 23);
    camp.colonists[0].rest = 30.0;
    assert!(
        run(&mut camp, &mut m, 600, |_, w| w.broken.contains(&WEB)),
        "{}",
        camp.colonists[0].status
    );
    camp.colonists[0].rest = EXHAUSTED - 5.0;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    camp.colonists[0].rest = EXHAUSTED + 1.0;
    camp.tick(&mut m);
    assert!(
        camp.colonists[0].asleep,
        "sleeps on until rested, not just past exhaustion"
    );
    camp.colonists[0].rest = RESTED;
    camp.tick(&mut m);
    assert!(!camp.colonists[0].asleep);
}

#[test]
fn a_work_hour_is_left_for_starving_not_for_hunger() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    at_hour(&mut m, 12);
    stock(&mut m, "minecraft:bread", 8);
    block(&mut m, WEB, "minecraft:cobweb");
    camp.colonists[0].day_plan = all_day(HourKind::Work);
    assert!(run(&mut camp, &mut m, 200, |c, _| job_of(c, 0).is_some()));
    camp.colonists[0].hunger = HUNGRY - 1.0;
    camp.tick(&mut m);
    assert!(job_of(&camp, 0).is_some(), "{}", camp.colonists[0].status);
    camp.colonists[0].hunger = STARVING - 1.0;
    camp.tick(&mut m);
    assert!(
        matches!(
            camp.colonists[0].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Eat)
        ),
        "{}",
        camp.colonists[0].status
    );
}

#[test]
fn free_time_takes_no_jobs_and_is_spent_playing() {
    let (mut m, mut camp) = cleaner(HourKind::Leisure);
    camp.colonists[0].recreation.level = 100.0;
    assert!(run(&mut camp, &mut m, 200, |c, _| matches!(
        c.colonists[0].task.as_ref().map(|t| &t.kind),
        Some(TaskKind::Recreate { .. })
    )));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!m.broken.contains(&WEB));
    camp.colonists[0].day_plan = DayPlan::default();
    assert!(
        run(&mut camp, &mut m, 1_500, |_, w| w.broken.contains(&WEB)),
        "{}",
        camp.colonists[0].status
    );
}

#[test]
fn free_time_puts_a_job_down_but_an_order_given_in_it_is_done() {
    let (mut m, mut camp) = cleaner(HourKind::Anything);
    assert!(run(&mut camp, &mut m, 200, |c, _| job_of(c, 0).is_some()));
    let key = job_of(&camp, 0).unwrap().clone();
    let id = camp.colonists[0].id;
    camp.colonists[0].day_plan = all_day(HourKind::Leisure);
    camp.tick(&mut m);
    assert_ne!(job_of(&camp, 0), Some(&key));
    assert!(!camp.rt.claims.contains_key(&key));
    assert!(camp.command(id, Some(DirectOrder::Prioritize(key))));
    assert!(
        run(&mut camp, &mut m, 600, |_, w| w.broken.contains(&WEB)),
        "{}",
        camp.colonists[0].status
    );
}

#[test]
fn fire_is_fought_in_free_time() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    at_hour(&mut m, 12);
    let fire = [4, 64, 3];
    block(&mut m, fire, "minecraft:fire");
    block(&mut m, [4, 64, 4], "minecraft:bookshelf");
    camp.colonists[0].day_plan = all_day(HourKind::Leisure);
    assert!(
        run(&mut camp, &mut m, 1_500, |c, w| c.fires.fires.is_empty()
            && w.block(fire) == BlockView::Air),
        "{}",
        camp.colonists[0].status
    );
}

#[test]
fn a_downed_colonist_is_rescued_in_free_time() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    at_hour(&mut m, 12);
    for at in [[3, 64, 3], [6, 64, 3]] {
        ordinary_bed(&mut m, at);
        camp.rt.beds.push(at);
    }
    let patient = camp.colonists[0].id;
    camp.colonists[1].day_plan = all_day(HourKind::Leisure);
    camp.colonists[0].body.blood = 0.15;
    camp.update_downed(0, &mut m, 0);
    let helped = run(
        &mut camp,
        &mut m,
        400,
        |c, _| matches!(job_of(c, 1), Some(JobKey::Rescue { patient: p } | JobKey::Treat { patient: p }) if *p == patient.0),
    );
    assert!(helped, "{}", camp.colonists[1].status);
}

#[test]
fn a_hurt_colonist_keeps_to_bed_rest_in_a_work_hour() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    at_hour(&mut m, 12);
    camp.colonists[0].day_plan = all_day(HourKind::Work);
    m.health.insert(camp.colonists[0].id, (4.0, 20.0));
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].sick
        && c.colonists[0].asleep));
    run(&mut camp, &mut m, 100, |_, _| false);
    assert!(camp.colonists[0].asleep, "{}", camp.colonists[0].status);
}

#[test]
fn a_drafted_colonist_ignores_its_sleep_hour() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    at_hour(&mut m, 12);
    camp.colonists[0].day_plan = all_day(HourKind::Sleep);
    camp.colonists[0].drafted = true;
    assert!(!run(&mut camp, &mut m, 200, |c, _| c.colonists[0].asleep));
    assert!(camp.colonists[0].drafted);
}

#[test]
fn a_save_without_day_plans_loads_clear_and_a_plan_survives_reload() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let old = serde_json::to_value(&camp.colonists[0]).unwrap();
    assert!(old.get("day_plan").is_none());
    let loaded: Colonist = serde_json::from_value(old).unwrap();
    assert!(loaded.day_plan.is_clear());
    camp.colonists[0].day_plan = Preset::NightShift.plan();
    let saved = serde_json::to_value(&camp.colonists[0]).unwrap();
    let loaded: Colonist = serde_json::from_value(saved).unwrap();
    assert_eq!(loaded.day_plan, Preset::NightShift.plan());
}

fn open(camp: &Camp, screen: Screen) -> (View, Targets) {
    build::view(camp, screen, camp.owner, &Live::default(), 0).expect("the day plan window")
}

fn press(camp: &mut Camp, viewer: u128, t: &Targets, id: Id, right: bool) -> Option<Screen> {
    let click = build::resolve(t, id)?;
    if screens::click_needs(&click).is_some_and(|need| !camp.can(viewer, need)) {
        return Some(t.screen);
    }
    screens::apply_by(camp, viewer, t.screen, &click, right, &|_, _, _| None)
}

fn cell(row: usize, hour: usize) -> Id {
    Id::new(Act::ScheduleCell, (row * HOURS + hour) as u16)
}

const PLANS: Screen = Screen::Schedule {
    picked: None,
    copying: false,
};

#[test]
fn a_click_paints_an_hour_and_needs_the_right_to_change_day_plans() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    let id = camp.colonists[1].id;
    let paint = Click::Schedule(Change::Paint { id, hour: 3 });
    assert_eq!(screens::click_needs(&paint), Some(crate::core::permissions::Action::ManageSchedules));
    assert_eq!(
        screens::click_needs(&Click::Priority {
            id,
            work: Work::Farm
        }),
        Some(crate::core::permissions::Action::ManageHuts)
    );
    let (_, t) = open(&camp, PLANS);
    assert_eq!(
        build::resolve(&t, cell(0, 3).with_scroll(1)),
        Some(paint.clone()),
        "scrolled rows"
    );
    press(&mut camp, FRIEND, &t, cell(1, 3), false);
    assert!(camp.colonists[1].day_plan.is_clear());
    let owner = camp.owner;
    press(&mut camp, owner, &t, cell(1, 3), false);
    assert_eq!(camp.colonists[1].day_plan.0[3], HourKind::Work);
    press(&mut camp, owner, &t, cell(1, 3), false);
    assert_eq!(camp.colonists[1].day_plan.0[3], HourKind::Sleep);
    press(&mut camp, owner, &t, cell(1, 3), true);
    press(&mut camp, owner, &t, cell(1, 3), true);
    assert!(camp.colonists[1].day_plan.is_clear());
    assert!(camp.colonists[0].day_plan.is_clear());
}

#[test]
fn a_picked_plan_takes_a_preset_and_copies_to_another_colonist() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let owner = camp.owner;
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    let (_, t) = open(&camp, PLANS);
    let picked = press(&mut camp, owner, &t, Id::new(Act::ScheduleName, 0), false).unwrap();
    assert_eq!(
        picked,
        Screen::Schedule {
            picked: Some(a),
            copying: false
        }
    );
    let (_, t) = open(&camp, picked);
    press(&mut camp, owner, &t, Id::new(Act::SchedulePreset, 1), false);
    assert_eq!(camp.colonists[0].day_plan, Preset::NightShift.plan());
    let copying = press(&mut camp, owner, &t, Id::new(Act::ScheduleCopy, 0), false).unwrap();
    assert_eq!(
        copying,
        Screen::Schedule {
            picked: Some(a),
            copying: true
        }
    );
    let (_, t) = open(&camp, copying);
    assert_eq!(
        build::resolve(&t, Id::new(Act::ScheduleName, 1)),
        Some(Click::Schedule(Change::Copy { from: a, to: b }))
    );
    let after = press(&mut camp, owner, &t, Id::new(Act::ScheduleName, 1), false).unwrap();
    assert_eq!(after, picked);
    assert_eq!(camp.colonists[1].day_plan, Preset::NightShift.plan());
    let (_, t) = open(&camp, after);
    press(&mut camp, owner, &t, Id::new(Act::SchedulePreset, 2), false);
    assert!(camp.colonists[0].day_plan.is_clear());
}

#[test]
fn the_work_window_opens_the_day_plans_and_they_survive_the_wire_uncut() {
    let mut m = Mock::default();
    let mut camp = camp_with(12, &mut m);
    let id = camp.colonists[0].id;
    camp.change_schedule(
        Change::Preset {
            id,
            preset: Preset::DayShift,
        },
        false,
    );
    let (_, work) = open(&camp, Screen::Work);
    assert_eq!(
        build::resolve(&work, Id::new(Act::ScheduleOpen, 0)),
        Some(Click::Open(PLANS))
    );
    let (view, _) = open(
        &camp,
        Screen::Schedule {
            picked: Some(id),
            copying: false,
        },
    );
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    let Body::Schedule(plans) = &view.body else {
        panic!("not the day plan window")
    };
    assert_eq!((plans.picked, plans.rows.len()), (Some(0), 12));
    for language in ["en_us", "de_de", "ar_sa", "tr_tr"] {
        let path = format!(
            "{}/assets/foundry_settlements/lang/{language}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let tr = move |k: &str| file.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let frame = compose_at(
            &view,
            0,
            0,
            &Env {
                measure: &measure,
                tr: &tr,
                pointer: [0.0, 0.0],
                pressed: None,
            },
        );
        assert!(frame.cuts.is_empty(), "{language} cuts a text");
        for n in 0..Preset::ALL.len() {
            let want = Target::Send(Id::new(Act::SchedulePreset, n as u16));
            assert!(
                frame.hits.iter().any(|h| h.target == want && h.enabled),
                "{language} preset {n}"
            );
        }
    }
}

#[test]
fn a_doctor_finishes_a_bleeding_patient_before_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    at_hour(&mut m, 12);
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].priorities.0[Work::Doctor.index()] = 1;
    camp.colonists[0].day_plan = all_day(HourKind::Work);
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    let body = &mut camp.colonists[1].body;
    let arm = body
        .find(crate::core::body::Kind::Arm, crate::core::body::Side::Left)
        .unwrap();
    body.hurt(arm, 5.0, crate::core::body::Damage::Cut);
    stock(&mut m, crate::core::body::HERBAL_MEDICINE, 2);
    let treating = |c: &Camp| matches!(job_of(c, 0), Some(JobKey::Treat { .. }));
    assert!(run(&mut camp, &mut m, 600, |c, _| treating(c)));
    camp.colonists[0].day_plan = all_day(HourKind::Sleep);
    let untended = |c: &Camp| !c.colonists[1].body.needing_tend().is_empty();
    assert!(untended(&camp));
    // Every step until the wound is dressed belongs to the patient.
    assert!(!run(&mut camp, &mut m, 600, |c, _| untended(c) && !treating(c)));
    assert!(!untended(&camp));
}

#[test]
fn a_bleeding_patient_on_their_feet_is_treated_off_shift() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let key = JobKey::Treat {
        patient: camp.colonists[1].id.0,
    };
    assert!(!camp.emergency_job(0, &key));
    let body = &mut camp.colonists[1].body;
    let arm = body
        .find(crate::core::body::Kind::Arm, crate::core::body::Side::Left)
        .unwrap();
    body.hurt(arm, 5.0, crate::core::body::Damage::Cut);
    assert!(camp.colonists[1].body.bleed_rate() > 0.0);
    assert!(camp.emergency_job(0, &key));
}
