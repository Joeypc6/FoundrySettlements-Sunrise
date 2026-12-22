//! `animals_tests::train` (specs/ANIMALS.md 5.8, H5).

use super::super::data::{AnimalDef, Trainability};
use super::super::train::{TRAIN_COOLDOWN, XP_TRAIN, apply_step, can_learn, chance, learnt, next_wanted, steps};
use super::super::{AnimalData, HerdAnimal, Marks, Owner, Trainable, handle_of};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, Detail, JobKey};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    time: u64,
    creatures: Vec<Creature>,
    containers: HashMap<Pos, Counts>,
    defs: HashMap<String, AnimalDef>,
    animal_data: HashMap<u64, AnimalData>,
    train_calls: Vec<(ColonistId, u64, String, Trainable)>,
    train_result: bool,
}

impl World for TestWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, _p: Pos) -> BlockView {
        BlockView::Air
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.get(&p).cloned()
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn creatures(&self, _center: Pos, _radius: i32) -> Vec<Creature> {
        self.creatures.clone()
    }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn set_animal_data(&mut self, handle: u64, data: &AnimalData) -> bool {
        self.animal_data.insert(handle, data.clone());
        true
    }
    fn train_animal(&mut self, c: ColonistId, handle: u64, item: &str, trainable: Trainable) -> Result<bool, Reason> {
        self.train_calls.push((c, handle, item.to_owned(), trainable));
        Ok(self.train_result)
    }
}

fn dog_def(trainability: Trainability, body_size: f32) -> AnimalDef {
    AnimalDef {
        wildness: Some(0.25),
        foods: Some(vec!["minecraft:beef".into()]),
        trainability: Some(trainability),
        body_size: Some(body_size),
        pen: Some(false),
        ..Default::default()
    }
}

#[test]
fn steps_and_gates_match_spec_table() {
    assert_eq!(steps(Trainable::Obedience), 3);
    assert_eq!(steps(Trainable::Release), 5);
    assert_eq!(steps(Trainable::Rescue), 5);
    assert_eq!(steps(Trainable::Haul), 7);

    let data = AnimalData::default();
    let none = dog_def(Trainability::None, 1.0);
    let simple = dog_def(Trainability::Simple, 1.0);
    for t in Trainable::ALL {
        assert!(!can_learn(&none, &data, t));
        assert!(!can_learn(&simple, &data, t), "simple learns none of the four trainables");
    }

    let inter = dog_def(Trainability::Intermediate, 1.0);
    assert!(can_learn(&inter, &data, Trainable::Obedience));
    assert!(!can_learn(&inter, &data, Trainable::Release), "Release requires Obedience");
    assert!(!can_learn(&inter, &data, Trainable::Rescue));
    assert!(!can_learn(&inter, &data, Trainable::Haul));

    let mut obedient = AnimalData::default();
    obedient.training[Trainable::Obedience.index()] = steps(Trainable::Obedience);
    assert!(learnt(&obedient, Trainable::Obedience));
    assert!(can_learn(&inter, &obedient, Trainable::Release));
    assert!(!can_learn(&inter, &obedient, Trainable::Rescue), "Rescue needs Advanced");
    assert!(!can_learn(&inter, &obedient, Trainable::Haul), "Haul needs Advanced");

    // Size gates for Advanced: Rescue >= 0.6, Haul >= 0.4.
    let tiny = dog_def(Trainability::Advanced, 0.35);
    assert!(!can_learn(&tiny, &obedient, Trainable::Haul));
    assert!(!can_learn(&tiny, &obedient, Trainable::Rescue));

    let small = dog_def(Trainability::Advanced, 0.5);
    assert!(can_learn(&small, &obedient, Trainable::Haul));
    assert!(!can_learn(&small, &obedient, Trainable::Rescue));

    let medium = dog_def(Trainability::Advanced, 0.6);
    assert!(can_learn(&medium, &obedient, Trainable::Haul));
    assert!(can_learn(&medium, &obedient, Trainable::Rescue));
}

#[test]
fn chance_formula_and_bonded_5x_multiplier() {
    let eps = 1e-5;
    // s=0, wildness=0.0: (0.10 + 0) * 1.5 = 0.15; bonded x5 = 0.75.
    assert!((chance(0, 0.0, false) - 0.15).abs() < eps);
    assert!((chance(0, 0.0, true) - 0.75).abs() < eps);

    // s=10, wildness=0.5: (0.10 + 0.50) * 1.0 = 0.60; bonded x5 clamped to 1.0.
    assert!((chance(10, 0.5, false) - 0.60).abs() < eps);
    assert!((chance(10, 0.5, true) - 1.0).abs() < eps);

    // s=20, wildness=1.0: (0.10 + 1.00) * 0.5 = 0.55; bonded x5 clamped to 1.0.
    assert!((chance(20, 1.0, false) - 0.55).abs() < eps);
    assert!((chance(20, 1.0, true) - 1.0).abs() < eps);
}

