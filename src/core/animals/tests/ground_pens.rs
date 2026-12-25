//! `animals_tests::ground_pens`: a pen marked on its ground (y=63) holds the animals standing on it, like one marked in the air (y=64).

use super::super::data::AnimalDef;
use super::super::gather::laid_items;
use super::super::hunger;
use super::super::pens::{self, may_feed};
use super::super::{AnimalData, FEED_TROUGH, HerdAnimal, Owner, handle_of};
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::jobs::{Action, Job, JobKey};
use crate::core::mobs::predator::penned;
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Loose, Pos, Reason, Vec3, World};
use std::collections::HashMap;

/// Zone heights as a player marks them: on the grass, or in the air over it.
const HEIGHTS: [i32; 2] = [63, 64];
const COW: &str = "minecraft:cow";

#[derive(Default)]
struct PenWorld {
    creatures: Vec<Creature>,
    defs: HashMap<String, AnimalDef>,
    animal_data: HashMap<u64, AnimalData>,
    blocks: HashMap<Pos, String>,
    loose: Vec<Loose>,
    restrictions: Vec<(u64, Option<(Pos, i32)>)>,
}

impl World for PenWorld {
    fn time(&self) -> u64 {
        100
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block {
                id: id.clone(),
                mature: false,
            },
            None => BlockView::Air,
        }
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(
        &mut self,
        _c: ColonistId,
        _from: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(
        &mut self,
        _c: ColonistId,
        _to: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _c: ColonistId,
        _pos: Pos,
        _item: &str,
        _yaw: Option<f32>,
        _props: &[(String, String)],
    ) -> Result<(), Reason> {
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
        let r = f64::from(radius);
        let near = |c: &&Creature| {
            (c.pos[0] - f64::from(around[0])).abs() <= r
                && (c.pos[2] - f64::from(around[2])).abs() <= r
        };
        self.creatures.iter().filter(near).cloned().collect()
    }
    fn items(&self, _around: Pos, _radius: i32) -> Vec<Loose> {
        self.loose.clone()
    }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn leash_animal(&mut self, _c: ColonistId, _handle: u64, _on: bool) -> Result<(), Reason> {
        Ok(())
    }
    fn restrict_animal(&mut self, handle: u64, area: Option<(Pos, i32)>) {
        self.restrictions.push((handle, area));
    }
}

fn world() -> PenWorld {
    let cow = AnimalDef {
        pen: Some(true),
        huntable: Some(true),
        herd: Some("cowboy".into()),
        body_size: Some(2.0),
        hunger: Some(0.86),
        foods: Some(vec!["minecraft:wheat".into()]),
        ..Default::default()
    };
    let mut w = PenWorld::default();
    w.defs.insert(COW.into(), cow);
    w
}

fn camp() -> Camp {
    let mut camp = Camp::new(1, "Ground", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp
}

fn pen(id: u32, y: i32) -> Zone {
    Zone::new(id, ZoneKind::Pasture, [0, y, 0], [10, y, 10])
}

fn cow(uuid: u128, x: f64, y: f64, z: f64, tamed: bool) -> Creature {
    let owner = tamed.then_some(Owner::Colony(1));
    Creature {
        handle: handle_of(uuid),
        kind: COW.into(),
        pos: [x, y, z],
        tamed,
        owner,
        ..Default::default()
    }
}

fn row(uuid: u128, pos: Pos, pen: Option<u32>) -> HerdAnimal {
    let data = AnimalData {
        owner: Some(Owner::Colony(1)),
        ..Default::default()
    };
    HerdAnimal {
        uuid,
        kind: COW.into(),
        pos,
        pen,
        data,
        ..Default::default()
    }
}

fn pastured(camp: &Camp) -> Vec<(u32, u64)> {
    camp.rt
        .animals
        .iter()
        .map(|(zone, a)| (*zone, a.handle))
        .collect()
}

#[test]
fn the_scan_counts_an_animal_standing_on_a_ground_pen_and_does_not_hunt_it() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones.push(pen(1, y));
        let mut w = world();
        w.creatures = vec![
            cow(1, 5.5, 64.0, 5.5, false),
            cow(2, 20.5, 64.0, 5.5, false),
        ];
        camp.watch(&w);
        assert_eq!(pastured(&camp), [(1, handle_of(1))], "y={y}");
        assert_eq!(
            camp.rt.wild.iter().map(|c| c.handle).collect::<Vec<_>>(),
            [handle_of(2)],
            "y={y}"
        );
    }
}

#[test]
fn a_penned_animal_is_restricted_around_its_own_level() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones.push(pen(1, y));
        camp.herd.push(row(1, [5, 64, 5], Some(1)));
        let mut w = world();
        w.creatures = vec![cow(1, 5.5, 64.0, 5.5, true)];
        camp.rt.tamed_animals = w.creatures.clone();
        pens::tick(&mut camp, &mut w, 100);
        assert_eq!(
            w.restrictions,
            [(handle_of(1), Some(([5, 64, 5], 5)))],
            "y={y}"
        );

        w.restrictions.clear();
        camp.recruit(100, "Ada", 0).expect("room");
        let unleash = Action::Unleash {
            target: handle_of(1),
            pen: 1,
        };
        assert_eq!(
            pens::act(&mut camp, 0, &mut w, &unleash, 100),
            Ok(true),
            "y={y}"
        );
        assert_eq!(
            w.restrictions,
            [(handle_of(1), Some(([5, 64, 5], 5)))],
            "after the lead, y={y}"
        );
    }
}

