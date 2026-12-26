//! #856: outbreaks, preventive doses, lasting conditions and their care in a running settlement.

use super::*;
use crate::core::body::HERBAL_MEDICINE;
use crate::core::body_sheet;
use crate::core::chronic::ConditionKind;
use crate::core::disease_outbreak::{DOSE_HOURS, DOSE_RESERVE, Disease, DiseaseKind};
use crate::core::screens::{self, Click, Screen};
use crate::core::timing::MC_DAY;
use crate::core::traders::YEAR_DAYS;
use crate::core::ui::paper::Row;
use crate::core::wound_debug::sicken;

const HOUR: u64 = 1_000;

fn ill(camp: &Camp) -> usize {
    camp.colonists.iter().filter(|c| c.body.disease.is_some() || c.body.conditions.iter().any(|x| x.kind.passes())).count()
}

fn heal_all(camp: &mut Camp) {
    for c in &mut camp.colonists {
        sicken(&mut c.body, "none");
    }
}

fn kinds(camp: &mut Camp, m: &mut Mock) -> Vec<DiseaseKind> {
    let mut seen = Vec::new();
    for seed in 0..400 {
        heal_all(camp);
        camp.disease_outbreak(m, 0, 1, seed);
        seen.extend(camp.colonists.iter().filter_map(|c| c.body.disease).map(|d| d.kind));
    }
    seen
}

#[test]
fn an_outbreak_grows_with_the_settlement_and_leaves_two_thirds_well() {
    for (people, most) in [(1, 1), (2, 1), (5, 1), (9, 3), (25, 4)] {
        let mut m = Mock::default();
        let mut camp = camp_with(people, &mut m);
        for seed in 0..40 {
            heal_all(&mut camp);
            assert_eq!(camp.disease_outbreak(&mut m, 0, 3, seed), most, "{people} people");
            assert_eq!(ill(&camp), most);
        }
        // A second wave while the first lasts strikes no one on top of the third that may be ill.
        heal_all(&mut camp);
        for c in camp.colonists.iter_mut().take((people / 3).max(1)) {
            c.body.disease = Some(Disease::new(DiseaseKind::Flu));
        }
        assert_eq!(camp.disease_outbreak(&mut m, 0, 3, 1), 0);
        // Passing conditions fill the third as well.
        heal_all(&mut camp);
        for c in camp.colonists.iter_mut().take((people / 3).max(1)) {
            sicken(&mut c.body, "muscle_cramps");
        }
        assert_eq!(camp.disease_outbreak(&mut m, 0, 3, 1), 0);
    }
}

#[test]
fn a_starter_settlement_only_catches_what_it_survives() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let seen = kinds(&mut camp, &mut m);
    assert!(!seen.is_empty() && seen.iter().all(|k| *k == DiseaseKind::Flu), "{seen:?}");
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    assert!(kinds(&mut camp, &mut m).contains(&DiseaseKind::Plague));
    for c in camp.colonists.iter_mut().skip(2) {
        c.child_until = Some(MC_DAY);
    }
    let seen = kinds(&mut camp, &mut m);
    assert!(!seen.is_empty() && seen.iter().all(|k| *k == DiseaseKind::Flu), "children do not make it a big settlement: {seen:?}");
}

#[test]
fn the_only_doctor_is_spared_and_a_doctor_by_name_alone_is_not_one() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    for c in &mut camp.colonists {
        c.priorities.set(Work::Doctor, 0);
    }
    camp.colonists[2].priorities.set(Work::Doctor, 1);
    for seed in 0..200 {
        heal_all(&mut camp);
        camp.disease_outbreak(&mut m, 0, 2, seed);
        assert!(camp.colonists[2].body.disease.is_none() && camp.colonists[2].body.conditions.is_empty());
    }
    assert!(camp.is_able_doctor(2, 0));
    camp.colonists[2].disabled_work = u32::MAX as _;
    assert!(!camp.is_able_doctor(2, 0), "their past rules caring out");
}

