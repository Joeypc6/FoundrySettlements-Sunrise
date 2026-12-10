use super::super::cure::{self, Treatment, should_hold};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, Detail, Job, JobKey};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, Work, World};

#[derive(Default)]
struct TestWorld {
    consumed: usize,
    missing_apple: bool,
    patients: Vec<crate::core::Creature>,
}

impl World for TestWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView {
        BlockView::Air
    }
    fn container(&self, _: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _: ColonistId) -> Counts {
        let mut cargo = [("minecraft:honey_bottle".into(), 1)].into_iter().collect::<Counts>();
        if !self.missing_apple {
            cargo.insert("minecraft:golden_apple".into(), 1);
        }
        cargo
    }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _: ColonistId,
        _: Pos,
        _: &str,
        _: Option<f32>,
        _: &[(String, String)],
    ) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn cure_patients_in_claim(&self, _: &crate::core::claims::Claim) -> Vec<crate::core::Creature> {
        self.patients.clone()
    }
    fn cure_target_uuid(&self, handle: u64) -> Option<u128> {
        Some(handle as u128)
    }
    fn cure_patient_at_bed(&self, _: u64, _: Pos) -> bool {
        true
    }
    fn consume_cure_items(&mut self, _: ColonistId, _: &str) -> Result<(), Reason> {
        self.consumed += 1;
        Ok(())
    }
}

#[test]
fn held_requires_a_free_hospital_bed() {
    assert!(!should_hold(0));
    assert!(should_hold(1));
}

#[test]
fn doctor_must_have_level_three() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    let job = Job {
        key: JobKey::Cure { target: 7 },
        at: [0, 64, 0],
        urgent: true,
        detail: Detail::Cure {
            kind: "minecraft:zombie_villager".into(),
            bed: [1, 64, 0],
        },
    };
    camp.colonists[0].set_skill(Work::Doctor, 2);
    assert!(!cure::permitted(&camp, &camp.colonists[0], &job));
    camp.colonists[0].set_skill(Work::Doctor, 3);
    assert!(cure::permitted(&camp, &camp.colonists[0], &job));
}

#[test]
fn treatment_uses_supplies_once_and_resumes_after_reload() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    let bed = [1, 64, 0];
    camp.rt.beds.push(bed);
    camp.rt.doctor_beds.push(bed);
    camp.rt.downed_animals.push(crate::core::Creature {
        handle: 42,
        kind: "minecraft:zombie_villager".into(),
        pos: [1.5, 64.0, 0.5],
        downed: true,
        ..Default::default()
    });
    let mut w = TestWorld::default();
    let action = Action::CureMob { target: 42, bed };
    assert_eq!(cure::act(&mut camp, 0, &mut w, &action, 100), Ok(false));
    assert_eq!(w.consumed, 1);
    let mut loaded: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    loaded.rt.beds.push(bed);
    loaded.rt.doctor_beds.push(bed);
    loaded.rt.downed_animals = camp.rt.downed_animals.clone();
    assert_eq!(cure::act(&mut loaded, 0, &mut w, &action, 120), Ok(false));
    assert_eq!(w.consumed, 1);
    assert_eq!(loaded.cures[0].started, 100);
    assert_eq!(loaded.cures[0].progress, 1);
}

#[test]
fn treatment_survives_save_and_old_saves_default_to_empty() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.cures.push(Treatment {
        zombie: 42,
        bed: [1, 64, 1],
        started: 300,
        progress: 24,
    });
    let value = serde_json::to_value(&camp).unwrap();
    let loaded: Camp = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(loaded.cures, camp.cures);
    let mut old = value;
    old.as_object_mut().unwrap().remove("cures");
    assert!(
        serde_json::from_value::<Camp>(old)
            .unwrap()
            .cures
            .is_empty()
    );
}