#[test]
fn an_animal_is_given_the_pen_it_stands_on_over_a_nearer_one() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones
            .push(Zone::new(1, ZoneKind::Pasture, [0, y, 0], [20, y, 20]));
        camp.zones
            .push(Zone::new(2, ZoneKind::Pasture, [-6, y, -6], [-2, y, -2]));
        camp.herd.push(row(1, [1, 64, 1], None));
        pens::tick(&mut camp, &mut world(), 100);
        assert_eq!(camp.herd[0].pen, Some(1), "y={y}");
    }
}

#[test]
fn a_trough_in_a_ground_pen_feeds_that_pen_only() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones.push(pen(1, y));
        let trough = [9, 64, 5];
        camp.rt.feed_troughs.push(trough);
        let mut w = world();
        w.blocks.insert(trough, FEED_TROUGH.into());
        let fills = |camp: &Camp, w: &PenWorld| {
            let mut board: Vec<Job> = Vec::new();
            hunger::plan(camp, w, &mut board);
            board
                .iter()
                .any(|j| j.key == JobKey::FillTrough { pos: trough })
        };
        camp.rt.tamed_animals = vec![cow(2, 12.5, 64.0, 5.5, true)];
        assert!(
            !fills(&camp, &w),
            "a cow outside the fence does not eat from it, y={y}"
        );
        camp.rt.tamed_animals.push(cow(1, 2.5, 64.0, 5.5, true));
        assert!(fills(&camp, &w), "y={y}");
    }
}

#[test]
fn a_starving_animal_in_a_ground_pen_only_reaches_food_inside_it() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones.push(pen(1, y));
        camp.rt.tamed_animals = vec![cow(1, 8.5, 64.0, 5.5, true)];
        let mut w = world();
        w.animal_data.insert(
            handle_of(1),
            AnimalData {
                food: 0.0,
                malnutrition: 0.2,
                ..Default::default()
            },
        );
        let hand_fed = |camp: &Camp, w: &PenWorld| {
            let mut board: Vec<Job> = Vec::new();
            hunger::plan(camp, w, &mut board);
            board.iter().any(|j| {
                j.key
                    == JobKey::FeedAnimal {
                        target: handle_of(1),
                    }
            })
        };
        camp.troughs.fill([12, 64, 5], "minecraft:wheat", 4);
        assert!(
            hand_fed(&camp, &w),
            "a trough over the fence is out of reach, y={y}"
        );
        camp.troughs.fill([9, 64, 5], "minecraft:wheat", 4);
        assert!(!hand_fed(&camp, &w), "y={y}");
    }
}

#[test]
fn a_penned_animal_grazes_and_feeds_inside_its_ground_pen_only() {
    for y in HEIGHTS {
        let mut own = camp();
        own.zones.push(pen(1, y));
        own.herd.push(row(1, [5, 64, 5], Some(1)));
        let camps = [own];
        let from = [5, 64, 5];
        for uuid in [Some(1), None] {
            assert!(may_feed(&camps, uuid, from, [7, 64, 5]), "y={y} {uuid:?}");
            assert!(!may_feed(&camps, uuid, from, [12, 64, 5]), "y={y} {uuid:?}");
        }
    }
}

#[test]
fn a_predator_sees_an_animal_on_a_ground_pen_as_penned() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones.push(pen(1, y));
        let w = world();
        let def = &w.defs[COW];
        let own = Some(Owner::Colony(1));
        assert!(penned(&camp, own, def, [5, 64, 5]), "y={y}");
        assert!(!penned(&camp, own, def, [12, 64, 5]), "y={y}");
    }
}

#[test]
fn an_egg_laid_across_a_ground_pen_is_the_pens() {
    for y in HEIGHTS {
        let mut camp = camp();
        camp.zones
            .push(Zone::new(1, ZoneKind::Pasture, [0, y, 0], [14, y, 14]));
        camp.herd.push(row(1, [1, 64, 1], Some(1)));
        let mut w = world();
        w.defs.insert(
            COW.into(),
            serde_json::from_str(
                r#"{"products":[{"type":"lays","result":"minecraft:egg","interval":6000}]}"#,
            )
            .expect("def"),
        );
        w.loose = vec![Loose {
            handle: 7,
            item: "minecraft:egg".into(),
            count: 1,
            pos: [13.5, 64.0, 13.5],
        }];
        assert_eq!(
            laid_items(&camp, &w).into_iter().collect::<Vec<_>>(),
            [7],
            "y={y}"
        );
    }
}

#[test]
fn stacked_marks_over_one_pen_hold_each_animal_once() {
    for order in [[63, 64], [64, 63]] {
        let mut camp = camp();
        camp.zones = vec![pen(1, order[0]), pen(2, order[1])];
        let air = if order[0] == 64 { 1 } else { 2 };
        camp.herd.push(row(1, [5, 64, 5], None));
        let mut w = world();
        w.creatures = vec![cow(1, 5.5, 64.0, 5.5, true)];
        camp.watch(&w);
        assert_eq!(pastured(&camp), [(air, handle_of(1))], "{order:?}");
        pens::tick(&mut camp, &mut w, 100);
        assert_eq!(camp.herd[0].pen, Some(air), "{order:?}");
        assert_eq!(
            w.restrictions,
            [(handle_of(1), Some(([5, 64, 5], 5)))],
            "{order:?}"
        );
    }
    // Two floors, each marked on its ground.
    let mut camp = camp();
    camp.zones = vec![pen(1, 63), pen(2, 65)];
    let mut w = world();
    w.creatures = vec![cow(1, 5.5, 64.0, 5.5, false), cow(2, 5.5, 66.0, 5.5, false)];
    camp.watch(&w);
    assert_eq!(pastured(&camp), [(1, handle_of(1)), (2, handle_of(2))]);
}