#[test]
fn an_outbreak_always_leaves_a_healthy_doctor() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    for c in camp.colonists.iter_mut().skip(2) {
        c.priorities.set(Work::Doctor, 0);
    }
    let healthy = |camp: &Camp, i: usize| camp.colonists[i].body.needing_tend().is_empty();
    let mut one_struck = false;
    for seed in 0..300 {
        heal_all(&mut camp);
        assert_eq!(camp.disease_outbreak(&mut m, 0, 2, seed), 2);
        assert!(healthy(&camp, 0) || healthy(&camp, 1), "seed {seed}");
        one_struck |= !healthy(&camp, 0);
        for first in ["plague", "gut_parasites"] {
            heal_all(&mut camp);
            sicken(&mut camp.colonists[0].body, first);
            camp.disease_outbreak(&mut m, 0, 2, seed);
            assert!(healthy(&camp, 1), "the other doctor is ill already, seed {seed}");
        }
    }
    assert!(one_struck);
}

#[test]
fn newcomers_and_guests_bring_no_conditions_when_the_rule_is_off() {
    use crate::core::events::{Guest, Role};
    let conditions = |on: bool| {
        let mut n = 0;
        for u in 0..300_u128 {
            let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
            camp.rt.rules.chronic_conditions = on;
            camp.recruit(9_000 + u, "Ada", 100).unwrap();
            let guest = Guest { uuid: 40_000 + u, name: "Bo".into(), role: Role::Hireable { skill: Work::Mine, level: 4, fee: 1, tavern: false }, ..Guest::default() };
            camp.add_guest_prisoner(50_000 + u, &guest, None, [0, 64, 0], 100);
            n += camp.colonists.iter().map(|c| c.body.conditions.len()).sum::<usize>();
        }
        n
    };
    assert_eq!(conditions(false), 0);
    assert!(conditions(true) > 30);
}

#[test]
fn the_rules_switch_outbreaks_and_lasting_conditions_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    camp.rt.rules.set("diseases", "false").unwrap();
    assert_eq!(camp.disease_outbreak(&mut m, 0, 3, 1), 0);
    let onset = |on: bool| {
        let mut m = Mock::default();
        let mut camp = camp_with(6, &mut m);
        camp.rt.rules.chronic_conditions = on;
        for c in &mut camp.colonists {
            c.backstory = Default::default();
            (c.uuid, c.joined) = (elder(), 1);
        }
        for day in 0..200 {
            camp.chronic_pass(&mut m, day * MC_DAY, 24.0);
        }
        camp.colonists.iter().map(|c| c.body.conditions.len()).sum::<usize>()
    };
    assert!(onset(true) > 5);
    assert_eq!(onset(false), 0);
}

/// Someone who came at 60 or more.
fn elder() -> u128 {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    c.backstory = Default::default();
    (1..).find(|u| {
        c.uuid = *u;
        c.age(0) >= 60
    }).unwrap()
}

#[test]
fn age_comes_from_the_person_and_the_years_lived_here() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let year = YEAR_DAYS * MC_DAY;
    let c = &mut camp.colonists[0];
    c.joined = 5;
    assert_eq!((c.age(5), c.age(5 + 3 * year)), (18, 21), "grown up here");
    c.child_until = Some(5 + 10 * MC_DAY);
    assert_eq!((c.age(5), c.age(5 + 5 * MC_DAY), c.is_child(5)), (0, 9, true));
    c.child_until = None;
    c.backstory = Default::default();
    let ages: Vec<u32> = (0..400).map(|u| { c.uuid = u; c.age(5) }).collect();
    assert!(ages.iter().all(|a| (18..=72).contains(a)));
    assert!(ages.iter().filter(|a| **a >= 50).count() > 20 && ages.iter().filter(|a| **a < 40).count() > 200);
}

#[test]
fn newcomers_bring_conditions_with_age_and_the_young_rarely() {
    let (mut old, mut old_ill, mut young_ill) = (0, 0, 0);
    for u in 0..600_u128 {
        let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
        camp.enlist(9_000 + u, "Ada", 100);
        let c = &camp.colonists[0];
        assert!(c.body.conditions.iter().all(|x| !x.kind.passes()));
        if c.age(100) >= 50 {
            old += 1;
            old_ill += usize::from(!c.body.conditions.is_empty());
        } else if c.age(100) < 40 {
            young_ill += usize::from(!c.body.conditions.is_empty());
        }
    }
    assert!(old_ill * 4 > old && old_ill < old, "{old_ill} of {old}");
    assert!(young_ill < 40, "{young_ill}");
}

