//! MED: medicine tiers (herbal, industrial, advanced), sources, tend quality caps,
//! spoilage, trader stock, burns self-tend compatibility, and per-colonist medicine rules (issue #89).

use super::*;
use crate::core::body::{ADVANCED_MEDICINE, Body, Damage, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE, Kind, Medicine, Rng, Side, TendCtx};
use crate::core::burns::{self, BurnSource, PlayerBurns};
use crate::core::infection::{self, Place};
use crate::core::jobs::Detail;
use crate::core::medical_policy::{MedGroup, MedicinePolicy, industrial_medicine_unlocked};
use crate::core::permissions::Action;
use crate::core::screens::Click;
use crate::core::operations::best_medicine_for;
use crate::core::perish;
use crate::core::surgery::{self, Bed, Op, OpKind, PartRef, Setting};
use crate::core::traders;
use crate::core::work::choose_medicine_for;
use std::path::Path;

fn wound(c: &mut Colonist, kind: Kind, side: Side, hp: f32, how: Damage) {
    let i = c.body.find(kind, side).expect("part");
    c.body.hurt(i, hp, how);
}

#[test]
fn medicine_items_map_and_foundry_items_have_priority_over_vanilla() {
    assert_eq!(Medicine::of_item(HERBAL_MEDICINE), Medicine::Herbal);
    assert_eq!(Medicine::of_item(INDUSTRIAL_MEDICINE), Medicine::Medicine);
    assert_eq!(Medicine::of_item(ADVANCED_MEDICINE), Medicine::Advanced);
    assert_eq!(Medicine::Herbal.item_id(), Some(HERBAL_MEDICINE));
    assert_eq!(Medicine::Medicine.item_id(), Some(INDUSTRIAL_MEDICINE));
    assert_eq!(Medicine::Advanced.item_id(), Some(ADVANCED_MEDICINE));
    assert_eq!(Medicine::None.item_id(), None);

    // When both Foundry and vanilla medicines are stocked, Foundry items win.
    let mut b = Body::new();
    b.hurt(b.find(Kind::Arm, Side::Left).unwrap(), 3.0, Damage::Cut);
    let both = |id: &str| u32::from(matches!(id, INDUSTRIAL_MEDICINE | "minecraft:glistering_melon_slice" | HERBAL_MEDICINE | "minecraft:honey_bottle"));
    let pick = choose_medicine_for(&b, MedicinePolicy::Medicine, &both).unwrap();
    assert_eq!((pick.medicine, pick.item), (Medicine::Medicine, Some(INDUSTRIAL_MEDICINE)));

    let herbal_pick = choose_medicine_for(&b, MedicinePolicy::Herbal, &both).unwrap();
    assert_eq!((herbal_pick.medicine, herbal_pick.item), (Medicine::Herbal, Some(HERBAL_MEDICINE)));
}

#[test]
fn medicine_tiers_apply_potency_and_quality_caps_with_doctor_skill() {
    let avg_q = |skill: u32, med: Medicine| {
        let mut sum = 0.0;
        for seed in 0..60 {
            let mut b = Body::new();
            let arm = b.find(Kind::Arm, Side::Left).unwrap();
            b.hurt(arm, 5.0, Damage::Cut);
            let q = b.tend(&mut Rng::new(seed), arm, 0, skill, med, TendCtx { bed_bonus: 0.2, ..Default::default() }).unwrap();
            assert!(q <= med.max_q() + 1e-5, "{med:?} exceeded cap: {q} > {}", med.max_q());
            sum += q;
        }
        sum / 60.0
    };
    let q_none = avg_q(10, Medicine::None);
    let q_herbal = avg_q(10, Medicine::Herbal);
    let q_ind = avg_q(10, Medicine::Medicine);
    let q_adv = avg_q(10, Medicine::Advanced);
    assert!(q_none < q_herbal && q_herbal < q_ind && q_ind < q_adv, "expected strict tier ordering: {q_none} < {q_herbal} < {q_ind} < {q_adv}");
}

