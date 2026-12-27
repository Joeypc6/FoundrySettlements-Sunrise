//! `animals_tests::bond` (specs/ANIMALS.md 6, B1).

use super::super::bond::{
    BONDED_ANIMAL_DIED, BONDED_ANIMAL_LOST, BONDED_MASTER, BONDED_NOT_MASTER, Cause, NUZZLED, apply_bond, lost, nuzzle,
    nuzzle_chance, pet_name, tick, try_bond,
};
use super::super::data;
use super::super::{AnimalData, CorpseState, Flags, HerdAnimal, Marks, MasterRef, Owner};
use crate::core::camp::Camp;
use crate::core::people::Trait;
use crate::core::thoughts::{self, DAY, SCALE};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};

struct EmptyWorld;

impl World for EmptyWorld {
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
}

#[test]
fn bond_chances_and_one_bond_per_animal() {
    let cases = [
        (Cause::Tamed, 1_000),
        (Cause::Trained, 700),
        (Cause::Tended, 400),
        (Cause::Near, 100),
    ];
    for (cause, threshold) in cases {
        let mut miss = AnimalData::default();
        assert!(!try_bond(&mut miss, MasterRef::Colonist(1), cause, threshold), "roll == threshold misses");
        assert_eq!(miss.bonded, None);

        let mut hit = AnimalData::default();
        assert!(try_bond(&mut hit, MasterRef::Colonist(1), cause, threshold - 1), "roll == threshold - 1 bonds");
        assert_eq!(hit.bonded, Some(MasterRef::Colonist(1)));
        assert_eq!(hit.master, Some(MasterRef::Colonist(1)), "bonded person becomes master by default");

        // Second bond attempt is refused (one bond per animal).
        assert!(!try_bond(&mut hit, MasterRef::Colonist(2), Cause::Tamed, 0));
        assert_eq!(hit.bonded, Some(MasterRef::Colonist(1)));
    }

    // Corpse cannot bond.
    let mut dead = AnimalData { corpse: Some(CorpseState::default()), ..Default::default() };
    assert!(!try_bond(&mut dead, MasterRef::Colonist(1), Cause::Tamed, 0));
    assert!(!apply_bond(&mut dead, MasterRef::Colonist(1)));
    assert!(!pet_name(0x1234).is_empty());
}

#[test]
fn master_and_not_master_thoughts_flip_cleanly() {
    let mut camp = Camp::new(1, "BondFlip", [0, 64, 0]);
    let c1 = camp.enlist(1, "Ada", 0);
    let c2 = camp.enlist(2, "Ben", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[1].traits.clear();
    let mut w = EmptyWorld;

    camp.herd.push(HerdAnimal {
        uuid: 10,
        kind: "minecraft:wolf".into(),
        name: "Clover".into(),
        pos: [1, 64, 1],
        marks: Marks::default(),
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            bonded: Some(MasterRef::Colonist(c1.0)),
            master: Some(MasterRef::Colonist(c1.0)),
            ..Default::default()
        },
        ..Default::default()
    });

    tick(&mut camp, &mut w, 100);
    assert_eq!(camp.colonists[0].thoughts.total(100, &camp.colonists[0].traits), 5 * SCALE);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_MASTER.key));
    assert!(!camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_NOT_MASTER.key));

    // Reassign master to another colonist: flips from +5 to -3.
    camp.herd[0].data.master = Some(MasterRef::Colonist(c2.0));
    tick(&mut camp, &mut w, 200);
    assert_eq!(camp.colonists[0].thoughts.total(200, &camp.colonists[0].traits), -3 * SCALE);
    assert!(!camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_MASTER.key));
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_NOT_MASTER.key));

    // Reassign back: flips back to +5.
    camp.herd[0].data.master = Some(MasterRef::Colonist(c1.0));
    tick(&mut camp, &mut w, 300);
    assert_eq!(camp.colonists[0].thoughts.total(300, &camp.colonists[0].traits), 5 * SCALE);
}

#[test]
fn death_and_loss_thoughts_and_psychopath_nullification() {
    let mut camp = Camp::new(1, "BondLost", [0, 64, 0]);
    let normal = camp.enlist(1, "Ada", 0);
    let psycho = camp.enlist(2, "Vex", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[1].traits = vec![Trait::Psychopath];

    let data_normal = AnimalData { bonded: Some(MasterRef::Colonist(normal.0)), ..Default::default() };
    let data_psycho = AnimalData { bonded: Some(MasterRef::Colonist(psycho.0)), ..Default::default() };
    let data_player = AnimalData { bonded: Some(MasterRef::Player(999)), ..Default::default() };

    lost(&mut camp, &data_normal, true, 1000);
    assert_eq!(camp.colonists[0].thoughts.total(1000, &camp.colonists[0].traits), -8 * SCALE);
    assert_eq!(camp.colonists[0].thoughts.list[0].until, 1000 + 20 * DAY);

    lost(&mut camp, &data_normal, false, 1000);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_ANIMAL_DIED.key));
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_ANIMAL_LOST.key));
    assert_eq!(camp.colonists[0].thoughts.total(1000, &camp.colonists[0].traits), -16 * SCALE);

    // Player bonds never add colonist thoughts.
    let before = camp.colonists[0].thoughts.list.len();
    lost(&mut camp, &data_player, true, 1000);
    assert_eq!(camp.colonists[0].thoughts.list.len(), before);

    // Psychopath nullifies all five bond/nuzzle thoughts.
    let mut w = EmptyWorld;
    camp.herd.push(HerdAnimal {
        uuid: 20,
        kind: "minecraft:wolf".into(),
        name: "Pebble".into(),
        pos: [1, 64, 1],
        marks: Marks::default(),
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            bonded: Some(MasterRef::Colonist(psycho.0)),
            master: Some(MasterRef::Colonist(psycho.0)),
            ..Default::default()
        },
        ..Default::default()
    });
    tick(&mut camp, &mut w, 1000);
    lost(&mut camp, &data_psycho, true, 1000);
    lost(&mut camp, &data_psycho, false, 1000);
    assert!(!nuzzle(&mut camp, psycho.0, 1000));
    assert_eq!(camp.colonists[1].thoughts.total(1000, &camp.colonists[1].traits), 0);
}