#[test]
fn preventive_doses_take_spare_medicine_and_keep_illness_away() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, HERBAL_MEDICINE, DOSE_RESERVE + 4);
    camp.dose_pass(&mut m);
    assert_eq!(total(&m, HERBAL_MEDICINE), DOSE_RESERVE + 4, "off by default");
    let click = Click::PreventiveDoses;
    assert_eq!(screens::click_needs(&click), Some(crate::core::permissions::Action::ManageDrugs));
    screens::apply(&mut camp, Screen::Orders, &click, false);
    camp.set_medicine_policy(camp.colonists[0].id, crate::core::medical_policy::MedicinePolicy::NoMedicine);
    camp.dose_pass(&mut m);
    assert_eq!(total(&m, HERBAL_MEDICINE), DOSE_RESERVE, "the rest is for the sick");
    let dosed: Vec<usize> = (0..6).filter(|&i| camp.colonists[i].body.dosed_left == DOSE_HOURS).collect();
    assert_eq!(dosed, [1, 2, 3, 4]);
    for seed in 0..100 {
        for &i in &dosed {
            assert!(camp.colonists[i].body.disease.is_none() && camp.colonists[i].body.conditions.is_empty());
        }
        for i in [0, 5] {
            sicken(&mut camp.colonists[i].body, "none");
        }
        camp.disease_outbreak(&mut m, 0, 3, seed);
    }
    let body = &mut camp.colonists[1].body;
    body.sicken(DOSE_HOURS, crate::core::body::Rest::Active);
    assert_eq!(body.dosed_left, 0.0);
}

#[test]
fn preventive_doses_leave_a_forbidden_chest_alone() {
    let chest = [2, 64, 2];
    for (forbidden, reserve, left) in [(true, 0, 20), (true, DOSE_RESERVE, 20), (false, 0, 18)] {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        camp.preventive_doses = true;
        m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        m.containers.insert(chest, [(HERBAL_MEDICINE.to_owned(), 20)].into_iter().collect());
        camp.rt.stockpiles = vec![chest, STOCK];
        if forbidden {
            camp.colony_chests.kept_out.insert(chest);
        } else {
            camp.colony_chests.known.insert(chest);
        }
        stock(&mut m, HERBAL_MEDICINE, reserve);
        camp.dose_pass(&mut m);
        assert_eq!(m.containers[&chest][HERBAL_MEDICINE], left, "forbidden {forbidden}");
        assert_eq!(m.containers[&STOCK].get(HERBAL_MEDICINE).copied().unwrap_or(0), reserve, "its content does not count towards the reserve");
        assert_eq!(camp.colonists.iter().filter(|c| c.body.dosed_left > 0.0).count(), if forbidden { 0 } else { 2 });
    }
}

#[test]
fn an_illness_waits_while_the_colonist_is_unloaded() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let body = &mut camp.colonists[0].body;
    body.disease = Some(Disease { tended_q: Some(0.5), tended_left: 6.0, ..Disease::new(DiseaseKind::Plague) });
    body.dosed_left = 10.0;
    sicken(body, "gut_parasites");
    let state = |camp: &Camp| (camp.colonists[0].body.disease, camp.colonists[0].body.dosed_left, camp.colonists[0].body.conditions.clone());
    let before = state(&camp);
    m.pos.remove(&id);
    for t in 0..5 * HOUR {
        m.time = t;
        camp.tick(&mut m);
    }
    assert_eq!(state(&camp), before);
    m.pos.insert(id, [0.5, 64.0, 0.5]);
    for t in 5 * HOUR..8 * HOUR {
        m.time = t;
        camp.tick(&mut m);
    }
    let after = state(&camp);
    assert!(after.0.unwrap().severity > before.0.unwrap().severity && after.1 < before.1 && after.2 != before.2);
}