#[test]
fn higher_medicine_tier_lowers_infection_chance_and_improves_surgery() {
    let tend_p = |med: Medicine| {
        let mut b = Body::new();
        let arm = b.find(Kind::Arm, Side::Left).unwrap();
        b.hurt(arm, 5.0, Damage::Cut);
        b.add_infection_check(&mut Rng::new(7), arm, 0, infection::base_chance(Damage::Cut), infection::cleanliness_factor(Place::Indoors));
        b.tend(&mut Rng::new(7), arm, 0, 5, med, TendCtx::default()).unwrap();
        infection::roll_p(&b.parts[arm].injuries[0])
    };
    assert!(tend_p(Medicine::Advanced) <= tend_p(Medicine::Medicine));
    assert!(tend_p(Medicine::Medicine) < tend_p(Medicine::Herbal));
    assert!(tend_p(Medicine::Herbal) < tend_p(Medicine::None));

    let set = |med: Medicine| Setting { skill: 5, manipulation: 1.0, sight: 1.0, bed: Bed::Hospital, cleanliness: Some(0.0), light: 1.0, medicine: med };
    let op = Op::Remove(Kind::Arm);
    assert!(surgery::success_chance(&set(Medicine::Advanced), op) > surgery::success_chance(&set(Medicine::Medicine), op));
    assert!(surgery::success_chance(&set(Medicine::Medicine), op) > surgery::success_chance(&set(Medicine::Herbal), op));
    assert!(surgery::infect_medicine_factor(Medicine::Advanced) < surgery::infect_medicine_factor(Medicine::Medicine));
    assert!(surgery::infect_medicine_factor(Medicine::Medicine) < surgery::infect_medicine_factor(Medicine::Herbal));
    assert!(surgery::infect_medicine_factor(Medicine::Herbal) < surgery::infect_medicine_factor(Medicine::None));
}

#[test]
fn no_care_skips_patient_and_no_medicine_uses_bare_hands() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    m.health.insert(patient, (14.0, 20.0));
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 6.0, Damage::Cut);
    stock(&mut m, ADVANCED_MEDICINE, 3);
    stock(&mut m, INDUSTRIAL_MEDICINE, 3);
    stock(&mut m, HERBAL_MEDICINE, 3);

    // NoCare: doctor skips patient completely.
    assert!(camp.set_medicine_policy(patient, MedicinePolicy::NoCare));
    camp.plan(&m);
    assert!(!camp.rt.board.iter().any(|j| j.key == (JobKey::Treat { patient: patient.0 })), "NoCare must not plan a Treat job");
    let lines = crate::core::body_sheet::wound_lines(&camp, &camp.colonists[1]);
    assert!(lines.iter().any(|l| l.to_english().contains("no care")));

    // NoMedicine: doctor plans bare-hands treatment (empty item string) even when medicine is stocked.
    assert!(camp.set_medicine_policy(patient, MedicinePolicy::NoMedicine));
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| j.key == (JobKey::Treat { patient: patient.0 })).expect("NoMedicine still plans Treat");
    assert_eq!(job.detail, Detail::Treat { medicine: String::new() });
}

#[test]
fn herbal_cap_never_consumes_industrial_or_advanced_medicine() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    m.health.insert(camp.colonists[0].id, (20.0, 20.0));
    m.health.insert(patient, (12.0, 20.0));
    camp.colonists[1].body.blood = 0.3; // life-threatening
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 6.0, Damage::Cut);
    assert!(camp.set_medicine_policy(patient, MedicinePolicy::Herbal));

    // Only industrial & advanced medicine in stock: Herbal cap must fall back to bare hands and consume neither.
    stock(&mut m, INDUSTRIAL_MEDICINE, 2);
    stock(&mut m, ADVANCED_MEDICINE, 2);
    let done = run(&mut camp, &mut m, 3000, |c, _| c.colonists[1].body.needing_tend().is_empty());
    assert!(done, "{}", camp.colonists[0].status);
    assert_eq!(total(&m, INDUSTRIAL_MEDICINE), 2, "industrial medicine must not be consumed under Herbal policy");
    assert_eq!(total(&m, ADVANCED_MEDICINE), 2, "advanced medicine must not be consumed under Herbal policy");
}