#[test]
fn plan_stage_and_act_for_training_job() {
    let mut camp = Camp::new(1, "TrainTest", [0, 64, 0]);
    camp.colony_id = 3;
    let c = camp.enlist(101, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    let uuid = 0xAA01u128;
    let handle = handle_of(uuid);

    let mut data = AnimalData {
        owner: Some(Owner::Colony(3)),
        train_want: [true, true, false, false],
        ..Default::default()
    };
    let def = dog_def(Trainability::Advanced, 0.8);

    camp.herd.push(HerdAnimal {
        uuid,
        kind: "minecraft:wolf".into(),
        name: "wolf".into(),
        pos: [4, 64, 4],
        marks: Marks::default(),
        pen: None,
        data: data.clone(),
        ..Default::default()
    });
    camp.rt.tamed_animals.push(Creature {
        handle,
        kind: "minecraft:wolf".into(),
        pos: [4.0, 64.0, 4.0],
        tamed: true,
        owner: Some(Owner::Colony(3)),
        ..Default::default()
    });

    let mut w = TestWorld { time: 1000, train_result: true, ..Default::default() };
    w.defs.insert("minecraft:wolf".into(), def.clone());
    w.animal_data.insert(handle, data.clone());

    let mut board = Vec::new();
    super::super::train::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].key, JobKey::Train { target: handle });
    assert_eq!(
        board[0].detail,
        Detail::Train { kind: "minecraft:wolf".into(), food: "minecraft:beef".into(), trainable: Trainable::Obedience }
    );

    // Without food in stock, staging reports WaitingFor("minecraft:beef").
    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    let err = super::super::train::stage(&mut camp, 0, &board[0], &w, &Counts::new(), &mut stages, &mut reserved).unwrap_err();
    assert_eq!(err, Reason::WaitingFor("minecraft:beef".into()));

    // With food in stockpile, staging queues fetch + TrainAnimal.
    camp.rt.stockpiles.push([1, 64, 1]);
    w.containers.insert([1, 64, 1], Counts::from([("minecraft:beef".into(), 4)]));
    stages.clear();
    reserved.clear();
    super::super::train::stage(&mut camp, 0, &board[0], &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert!(matches!(
        stages.last().map(|s| &s.action),
        Some(Action::TrainAnimal { target, item, trainable })
            if *target == handle && item == "minecraft:beef" && *trainable == Trainable::Obedience
    ));

    // Acting calls train_animal, grants 6 Handling XP, and updates the herd row.
    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    w.animal_data.remove(&handle); // exercise fallback in act
    let action = Action::TrainAnimal { target: handle, item: "minecraft:beef".into(), trainable: Trainable::Obedience };
    assert!(super::super::train::act(&mut camp, 0, &mut w, &action, 1000).unwrap());
    assert_eq!(w.train_calls, vec![(c, handle, "minecraft:beef".into(), Trainable::Obedience)]);
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + XP_TRAIN);
    assert_eq!(camp.herd[0].data.training[Trainable::Obedience.index()], 1);
    assert_eq!(camp.herd[0].data.next_train, 1000 + TRAIN_COOLDOWN);

    // Cooldown prevents re-planning before next_train.
    w.animal_data.insert(handle, camp.herd[0].data.clone());
    board.clear();
    super::super::train::plan(&camp, &w, &mut board);
    assert!(board.is_empty(), "on cooldown");

    // Once Obedience is learnt, next_wanted advances to Release.
    assert!(apply_step(&mut data, &def, Trainable::Obedience, 100));
    assert!(apply_step(&mut data, &def, Trainable::Obedience, 7000));
    assert!(apply_step(&mut data, &def, Trainable::Obedience, 14000));
    assert!(learnt(&data, Trainable::Obedience));
    assert_eq!(next_wanted(&def, &data), Some(Trainable::Release));

    // Rule off blocks planning.
    camp.rt.animal_rules.training = false;
    w.time = 50_000;
    board.clear();
    super::super::train::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
}

#[test]
fn save_round_trip_and_old_save_defaults() {
    let mut camp = Camp::new(1, "TrainSave", [0, 64, 0]);
    camp.herd.push(HerdAnimal {
        uuid: 77,
        kind: "minecraft:horse".into(),
        name: "Maple".into(),
        pos: [2, 64, 2],
        marks: Marks::default(),
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            training: [3, 2, 0, 0],
            train_want: [true, true, false, false],
            next_train: 12_000,
            decay_at: 300_000,
            ..Default::default()
        },
        ..Default::default()
    });
    let json = serde_json::to_string(&camp).unwrap();
    let back: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(back.herd[0].data.training, [3, 2, 0, 0]);
    assert_eq!(back.herd[0].data.train_want, [true, true, false, false]);
    assert_eq!(back.herd[0].data.next_train, 12_000);
    assert_eq!(back.herd[0].data.decay_at, 300_000);

    // Old AnimalData JSON without next_train / train_want deserializes with defaults.
    let old: AnimalData = serde_json::from_str(r#"{"training":[1,0,0,0],"decay_at":500}"#).unwrap();
    assert_eq!(old.training, [1, 0, 0, 0]);
    assert_eq!(old.train_want, [false; 4]);
    assert_eq!(old.next_train, 0);
}
