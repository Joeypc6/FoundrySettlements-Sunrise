//! S0 camp filter, pasture, hunting and ranching tests (specs/ANIMALS.md 0.3).

use super::super::data::{self, AnimalDef, Product, ProductType};
use super::super::{Owner, ranch};
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::events::{Guest, Role};
use crate::core::jobs::{Detail, JobKey};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    time: u64,
    creatures: Vec<Creature>,
    containers: HashMap<Pos, Counts>,
    defs: HashMap<String, AnimalDef>,
    guests: HashMap<u128, Vec3>,
}

impl World for TestWorld {
    fn time(&self) -> u64 {
        self.time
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
    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let r = radius as f64;
        self.creatures
            .iter()
            .filter(|c| (c.pos[0] - around[0] as f64).abs() <= r && (c.pos[2] - around[2] as f64).abs() <= r)
            .cloned()
            .collect()
    }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        self.guests.get(&uuid).copied()
    }
}

fn camp_at(center: Pos) -> Camp {
    Camp::new(1, "TestCamp", center)
}

fn pasture(id: u32, min: Pos, max: Pos) -> Zone {
    Zone { name: None, id, kind: ZoneKind::Pasture, min, max }
}

fn mob(handle: u64, kind: &str, pos: Vec3, hostile: bool) -> Creature {
    Creature { handle, kind: kind.into(), pos, hostile, can_breed: !hostile, woolly: kind == "minecraft:sheep", ..Default::default() }
}

#[test]
fn corpse_downed_spider_and_tamed_zombie_are_no_threats_and_not_counted() {
    let center = [0, 64, 0];
    let mut camp = camp_at(center);
    let mut w = TestWorld::default();

    let mut body = mob(1, "minecraft:zombie", [2.0, 64.0, 2.0], true);
    body.corpse = true;
    let mut downed_spider = mob(2, "minecraft:spider", [3.0, 64.0, 2.0], true);
    downed_spider.downed = true;
    let mut tamed_zombie = mob(3, "minecraft:zombie", [4.0, 64.0, 2.0], true);
    tamed_zombie.tamed = true;
    tamed_zombie.owner = Some(Owner::Colony(1));

    w.creatures = vec![body, downed_spider, tamed_zombie];
    camp.watch(&w);
    assert!(camp.rt.threats.is_empty(), "body, downed spider and tamed zombie are no threats");
    assert_eq!(camp.rt.dead_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![1]);
    assert_eq!(camp.rt.downed_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![2]);
    assert_eq!(camp.rt.tamed_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![3]);

    // Refugee threat count (core/events.rs) ignores them and marks the refugee sheltered.
    let refugee_id = 42;
    w.guests.insert(refugee_id, [0.5, 64.0, 0.5]);
    camp.trade.guests.push(Guest {
        uuid: refugee_id,
        name: "Rina".into(),
        role: Role::Refugee { skill: Work::Farm, level: 2, sheltered: None },
        arrived: 0,
        leaves: 10_000,
        edge: [20, 64, 0],
        ..Default::default()
    });
    camp.guests_step(&mut w, 100);
    assert!(matches!(camp.trade.guests[0].role, Role::Refugee { sheltered: Some(100), .. }));

    // A standing wild zombie IS a threat and stops a new refugee from sheltering.
    w.creatures.push(mob(4, "minecraft:zombie", [5.0, 64.0, 2.0], true));
    camp.watch(&w);
    assert_eq!(camp.rt.threats.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![4]);
    let refugee2 = 43;
    w.guests.insert(refugee2, [0.5, 64.0, 0.5]);
    camp.trade.guests.push(Guest {
        uuid: refugee2,
        name: "Bram".into(),
        role: Role::Refugee { skill: Work::Farm, level: 2, sheltered: None },
        arrived: 0,
        leaves: 10_000,
        edge: [20, 64, 0],
        ..Default::default()
    });
    camp.guests_step(&mut w, 120);
    assert!(matches!(camp.trade.guests[1].role, Role::Refugee { sheltered: None, .. }));
}