#[test]
fn a_lone_doctor_keeps_up_their_own_care_and_wastes_nothing() {
    for (skill, wounded) in [(2, false), (2, true), (9, false)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        m.health.insert(id, (20.0, 20.0));
        camp.colonists[0].priorities = Priorities([0; WORKS]);
        camp.colonists[0].priorities.set(Work::Doctor, 1);
        camp.colonists[0].set_skill(Work::Doctor, skill);
        sicken(&mut camp.colonists[0].body, "asthma");
        sicken(&mut camp.colonists[0].body, "bad_back");
        if wounded {
            let arm = camp.colonists[0].body.find(crate::core::body::Kind::Arm, crate::core::body::Side::Left).unwrap();
            camp.colonists[0].body.hurt(arm, 3.0, crate::core::body::Damage::Cut);
        }
        m.cargo.entry(id).or_default().insert(HERBAL_MEDICINE.to_owned(), 5);
        camp.colonists[0].asleep = true;
        if !wounded {
            camp.send_self_tenders(&mut m, 0);
            assert!(!camp.tends_self(0), "nobody gets up for it");
        }
        camp.colonists[0].asleep = false;
        let cared = |c: &Camp| c.colonists[0].body.conditions.iter().all(|x| x.tended_left > 0.0);
        assert!(run(&mut camp, &mut m, 2000, |c, _| cared(c)), "skill {skill}: {}", camp.colonists[0].status);
        run(&mut camp, &mut m, 2000, |_, _| false);
        assert_eq!(total(&m, HERBAL_MEDICINE), 4, "skill {skill}: one medicine for the visit, none after it");
        assert_eq!(camp.colonists[0].body.untended_wounds(), usize::from(wounded), "a wound still waits below the gate");
        // Someone who does no doctoring leaves it be.
        camp.colonists[0].set_skill(Work::Doctor, 2);
        camp.colonists[0].priorities.set(Work::Doctor, 0);
        camp.colonists[0].body.conditions.iter_mut().for_each(|x| x.tended_left = 0.0);
        camp.send_self_tenders(&mut m, 0);
        assert!(!camp.tends_self(0));
    }
}

#[test]
fn an_illness_and_a_dose_wait_while_the_settlement_is_paused() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    camp.colonists[0].body.disease = Some(Disease { tended_q: Some(0.5), tended_left: 6.0, ..Disease::new(DiseaseKind::Plague) });
    camp.colonists[1].body.dosed_left = 10.0;
    sicken(&mut camp.colonists[2].body, "gut_parasites");
    let before: Vec<_> = camp.colonists.iter().map(|c| c.body.clone()).collect();
    camp.set_running(false, 1_000);
    for t in 1..=600 {
        camp.tick_paused(1_000 + t * 200);
    }
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    camp.set_running(true, 1_000 + 5 * MC_DAY);
    let after: Vec<_> = camp.colonists.iter().map(|c| c.body.clone()).collect();
    assert_eq!(before, after);
}

#[test]
fn a_plague_is_lost_over_days_with_a_warning_and_never_between_two_logins() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.colonists[0].body.disease = Some(Disease::new(DiseaseKind::Plague));
    let mut warned = None;
    let died = (0..5 * MC_DAY).find(|&t| {
        m.time = t;
        m.pos.insert(id, [0.5, 64.0, 0.5]);
        camp.colonists.iter_mut().for_each(|c| (c.hunger, c.rest) = (100.0, 100.0));
        camp.tick(&mut m);
        let grave = camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.disease_grave");
        warned = warned.or(grave.then_some(t));
        camp.colonists.first().is_none_or(|c| c.body.is_dead())
    });
    let died = died.expect("nobody tended it");
    assert!(died >= 2 * MC_DAY, "{died} ticks");
    assert!(warned.is_some_and(|w| w + 20 * HOUR < died), "{warned:?} {died}");
}

#[test]
fn recovery_and_a_losing_race_are_told_once() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let told = |camp: &Camp, key: &str| camp.rt.jail.notes.iter().filter(|n| n.key == key).count();
    camp.colonists[0].body.disease = Some(Disease::new(DiseaseKind::Malaria));
    for _ in 0..60 {
        let was = camp.colonists[0].body.disease;
        camp.colonists[0].body.sicken(1.0, crate::core::body::Rest::Active);
        camp.note_illness(0, was);
    }
    assert_eq!(told(&camp, "message.foundry_settlements.disease_grave"), 1);
    let was = camp.colonists[0].body.disease.take();
    camp.note_illness(0, was);
    assert_eq!(told(&camp, "message.foundry_settlements.disease_recovered"), 1);
}

