//! `animals_tests::decay` (specs/ANIMALS.md 5.8, H5).

use super::super::bond::BONDED_ANIMAL_LOST;
use super::super::data::{AnimalDef, Trainability};
use super::super::train::{apply_step, decay, decay_interval};
use super::super::{AnimalData, HerdAnimal, Marks, MasterRef, Owner, Trainable, handle_of};
use crate::core::camp::Camp;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::HashMap;

#[derive(Default)]
struct DecayWorld {
    defs: HashMap<String, AnimalDef>,
    written: Vec<(u64, AnimalData)>,
    released: Vec<u64>,
}

impl World for DecayWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, _p: Pos) -> BlockView {
        BlockView::Air
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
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
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn set_animal_data(&mut self, handle: u64, data: &AnimalData) -> bool {
        self.written.push((handle, data.clone()));
        true
    }
    fn release_animal(&mut self, handle: u64) {
        self.released.push(handle);
    }
}

fn def_with(wildness: f32, pen: bool) -> AnimalDef {
    AnimalDef {
        wildness: Some(wildness),
        pen: Some(pen),
        trainability: Some(Trainability::Advanced),
        body_size: Some(1.0),
        ..Default::default()
    }
}

#[test]
fn decay_interval_scales_12_to_6_days_by_wildness() {
    assert_eq!(decay_interval(&def_with(0.0, false)), 288_000);
    assert_eq!(decay_interval(&def_with(0.5, false)), 216_000);
    assert_eq!(decay_interval(&def_with(1.0, false)), 144_000);
}

#[test]
fn decay_order_highest_trainable_first_then_tameness_loss() {
    let def = def_with(0.5, false); // interval = 216_000
    let step = decay_interval(&def);
    let mut data = AnimalData {
        owner: Some(Owner::Colony(1)),
        training: [1, 1, 1, 1],
        decay_at: step,
        ..Default::default()
    };

    // Haul -> Rescue -> Release -> Obedience -> wild!
    assert!(!decay(&mut data, &def, step));
    assert_eq!(data.training, [1, 1, 1, 0]);
    assert!(!decay(&mut data, &def, step * 2));
    assert_eq!(data.training, [1, 1, 0, 0]);
    assert!(!decay(&mut data, &def, step * 3));
    assert_eq!(data.training, [1, 0, 0, 0]);
    assert!(!decay(&mut data, &def, step * 4));
    assert_eq!(data.training, [0, 0, 0, 0]);
    assert!(data.owner.is_some());

    // Next decay removes tameness.
    assert!(decay(&mut data, &def, step * 5));
    assert_eq!(data.owner, None);
    assert_eq!(data.training, [0, 0, 0, 0]);
}

#[test]
fn pen_and_low_wildness_exemptions() {
    // Pen animals never decay steps or tameness.
    let pen_def = def_with(0.6, true);
    let mut pen_data = AnimalData {
        owner: Some(Owner::Colony(1)),
        training: [3, 2, 0, 0],
        decay_at: 100,
        ..Default::default()
    };
    assert!(!decay(&mut pen_data, &pen_def, 10_000_000));
    assert_eq!(pen_data.training, [3, 2, 0, 0]);
    assert!(pen_data.owner.is_some());

    // Low wildness (<= 0.101) loses trained steps, but never loses tameness.
    let tame_def = def_with(0.101, false);
    let step = decay_interval(&tame_def);
    let mut tame_data = AnimalData {
        owner: Some(Owner::Colony(1)),
        training: [1, 0, 0, 0],
        decay_at: step,
        ..Default::default()
    };
    assert!(!decay(&mut tame_data, &tame_def, step));
    assert_eq!(tame_data.training, [0, 0, 0, 0]);
    assert!(tame_data.owner.is_some());
    assert!(!decay(&mut tame_data, &tame_def, step * 10));
    assert!(tame_data.owner.is_some(), "wildness <= 0.101 never loses tameness");
}

#[test]
fn successful_training_step_restarts_decay_clock() {
    let def = def_with(0.5, false);
    let interval = decay_interval(&def);
    let mut data = AnimalData {
        owner: Some(Owner::Colony(1)),
        decay_at: 50_000,
        ..Default::default()
    };
    assert!(apply_step(&mut data, &def, Trainable::Obedience, 40_000));
    assert_eq!(data.decay_at, 40_000 + interval);
    assert!(!decay(&mut data, &def, 50_000));
    assert_eq!(data.training[Trainable::Obedience.index()], 1);
}

#[test]
fn camp_tick_releases_decayed_animal_and_fires_bonded_lost_thought() {
    let mut camp = Camp::new(1, "DecayTest", [0, 64, 0]);
    camp.colony_id = 1;
    let c = camp.enlist(202, "Bea", 0);
    camp.colonists[0].traits.clear();
    let uuid = 0xDE01u128;
    let handle = handle_of(uuid);

    let def = def_with(0.5, false);
    let step = decay_interval(&def);
    camp.herd.push(HerdAnimal {
        uuid,
        kind: "minecraft:wolf".into(),
        name: "Bramble".into(),
        pos: [3, 64, 3],
        marks: Marks::default(),
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            bonded: Some(MasterRef::Colonist(c.0)),
            master: Some(MasterRef::Colonist(c.0)),
            training: [0, 0, 0, 0],
            decay_at: step,
            ..Default::default()
        },
        ..Default::default()
    });

    let mut w = DecayWorld::default();
    w.defs.insert("minecraft:wolf".into(), def);

    super::super::train::tick(&mut camp, &mut w, step);
    assert!(camp.herd.is_empty(), "gone-wild animal dropped from herd");
    assert_eq!(w.released, vec![handle]);
    assert!(
        camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_ANIMAL_LOST.key),
        "bonded colonist gets bonded_animal_lost when animal decays wild"
    );
}