#[test]
fn surgery_respects_patient_medicine_policy() {
    let all = |_: &str| 2u32;
    assert_eq!(best_medicine_for(MedicinePolicy::NoCare, &all), None);
    assert_eq!(best_medicine_for(MedicinePolicy::NoMedicine, &all), None);
    assert_eq!(best_medicine_for(MedicinePolicy::Herbal, &all), Some((HERBAL_MEDICINE, Medicine::Herbal)));
    assert_eq!(best_medicine_for(MedicinePolicy::Medicine, &all), Some((INDUSTRIAL_MEDICINE, Medicine::Medicine)));
    assert_eq!(best_medicine_for(MedicinePolicy::Advanced, &all), Some((ADVANCED_MEDICINE, Medicine::Advanced)));

    // Camp-level surgery planning refuses/holds a bill when policy forbids medicine.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let bed = [3, 64, 3];
    camp.rt.beds = vec![bed];
    camp.colonists[0].xp.0[Work::Doctor.index()] = 1_000_000;
    camp.colonists[1].asleep = true;
    camp.colonists[1].bed = Some(bed);
    m.pos.insert(camp.colonists[1].id, [3.5, 64.0, 3.5]);
    let patient = camp.colonists[1].id;
    let arm = PartRef::of(&camp.colonists[1].body, camp.colonists[1].body.find(Kind::Arm, Side::Left).unwrap()).unwrap();
    let bill = camp.add_bill(patient, arm, OpKind::Remove, None).unwrap();
    stock(&mut m, INDUSTRIAL_MEDICINE, 2);

    camp.set_medicine_policy(patient, MedicinePolicy::NoMedicine);
    let mut board = Vec::new();
    camp.plan_operations(&m, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Operate { .. })), "NoMedicine must hold surgery");
    let why = crate::core::Line::new("status.foundry_settlements.why_medicine_policy", "medicine policy forbids surgery");
    let held = camp.rt.op_gaps.get(&(patient.0, bill)).expect("the bill says why it waits").line();
    assert_eq!(held, crate::core::Line::new("status.foundry_settlements.refused", "Refused: %s").with(why));

    camp.set_medicine_policy(patient, MedicinePolicy::Herbal);
    stock(&mut m, HERBAL_MEDICINE, 2);
    board.clear();
    camp.plan_operations(&m, &mut board);
    let op_job = board.iter().find(|j| matches!(j.key, JobKey::Operate { .. })).expect("Herbal allows surgery");
    assert_eq!(op_job.detail, Detail::Operate { bill, item: None, medicine: HERBAL_MEDICINE.into() });
}

#[test]
fn herbal_medicine_spoils_outside_freezer_while_industrial_and_advanced_do_not() {
    assert_eq!(perish::rot_days(HERBAL_MEDICINE), Some(150.0));
    assert_eq!(perish::rot_days(INDUSTRIAL_MEDICINE), None);
    assert_eq!(perish::rot_days(ADVANCED_MEDICINE), None);
    assert!(perish::rate(0.0) == 0.0, "frozen storage halts herbal spoilage");
    assert!(perish::rate(20.0) > 0.0, "warm storage spoils herbal medicine");
}

#[test]
fn traders_stock_and_price_all_three_medicine_tiers() {
    assert_eq!(traders::value(HERBAL_MEDICINE), Some(55));
    assert_eq!(traders::value(INDUSTRIAL_MEDICINE), Some(150));
    assert_eq!(traders::value(ADVANCED_MEDICINE), Some(400));
    assert!(traders::Kind::Bulk.pool().iter().any(|(id, _)| *id == HERBAL_MEDICINE));
    assert!(traders::Kind::Combat.pool().iter().any(|(id, _)| *id == INDUSTRIAL_MEDICINE));
    assert!(traders::Kind::Exotic.pool().iter().any(|(id, _)| *id == ADVANCED_MEDICINE));
}

#[test]
fn medicine_item_assets_and_recipes_exist_and_parse() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["herbal_medicine", "medicine", "advanced_medicine"] {
        assert!(root.join(format!("assets/foundry_settlements/textures/item/{name}.png")).is_file(), "missing texture for {name}");
        for rel in [
            format!("assets/foundry_settlements/models/item/{name}.json"),
            format!("assets/foundry_settlements/items/{name}.json"),
            format!("data/foundry_settlements/sunrise/item/{name}.json"),
        ] {
            let text = std::fs::read_to_string(root.join(&rel)).unwrap_or_else(|e| panic!("missing {rel}: {e}"));
            let _: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid JSON in {rel}: {e}"));
        }
    }
    // Industrial medicine has no grid recipe: only the research-gated bench makes it.
    let rel = "data/foundry_settlements/recipe/herbal_medicine.json";
    let text = std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("missing {rel}: {e}"));
    let _: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid JSON in {rel}: {e}"));
}