#[test]
fn a_lasting_condition_is_cared_for_without_a_sickbed() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    sicken(&mut camp.colonists[1].body, "asthma");
    camp.rt.beds = vec![[5, 64, 5]];
    camp.rt.medical_beds.push([5, 64, 5]);
    assert!(!camp.hospital_beds().is_empty());
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: patient.0 } && !j.urgent));
    camp.rt.beds.clear();
    camp.rt.medical_beds.clear();
    let done = run(&mut camp, &mut m, 3000, |c, _| c.colonists[1].body.needing_tend().is_empty());
    assert!(done, "{}", camp.colonists[0].status);
    assert!(!camp.colonists[1].sick);
    camp.colonists[1].body.conditions[0].tended_left = 0.0;
    camp.colonists[0].disabled_work = u32::MAX as _;
    camp.colonists[0].priorities.set(Work::Doctor, 0);
    assert!(!run(&mut camp, &mut m, 3000, |c, _| c.colonists[1].body.needing_tend().is_empty()), "nobody left who cares for others");
}

#[test]
fn blocked_arteries_left_alone_bring_a_heart_attack_only_where_a_doctor_can_help() {
    let struck = |doctor: bool, tended: bool| {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        if !doctor {
            camp.colonists[1].priorities.set(Work::Doctor, 0);
        }
        sicken(&mut camp.colonists[0].body, "artery_blockage");
        camp.colonists[0].body.conditions[0].severity = 1.0;
        if tended {
            camp.colonists[0].body.conditions[0].tended_left = 10.0;
        }
        (0..400).any(|day| {
            camp.chronic_pass(&mut m, day * MC_DAY, 24.0);
            camp.colonists[0].body.heart_attack.is_some()
        })
    };
    assert!(struck(true, false));
    assert!(!struck(true, true) && !struck(false, false));
}

#[test]
fn hunger_tiredness_and_learning_follow_the_illness() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    assert_eq!((c.hunger_mult(), c.tire_mult(), c.body.learning_mult()), (1.0, 1.0, 1.0));
    sicken(&mut c.body, "gut_parasites");
    assert_eq!(c.hunger_mult(), 1.5);
    sicken(&mut c.body, "sleeping_sickness");
    assert_eq!(c.tire_mult(), 2.0);
    sicken(&mut c.body, "dementia");
    assert!(c.body.learning_mult() < 0.8);
}

#[test]
fn the_health_tab_shows_age_conditions_and_the_race() {
    use crate::core::ui::paper_tests::{built, texts_of};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let body = &mut camp.colonists[0].body;
    body.disease = Some(Disease { severity: 0.62, immunity: 0.31, ..Disease::new(DiseaseKind::Plague) });
    body.dosed_left = 5.5;
    assert!(body.catch(ConditionKind::BadBack, 0.4, 0) && body.catch(ConditionKind::Cataracts, 0.3, 0));
    let (p, _) = built(&camp, Screen::ColonistTab(id, 1), &screens::Live::default());
    let shown = texts_of(&p);
    for want in ["Severity", "Immunity", "Bad back: 40%", "6 h left"] {
        assert!(shown.iter().any(|t| t.contains(want)), "{want}: {shown:?}");
    }
    assert!(shown.iter().any(|t| t.starts_with("Cataracts (") && t.ends_with("): 30%")), "{shown:?}");
    let bars: Vec<u8> = p.rows.iter().filter_map(|r| match r { Row::Tiles(tiles) => Some(tiles), _ => None }).flatten().filter_map(|t| t.pct).collect();
    assert!(bars.contains(&62) && bars.contains(&31), "{bars:?}");
    let (p, _) = built(&camp, Screen::Colonist(id), &screens::Live::default());
    assert!(texts_of(&p).iter().any(|t| t.starts_with("Age: ")));
    let lines = body_sheet::lines(&camp, &camp.colonists[0]);
    assert!(lines.iter().any(|l| l.key == "screen.foundry_settlements.condition_line"));
}

#[test]
fn the_debug_command_sets_every_illness_by_its_saved_name() {
    let mut body = crate::core::body::Body::new();
    for name in ["flu", "plague", "malaria", "sleeping_sickness", "gut_parasites", "asthma", "cataracts"] {
        assert!(sicken(&mut body, name), "{name}");
    }
    assert!(!sicken(&mut body, "gut_parasites") && !sicken(&mut body, "nonsense"));
    assert!(sicken(&mut body, "none") && body == crate::core::body::Body::new());
}