#[test]
fn nuzzle_stacking_diminishing_returns_and_known_defs() {
    let mut camp = Camp::new(1, "BondNuzzle", [0, 64, 0]);
    let c = camp.enlist(1, "Ada", 0);
    camp.colonists[0].traits.clear();

    assert!(nuzzle(&mut camp, c.0, 100));
    // 1 stack: raw 4 * SCALE = 8.
    assert_eq!(camp.colonists[0].thoughts.total(100, &camp.colonists[0].traits), 4 * SCALE);

    assert!(nuzzle(&mut camp, c.0, 200));
    // 2 stacks (x0.5): (4 + 2) * SCALE = 12.
    assert_eq!(camp.colonists[0].thoughts.total(200, &camp.colonists[0].traits), 6 * SCALE);

    assert!(nuzzle(&mut camp, c.0, 300));
    // 3 stacks (x0.5): (4 + 2 + 1) * SCALE = 14.
    assert_eq!(camp.colonists[0].thoughts.total(300, &camp.colonists[0].traits), 7 * SCALE);

    // Stack limit is 10.
    for t in 0..15 {
        assert!(nuzzle(&mut camp, c.0, 400 + t));
    }
    let count = camp.colonists[0].thoughts.list.iter().filter(|t| t.key == NUZZLED.key).count();
    assert_eq!(count, 10);

    // Expires after 1 day.
    assert_eq!(camp.colonists[0].thoughts.total(400 + 15 + DAY, &camp.colonists[0].traits), 0);

    // Nuzzle probability helper.
    assert_eq!(nuzzle_chance(0, 200), 0.0);
    assert!((nuzzle_chance(10, 200) - 0.02).abs() < 1e-6);

    // All 5 thought defs are registered in `thoughts::KNOWN`.
    for key in [
        BONDED_MASTER.key,
        BONDED_NOT_MASTER.key,
        BONDED_ANIMAL_DIED.key,
        BONDED_ANIMAL_LOST.key,
        NUZZLED.key,
    ] {
        assert!(thoughts::find(key).is_some(), "missing thought def {key} in thoughts::KNOWN");
    }
}

#[test]
fn a_mod_mob_bonds_is_missed_and_reads_in_jade_as_a_cow_does() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/data_maps/entity_type/animal.json");
    let map: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let seen = ["minecraft:cow", "elephant:elephant"].map(|kind| {
        let row = &map["values"][kind];
        let def = data::decode(row.get("value").unwrap_or(row)).unwrap();
        let mut animal = AnimalData { owner: Some(Owner::Colony(1)), down_until: 140, ..Default::default() };
        assert!(try_bond(&mut animal, MasterRef::Colonist(1), Cause::Tamed, 0), "{kind}: the bond that sends the hearts");

        let mut camp = Camp::new(1, "ModBond", [0, 64, 0]);
        camp.enlist(1, "Ada", 0);
        camp.colonists[0].traits.clear();
        camp.herd.push(HerdAnimal { uuid: 30, kind: kind.into(), name: "Clover".into(), pos: [1, 64, 1], data: animal.clone(), ..Default::default() });
        tick(&mut camp, &mut EmptyWorld, 100);
        let pleased = camp.colonists[0].thoughts.total(100, &camp.colonists[0].traits);
        lost(&mut camp, &animal, true, 100);
        assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == BONDED_ANIMAL_DIED.key), "{kind}");

        let flags = Flags { downed: true, mad: true, ..Flags::default() };
        let jade: Vec<String> = crate::core::jade_view::lines(flags, &animal, Some(&def), Some("Dawn"), Some("Ada"), false, false, 100)
            .iter()
            .map(crate::core::line::Line::to_english)
            .collect();
        for want in ["Downed, wakes in 2 s", "Tamed: Dawn", "Provoked", "Bonded to Ada"] {
            assert!(jade.iter().any(|line| line == want), "{kind}: no `{want}` in {jade:?}");
        }
        (pleased, jade)
    });
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[1].0, 5 * SCALE);
}