#[test]
fn downed_corpse_or_tamed_pig_is_not_hunted() {
    let mut camp = camp_at([0, 64, 0]);
    let mut w = TestWorld::default();

    let wild_pig = mob(10, "minecraft:pig", [6.0, 64.0, 0.0], false);
    let mut downed_pig = mob(11, "minecraft:pig", [7.0, 64.0, 0.0], false);
    downed_pig.downed = true;
    let mut tamed_pig = mob(12, "minecraft:pig", [8.0, 64.0, 0.0], false);
    tamed_pig.tamed = true;
    tamed_pig.owner = Some(Owner::Player(9));
    let mut dead_pig = mob(13, "minecraft:pig", [9.0, 64.0, 0.0], false);
    dead_pig.corpse = true;

    w.creatures = vec![wild_pig, downed_pig, tamed_pig, dead_pig];
    camp.watch(&w);

    assert_eq!(camp.rt.wild.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![10]);
    assert_eq!(camp.rt.downed_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![11]);
    assert_eq!(camp.rt.tamed_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![12]);
    assert_eq!(camp.rt.dead_animals.iter().map(|c| c.handle).collect::<Vec<_>>(), vec![13]);
}

#[test]
fn downed_or_baby_sheep_is_not_shorn_or_bred() {
    let mut camp = camp_at([0, 64, 0]);
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    let chest = [1, 64, 1];
    camp.rt.stockpiles.push(chest);

    let mut w = TestWorld::default();
    w.containers.insert(chest, Counts::from([("minecraft:wheat".to_owned(), 8)]));

    let adult_wild = mob(20, "minecraft:sheep", [2.5, 64.0, 2.5], false);
    let mut adult_tamed = mob(21, "minecraft:sheep", [3.5, 64.0, 2.5], false);
    adult_tamed.tamed = true;
    adult_tamed.owner = Some(Owner::Colony(1));
    let mut downed_sheep = mob(22, "minecraft:sheep", [4.5, 64.0, 2.5], false);
    downed_sheep.downed = true;
    let mut baby_sheep = mob(23, "minecraft:sheep", [5.5, 64.0, 2.5], false);
    baby_sheep.baby = true;
    let mut corpse_sheep = mob(24, "minecraft:sheep", [6.5, 64.0, 2.5], false);
    corpse_sheep.corpse = true;

    w.creatures = vec![adult_wild, adult_tamed, downed_sheep, baby_sheep, corpse_sheep];
    camp.watch(&w);

    let seen_in_pasture: Vec<u64> = camp.rt.animals.iter().map(|(_, c)| c.handle).collect();
    assert_eq!(seen_in_pasture, vec![20, 21, 23]);

    let mut board = Vec::new();
    ranch::plan(&camp, &w, &mut board);

    let shorn: Vec<u64> = board
        .iter()
        .filter_map(|j| match j.key {
            JobKey::Shear { target } => Some(target),
            _ => None,
        })
        .collect();
    assert_eq!(shorn, vec![20, 21], "downed, corpse and baby sheep are not shorn");

    let breed: Vec<[u64; 2]> = board
        .iter()
        .filter_map(|j| match &j.detail {
            Detail::Breed { pair, .. } => Some(*pair),
            _ => None,
        })
        .collect();
    assert_eq!(breed, vec![[20, 21]], "babies are skipped when breeding");
}