#[test]
fn job_requires_a_hospital_bed_and_carries_a_downed_target() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    let bed = [1, 64, 0];
    let job = Job {
        key: JobKey::Cure { target: 42 },
        at: [0, 64, 0],
        urgent: true,
        detail: Detail::Cure {
            kind: "minecraft:zombie_villager".into(),
            bed,
        },
    };
    let w = TestWorld::default();
    let cargo = w.cargo(camp.colonists[0].id);
    assert!(matches!(
        cure::stage(
            &mut camp,
            0,
            &job,
            &w,
            &cargo,
            &mut Vec::new(),
            &mut Vec::new()
        ),
        Err(Reason::Refused(ref why)) if why == "cure:no_bed"
    ));
    camp.rt.beds.push(bed);
    camp.rt.doctor_beds.push(bed);
    let mut stages = Vec::new();
    cure::stage(&mut camp, 0, &job, &w, &cargo, &mut stages, &mut Vec::new()).unwrap();
    assert!(
        stages
            .iter()
            .any(|s| matches!(s.action, Action::CarryAnimal { target: 42, .. }))
    );
    assert!(
        stages
            .iter()
            .any(|s| matches!(s.action, Action::CureMob { target: 42, .. }))
    );
}

#[test]
fn cure_refusals_have_dedicated_lines_and_other_refusals_stay_generic() {
    let no_bed = Reason::Refused("cure:no_bed".into()).line();
    assert_eq!(no_bed.key, "message.foundry_settlements.mobs_cure_no_bed");
    assert_eq!(no_bed.to_english(), "No free hospital bed");
    let no_apple = Reason::Refused("cure:no_apple".into()).line();
    assert_eq!(no_apple.key, "message.foundry_settlements.mobs_cure_no_apple");
    assert_eq!(no_apple.to_english(), "Waiting for a golden apple");
    let no_doctor = Reason::Refused("cure:no_doctor".into()).line();
    assert_eq!(no_doctor.key, "message.foundry_settlements.mobs_cure_no_doctor");
    assert_eq!(no_doctor.to_english(), "No doctor able to cure");
    assert_eq!(
        Reason::Refused("patient is not in bed".into()).line().to_english(),
        "Refused: patient is not in bed"
    );
}

#[test]
fn no_eligible_doctor_notifies_once_without_a_job_and_rearms_after_clear() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    camp.colonists[0].set_skill(Work::Doctor, 2);
    camp.rt.downed_animals.push(crate::core::Creature {
        handle: 42,
        kind: "minecraft:zombie_villager".into(),
        pos: [0.5, 64.0, 0.5],
        downed: true,
        ..Default::default()
    });
    let w = TestWorld::default();
    let mut board = Vec::new();
    cure::plan(&mut camp, &w, &mut board);
    assert!(board.is_empty(), "an ineligible doctor must not leave a cure job");
    assert_eq!(camp.rt.notices.len(), 1);
    assert_eq!(camp.rt.notices[0].to_english(), "No doctor able to cure");

    cure::plan(&mut camp, &w, &mut board);
    assert_eq!(camp.rt.notices.len(), 1, "replanning must not repeat the notice");

    camp.rt.downed_animals.clear();
    cure::plan(&mut camp, &w, &mut board);
    camp.rt.downed_animals.push(crate::core::Creature {
        handle: 43,
        kind: "minecraft:zombie_villager".into(),
        pos: [0.5, 64.0, 0.5],
        downed: true,
        ..Default::default()
    });
    cure::plan(&mut camp, &w, &mut board);
    assert_eq!(camp.rt.notices.len(), 2, "a new no-doctor transition must notify again");
    assert!(board.is_empty());
}

#[test]
fn missing_golden_apple_uses_the_dedicated_cure_refusal() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    let bed = [1, 64, 0];
    camp.rt.beds.push(bed);
    camp.rt.doctor_beds.push(bed);
    let job = Job {
        key: JobKey::Cure { target: 42 },
        at: [0, 64, 0],
        urgent: true,
        detail: Detail::Cure {
            kind: "minecraft:zombie_villager".into(),
            bed,
        },
    };
    let w = TestWorld { missing_apple: true, ..Default::default() };
    let cargo = w.cargo(camp.colonists[0].id);
    assert_eq!(
        cure::stage(
            &mut camp,
            0,
            &job,
            &w,
            &cargo,
            &mut Vec::new(),
            &mut Vec::new()
        ),
        Err(Reason::Refused("cure:no_apple".into()))
    );
}