#[test]
fn medicine_policy_survives_save_reload_and_old_saves_default_cleanly() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let c0 = camp.colonists[0].id;
    let c1 = camp.colonists[1].id;
    assert!(camp.set_medicine_policy(c0, MedicinePolicy::Herbal));
    assert!(camp.set_medicine_policy(c1, MedicinePolicy::NoCare));
    assert!(camp.set_default_medicine_policy("colonist", MedicinePolicy::Medicine));
    assert!(camp.set_default_medicine_policy("prisoner", MedicinePolicy::NoMedicine));
    assert!(!camp.set_default_medicine_policy("unknown", MedicinePolicy::Herbal));

    // Research helper check.
    assert!(!industrial_medicine_unlocked(&camp));
    camp.research.grant("foundry/medicine");
    assert!(industrial_medicine_unlocked(&camp));

    // Round-trip save/reload.
    let saved = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.colonists[0].medicine_policy, MedicinePolicy::Herbal);
    assert_eq!(loaded.colonists[1].medicine_policy, MedicinePolicy::NoCare);
    assert_eq!(loaded.default_colonist_med, MedicinePolicy::Medicine);
    assert_eq!(loaded.default_prisoner_med, MedicinePolicy::NoMedicine);

    // Simulate an old save missing medicine_policy and default_*_med fields.
    let mut val: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("default_colonist_med");
    obj.remove("default_prisoner_med");
    for c in obj.get_mut("colonists").unwrap().as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("medicine_policy");
    }
    let old_loaded: Camp = serde_json::from_value(val).unwrap();
    assert_eq!(old_loaded.default_colonist_med, MedicinePolicy::Smart);
    assert_eq!(old_loaded.default_prisoner_med, MedicinePolicy::Herbal);
    assert_eq!(old_loaded.colonists[0].medicine_policy, MedicinePolicy::Smart);
    assert_eq!(old_loaded.colonists[1].medicine_policy, MedicinePolicy::Smart);
}

#[test]
fn burns_self_tend_accepts_dedicated_foundry_medicine_items() {
    let mut burns = PlayerBurns::default();
    burns.record_contact(BurnSource::Lava, 6.0, 100, burns::Settings::default());
    let q_herbal = burns.self_tend(Medicine::of_item(HERBAL_MEDICINE)).expect("herbal tends burn");

    let mut burns2 = PlayerBurns::default();
    burns2.record_contact(BurnSource::Lava, 6.0, 100, burns::Settings::default());
    let q_ind = burns2.self_tend(Medicine::of_item(INDUSTRIAL_MEDICINE)).expect("industrial tends burn");

    let mut burns3 = PlayerBurns::default();
    burns3.record_contact(BurnSource::Lava, 6.0, 100, burns::Settings::default());
    burns3.scars[0] = 0.2;
    let q_adv = burns3.self_tend(Medicine::of_item(ADVANCED_MEDICINE)).expect("advanced tends burn and scars");

    assert!(q_herbal < q_ind && q_ind < q_adv, "burn self-tend quality scales by tier: {q_herbal} < {q_ind} < {q_adv}");
    assert!(burns3.scars[0] < 0.2, "advanced medicine heals burn scars");
}

fn treat_detail(camp: &mut Camp, m: &mut Mock, patient: ColonistId) -> Option<Detail> {
    camp.plan(m);
    camp.rt.board.iter().find(|j| j.key == (JobKey::Treat { patient: patient.0 })).map(|j| j.detail.clone())
}

#[test]
fn followers_get_their_group_default_and_own_rules_override_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    m.health.insert(patient, (14.0, 20.0));
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 6.0, Damage::Cut);
    stock(&mut m, HERBAL_MEDICINE, 3);
    stock(&mut m, ADVANCED_MEDICINE, 3);
    assert!(camp.colonists[1].medicine_follows);

    assert!(camp.set_default_medicine_policy("colonist", MedicinePolicy::Herbal));
    assert_eq!(treat_detail(&mut camp, &mut m, patient), Some(Detail::Treat { medicine: HERBAL_MEDICINE.into() }));
    assert!(camp.set_default_medicine_policy("colonist", MedicinePolicy::NoCare));
    assert_eq!(treat_detail(&mut camp, &mut m, patient), None);

    assert!(camp.set_medicine_policy(patient, MedicinePolicy::Advanced));
    assert_eq!(treat_detail(&mut camp, &mut m, patient), Some(Detail::Treat { medicine: ADVANCED_MEDICINE.into() }));
    assert!(camp.follow_medicine_default(patient));
    assert_eq!(treat_detail(&mut camp, &mut m, patient), None);
}