#[test]
fn axolotl_and_modded_water_animal_are_seen_and_use_data_food_and_woolly() {
    let axolotl_def = AnimalDef {
        foods: Some(vec!["minecraft:tropical_fish_bucket".into()]),
        ..Default::default()
    };
    let water_def = AnimalDef {
        foods: Some(vec!["minecraft:kelp".into()]),
        products: Some(vec![Product {
            kind: ProductType::Shear,
            tool: Some("minecraft:shears".into()),
            result: "somemod:sea_fleece".into(),
            count: 1,
            extra: Vec::new(),
            interval: 24000,
        }]),
        ..Default::default()
    };

    // Water categories are kept only when listed in the data map.
    assert!(!data::is_tracked_creature(false, false, None));
    assert!(data::is_tracked_creature(false, false, Some(&axolotl_def)));
    assert!(data::is_tracked_creature(false, false, Some(&water_def)));

    // Woolly comes from a shear product row, with vanilla sheep fallback when unlisted.
    assert!(!data::is_woolly("minecraft:axolotl", Some(&axolotl_def)));
    assert!(data::is_woolly("somemod:sea_sheep", Some(&water_def)));
    assert!(data::is_woolly("minecraft:sheep", None));
    assert!(!data::is_woolly("minecraft:sheep", Some(&AnimalDef::default())));

    // Breed food comes from foods[0], falling back to the vanilla table for tags and unlisted kinds.
    assert_eq!(data::breed_food("minecraft:axolotl", Some(&axolotl_def)).as_deref(), Some("minecraft:tropical_fish_bucket"));
    assert_eq!(data::breed_food("somemod:sea_sheep", Some(&water_def)).as_deref(), Some("minecraft:kelp"));
    let chicken_def = AnimalDef { foods: Some(vec!["#minecraft:chicken_food".into()]), ..Default::default() };
    assert_eq!(data::breed_food("minecraft:chicken", Some(&chicken_def)).as_deref(), Some("minecraft:wheat_seeds"));
    assert_eq!(data::breed_food("minecraft:cow", None).as_deref(), Some("minecraft:wheat"));

    // People are hard-refused.
    assert!(data::is_refused_kind("minecraft:player"));
    assert!(data::is_refused_kind("foundry_settlements:colonist"));
    assert!(data::is_refused_kind("foundry_settlements:barbarian"));
    assert!(!data::is_refused_kind("minecraft:axolotl"));

    let mut camp = camp_at([0, 64, 0]);
    camp.zones.push(pasture(2, [0, 64, 0], [10, 64, 10]));
    let chest = [1, 64, 1];
    camp.rt.stockpiles.push(chest);

    let mut w = TestWorld::default();
    w.defs.insert("minecraft:axolotl".into(), axolotl_def.clone());
    w.defs.insert("somemod:sea_sheep".into(), water_def.clone());
    w.containers.insert(
        chest,
        Counts::from([("minecraft:tropical_fish_bucket".to_owned(), 4), ("minecraft:kelp".to_owned(), 4)]),
    );

    let mut s1 = mob(32, "somemod:sea_sheep", [4.5, 64.0, 2.5], false);
    s1.woolly = data::is_woolly("somemod:sea_sheep", Some(&water_def));
    let mut s2 = mob(33, "somemod:sea_sheep", [5.5, 64.0, 2.5], false);
    s2.woolly = data::is_woolly("somemod:sea_sheep", Some(&water_def));
    w.creatures = vec![
        mob(30, "minecraft:axolotl", [2.5, 64.0, 2.5], false),
        mob(31, "minecraft:axolotl", [3.5, 64.0, 2.5], false),
        s1,
        s2,
    ];
    camp.watch(&w);
    assert_eq!(camp.rt.animals.len(), 4, "axolotls and modded water animals are seen in the pasture");

    let mut board = Vec::new();
    ranch::plan(&camp, &w, &mut board);
    assert!(board.iter().any(|j| matches!(&j.detail, Detail::Breed { food, pair } if food == "minecraft:tropical_fish_bucket" && *pair == [30, 31])));
    assert!(board.iter().any(|j| matches!(&j.detail, Detail::Breed { food, pair } if food == "minecraft:kelp" && *pair == [32, 33])));
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Shear { target: 32 })));
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Shear { target: 33 })));
}