#[test]
fn claim_discovery_plans_distant_patients_and_deduplicates_nearby() {
    for pos in [[60.5, 64.0, 0.5], [0.5, 120.0, 0.5]] {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.enlist(1, "Ada", 0);
        camp.colonists[0].set_skill(Work::Doctor, 3);
        let bed = [1, 64, 0];
        camp.rt.beds.push(bed);
        camp.rt.doctor_beds.push(bed);
        let patient = crate::core::Creature { handle: 42, kind: "minecraft:zombie_villager".into(), pos, downed: true, ..Default::default() };
        let w = TestWorld { patients: vec![patient.clone()], ..Default::default() };
        let mut board = Vec::new();
        cure::plan(&mut camp, &w, &mut board);
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].at, crate::core::camp::block_of(pos));
        assert!(matches!(board[0].key, JobKey::Cure { target: 42 }));
        camp.rt.downed_animals.push(patient);
        board.clear();
        cure::plan(&mut camp, &w, &mut board);
        assert_eq!(board.len(), 1);
    }
}

#[test]
fn out_of_claim_or_invalid_patients_cannot_trigger_notice() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let w = TestWorld { patients: vec![
        crate::core::Creature { handle: 42, kind: "minecraft:zombie_villager".into(), pos: [1000.0, 64.0, 0.0], downed: true, ..Default::default() },
        crate::core::Creature { handle: 43, kind: "minecraft:zombie_villager".into(), pos: [0.0, 64.0, 0.0], downed: false, ..Default::default() },
    ], ..Default::default() };
    let mut board = Vec::new();
    cure::plan(&mut camp, &w, &mut board);
    assert!(board.is_empty());
    assert!(camp.rt.notices.is_empty());
}

#[test]
fn discovered_patient_resumes_saved_treatment_without_more_supplies() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    camp.colonists[0].set_skill(Work::Doctor, 3);
    let bed = [1, 64, 0];
    camp.cures.push(Treatment { zombie: 42, bed, started: 10, progress: 5 });
    let mut loaded: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    loaded.rt.beds.push(bed);
    loaded.rt.doctor_beds.push(bed);
    let w = TestWorld { patients: vec![crate::core::Creature { handle: 42, kind: "minecraft:zombie_villager".into(), pos: [60.0, 120.0, 0.0], downed: true, ..Default::default() }], ..Default::default() };
    let mut board = Vec::new();
    cure::plan(&mut loaded, &w, &mut board);
    assert_eq!(board.len(), 1);
    let mut stages = Vec::new();
    cure::stage(&mut loaded, 0, &board[0], &w, &Counts::new(), &mut stages, &mut Vec::new()).unwrap();
    assert_eq!(stages.len(), 1);
    assert!(matches!(stages[0].action, Action::CureMob { target: 42, .. }));
}

#[test]
fn planner_caches_only_valid_patients_even_without_a_doctor() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let w = TestWorld { patients: vec![
        crate::core::Creature { handle: 42, kind: "minecraft:zombie_villager".into(), pos: [60.0, 64.0, 0.0], downed: true, ..Default::default() },
        crate::core::Creature { handle: 43, kind: "minecraft:zombie_villager".into(), pos: [1000.0, 64.0, 0.0], downed: true, ..Default::default() },
    ], ..Default::default() };
    cure::plan(&mut camp, &w, &mut Vec::new());
    assert_eq!(camp.rt.cure_candidates, vec![(42, 42)]);
    cure::plan(&mut camp, &TestWorld::default(), &mut Vec::new());
    assert!(camp.rt.cure_candidates.is_empty());
}