#[test]
fn a_prisoner_follower_is_treated_under_the_prisoner_default() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = camp.add_prisoner(900, "Grim", crate::core::prison::Kind::Raider, [5, 64, 5], 0);
    let i = camp.index(id).unwrap();
    assert!(camp.colonists[i].medicine_follows);
    camp.default_colonist_med = MedicinePolicy::Advanced;
    camp.default_prisoner_med = MedicinePolicy::NoMedicine;
    assert_eq!(camp.medicine_policy_of(&camp.colonists[i]), MedicinePolicy::NoMedicine);
    m.pos.insert(id, [3.0, 64.0, 0.0]);
    m.health.insert(id, (14.0, 20.0));
    wound(&mut camp.colonists[i], Kind::Torso, Side::Center, 6.0, Damage::Cut);
    stock(&mut m, ADVANCED_MEDICINE, 3);
    assert_eq!(treat_detail(&mut camp, &mut m, id), Some(Detail::Treat { medicine: String::new() }));
}

#[test]
fn window_clicks_cycle_rules_need_manage_rights_and_ignore_unknown_colonists() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = camp.colonists[0].id;
    let rule = Click::MedicineRule { id };
    assert_eq!(screens::click_needs(&rule), Some(Action::ManageHuts));
    let screen = screens::Screen::ColonistTab(id, 1);
    screens::apply(&mut camp, screen, &rule, false);
    assert!(!camp.colonists[0].medicine_follows);
    assert_eq!(camp.colonists[0].medicine_policy, MedicinePolicy::NoCare);
    screens::apply(&mut camp, screen, &rule, true);
    assert!(camp.colonists[0].medicine_follows);
    screens::apply(&mut camp, screen, &rule, true);
    assert_eq!(camp.medicine_policy_of(&camp.colonists[0]), MedicinePolicy::Smart);
    screens::apply(&mut camp, screen, &rule, false);
    assert!(camp.colonists[0].medicine_follows);
    assert!(!camp.cycle_medicine_rule(ColonistId(999), false));

    for group in MedGroup::ALL {
        let click = Click::MedicineDefault { group };
        assert_eq!(screens::click_needs(&click), Some(Action::ManageHuts));
        let before = camp.medicine_default(group);
        screens::apply(&mut camp, screens::Screen::Orders, &click, false);
        assert_eq!(camp.medicine_default(group), before.next(), "{group:?}");
        screens::apply(&mut camp, screens::Screen::Orders, &click, true);
        assert_eq!(camp.medicine_default(group), before, "{group:?}");
    }
}

#[test]
fn health_tab_and_town_hall_show_the_rules_and_whether_they_are_followed() {
    use crate::core::ui::paper_tests::{built, texts_of};
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = camp.colonists[0].id;
    let health = screens::Screen::ColonistTab(id, 1);
    let (p, t) = built(&camp, health, &screens::Live::default());
    assert_eq!(t.clicks().next(), Some(&Click::MedicineRule { id }));
    assert!(texts_of(&p).iter().any(|l| l == "Follows the colony default"));
    camp.set_medicine_policy(id, MedicinePolicy::Herbal);
    let (p, _) = built(&camp, health, &screens::Live::default());
    assert!(texts_of(&p).iter().any(|l| l == "Own rule for this colonist"));

    let (_, t) = crate::core::ui::build::view(&camp, screens::Screen::Orders, camp.owner, &screens::Live::default(), 0).unwrap();
    for group in MedGroup::ALL {
        assert!(t.offers(&Click::MedicineDefault { group }), "{group:?}");
    }
}

#[test]
fn a_save_without_the_new_fields_keeps_each_colonists_rule() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.set_medicine_policy(camp.colonists[0].id, MedicinePolicy::Herbal);
    camp.default_guest_med = MedicinePolicy::NoCare;
    camp.default_animal_med = MedicinePolicy::Advanced;
    let mut val = serde_json::to_value(&camp).unwrap();
    let loaded: Camp = serde_json::from_value(val.clone()).unwrap();
    assert_eq!((loaded.default_guest_med, loaded.default_animal_med), (MedicinePolicy::NoCare, MedicinePolicy::Advanced));

    let obj = val.as_object_mut().unwrap();
    obj.remove("default_guest_med");
    obj.remove("default_animal_med");
    for c in obj.get_mut("colonists").unwrap().as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("medicine_follows");
    }
    let old: Camp = serde_json::from_value(val).unwrap();
    assert_eq!((old.default_guest_med, old.default_animal_med), (MedicinePolicy::Smart, MedicinePolicy::NoCare));
    assert!(!old.colonists[0].medicine_follows);
    assert_eq!(old.medicine_policy_of(&old.colonists[0]), MedicinePolicy::Herbal);
}
