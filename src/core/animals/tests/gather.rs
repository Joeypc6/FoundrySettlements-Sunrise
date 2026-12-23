//! `animals_tests::gather` (specs/ANIMALS.md 5.3, H2).

use super::super::data::{AnimalDef, Product, ProductType};
use super::super::gather::{XP_GATHER, effective_interval, is_due, is_wasted, next_due_at, waste_chance};
use super::super::{AnimalData, HerdAnimal, Marks, Owner, handle_of};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Loose, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    time: u64,
    creatures: Vec<Creature>,
    containers: HashMap<Pos, Counts>,
    defs: HashMap<String, AnimalDef>,
    animal_data: HashMap<u64, AnimalData>,
    gather_calls: Vec<(ColonistId, u64, u8, String)>,
    next_data_after_gather: Option<AnimalData>,
    loose: Vec<Loose>,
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
    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let r = radius as f64;
        self.creatures
            .iter()
            .filter(|c| (c.pos[0] - around[0] as f64).abs() <= r && (c.pos[2] - around[2] as f64).abs() <= r)
            .cloned()
            .collect()
    }
    fn items(&self, around: Pos, radius: i32) -> Vec<Loose> {
        let r = f64::from(radius);
        self.loose.iter().filter(|l| (l.pos[0] - f64::from(around[0])).abs() <= r && (l.pos[2] - f64::from(around[2])).abs() <= r).cloned().collect()
    }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn gather_product(&mut self, c: ColonistId, handle: u64, product: u8, item: &str) -> Result<(), Reason> {
        self.gather_calls.push((c, handle, product, item.to_owned()));
        if let Some(d) = self.next_data_after_gather.clone() {
            self.animal_data.insert(handle, d);
        }
        Ok(())
    }
}

fn cow_def() -> AnimalDef {
    AnimalDef {
        body_size: Some(2.4),
        pen: Some(true),
        herd: Some("cowboy".into()),
        products: Some(vec![Product {
            kind: ProductType::Interact,
            tool: Some("minecraft:bucket".into()),
            result: "minecraft:milk_bucket".into(),
            count: 1,
            extra: Vec::new(),
            interval: 24_000,
        }]),
        ..Default::default()
    }
}

fn tamed_creature(uuid: u128, kind: &str, pos: Vec3) -> Creature {
    Creature {
        handle: handle_of(uuid),
        kind: kind.into(),
        pos,
        tamed: true,
        owner: Some(Owner::Colony(1)),
        ..Default::default()
    }
}

fn herd_row(uuid: u128, kind: &str, food: f32) -> HerdAnimal {
    HerdAnimal {
        uuid,
        kind: kind.into(),
        name: String::new(),
        pos: [2, 64, 2],
        marks: Marks::default(),
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            food,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn waste_chance_curve_and_roll() {
    assert!((waste_chance(0) - 0.30).abs() < 1e-6);
    assert!((waste_chance(10) - 0.15).abs() < 1e-6);
    assert!((waste_chance(20) - 0.0).abs() < 1e-6);
    assert!((waste_chance(25) - 0.0).abs() < 1e-6);

    assert!(is_wasted(0, 299_999));
    assert!(!is_wasted(0, 300_000));
    assert!(is_wasted(10, 149_999));
    assert!(!is_wasted(10, 150_000));
    assert!(!is_wasted(20, 0));
}

#[test]
fn effective_interval_and_due_respect_hunger_stage() {
    let def = cow_def();
    let product = &def.products()[0];

    let fed = AnimalData { food: 2.0, ..Default::default() };
    let hungry = AnimalData { food: 0.4, ..Default::default() }; // 0.4 / 2.4 = 16.7% -> Hungry (x0.5)
    let urgent = AnimalData { food: 0.1, ..Default::default() }; // 0.1 / 2.4 = 4.2% -> Urgent (x0.25)
    let starving = AnimalData { food: 0.0, ..Default::default() };

    assert_eq!(effective_interval(product, &fed, &def, false, true), Some(24_000));
    assert_eq!(effective_interval(product, &hungry, &def, false, true), Some(48_000));
    assert_eq!(effective_interval(product, &urgent, &def, false, true), Some(96_000));
    assert_eq!(effective_interval(product, &starving, &def, false, true), None);
    assert_eq!(effective_interval(product, &starving, &def, false, false), Some(24_000));

    assert!(is_due(0, product, &fed, &def, false, true, 100));
    assert!(!is_due(0, product, &starving, &def, false, true, 100));
    assert_eq!(next_due_at(1000, product, &hungry, &def, false, true), 49_000);
}

#[test]
fn plan_gather_emits_due_interact_and_timed_products_and_skips_ineligible() {
    let mut camp = Camp::new(1, "GatherCamp", [0, 64, 0]);
    camp.colony_id = 1;
    let mut w = TestWorld { time: 50_000, ..Default::default() };
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.defs.insert(
        "minecraft:chicken".into(),
        AnimalDef {
            body_size: Some(0.3),
            products: Some(vec![Product {
                kind: ProductType::Lays,
                tool: None,
                result: "minecraft:egg".into(),
                count: 1,
                extra: Vec::new(),
                interval: 6000,
            }]),
            ..Default::default()
        },
    );
    w.defs.insert(
        "mod:oil_beast".into(),
        AnimalDef {
            body_size: Some(1.0),
            products: Some(vec![Product {
                kind: ProductType::Timed,
                tool: None,
                result: "foundry_settlements:volatile_oil".into(),
                count: 1,
                extra: Vec::new(),
                interval: 12_000,
            }]),
            ..Default::default()
        },
    );

    let due_cow = 10u128;
    let not_due_cow = 11u128;
    let baby_cow = 12u128;
    let downed_cow = 13u128;
    let starving_cow = 14u128;
    let chicken = 15u128;
    let timed_beast = 16u128;

    camp.herd.push(herd_row(due_cow, "minecraft:cow", 2.0));
    let mut r_not_due = herd_row(not_due_cow, "minecraft:cow", 2.0);
    r_not_due.data.next_product = vec![60_000];
    camp.herd.push(r_not_due);
    camp.herd.push(herd_row(baby_cow, "minecraft:cow", 2.0));
    camp.herd.push(herd_row(downed_cow, "minecraft:cow", 2.0));
    camp.herd.push(herd_row(starving_cow, "minecraft:cow", 0.0));
    camp.herd.push(herd_row(chicken, "minecraft:chicken", 0.3));
    camp.herd.push(herd_row(timed_beast, "mod:oil_beast", 1.0));

    let mut c_baby = tamed_creature(baby_cow, "minecraft:cow", [3.0, 64.0, 2.0]);
    c_baby.baby = true;
    let mut c_down = tamed_creature(downed_cow, "minecraft:cow", [4.0, 64.0, 2.0]);
    c_down.downed = true;

    camp.rt.tamed_animals = vec![
        tamed_creature(due_cow, "minecraft:cow", [2.0, 64.0, 2.0]),
        tamed_creature(not_due_cow, "minecraft:cow", [2.0, 64.0, 3.0]),
        c_baby,
        c_down,
        tamed_creature(starving_cow, "minecraft:cow", [5.0, 64.0, 2.0]),
        tamed_creature(chicken, "minecraft:chicken", [6.0, 64.0, 2.0]),
        tamed_creature(timed_beast, "mod:oil_beast", [7.0, 64.0, 2.0]),
    ];

    let mut board = Vec::new();
    super::super::gather::plan(&camp, &w, &mut board);

    assert_eq!(board.len(), 2, "only due interact cow and timed beast should be planned");
    assert!(board.iter().any(|j| matches!(
        (&j.key, &j.detail),
        (JobKey::Gather { target, product: 0 }, Detail::Gather { item, .. })
            if *target == handle_of(due_cow) && item == "minecraft:bucket"
    )));
    assert!(board.iter().any(|j| matches!(
        (&j.key, &j.detail),
        (JobKey::Gather { target, product: 0 }, Detail::Gather { item, .. })
            if *target == handle_of(timed_beast) && item.is_empty()
    )));
}

#[test]
fn stage_gather_fetches_tool_or_waits_and_skips_fetch_for_empty_hand() {
    let mut camp = Camp::new(1, "GatherStage", [0, 64, 0]);
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.rt.stockpiles.push([1, 64, 0]);
    let mut w = TestWorld::default();

    let bucket_job = Job {
        key: JobKey::Gather { target: 77, product: 0 },
        at: [4, 64, 4],
        urgent: false,
        detail: Detail::Gather { kind: "minecraft:cow".into(), item: "minecraft:bucket".into(), product: 0 },
    };

    let mut stages: Vec<Stage> = Vec::new();
    let mut reserved = Vec::new();
    let err = super::super::gather::stage(&mut camp, 0, &bucket_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap_err();
    assert_eq!(err, Reason::WaitingFor("minecraft:bucket".into()));

    let mut stock = Counts::new();
    stock.insert("minecraft:bucket".into(), 2);
    w.containers.insert([1, 64, 0], stock);
    stages.clear();
    reserved.clear();
    super::super::gather::stage(&mut camp, 0, &bucket_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert_eq!(stages.len(), 2, "fetch bucket + GatherProduct");
    assert!(matches!(stages[1].action, Action::GatherProduct { target: 77, product: 0, .. }));

    let empty_hand_job = Job {
        key: JobKey::Gather { target: 88, product: 0 },
        at: [4, 64, 4],
        urgent: false,
        detail: Detail::Gather { kind: "mod:oil_beast".into(), item: String::new(), product: 0 },
    };
    stages.clear();
    reserved.clear();
    super::super::gather::stage(&mut camp, 0, &empty_hand_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert_eq!(stages.len(), 1, "empty hand skips fetch");
}

#[test]
fn act_gather_calls_world_awards_xp_and_refreshes_herd() {
    let mut camp = Camp::new(1, "GatherAct", [0, 64, 0]);
    camp.colony_id = 1;
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    let cow = 42u128;
    let handle = handle_of(cow);
    camp.herd.push(herd_row(cow, "minecraft:cow", 2.0));

    let mut w = TestWorld {
        time: 1000,
        next_data_after_gather: Some(AnimalData {
            owner: Some(Owner::Colony(1)),
            food: 2.0,
            next_product: vec![25_000],
            ..Default::default()
        }),
        ..Default::default()
    };

    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    let done = super::super::gather::act(
        &mut camp,
        0,
        &mut w,
        &Action::GatherProduct { target: handle, item: "minecraft:bucket".into(), product: 0 },
        1000,
    )
    .unwrap();
    assert!(done);
    assert_eq!(w.gather_calls.len(), 1);
    assert_eq!(w.gather_calls[0].1, handle);
    assert_eq!(w.gather_calls[0].2, 0);
    assert_eq!(w.gather_calls[0].3, "minecraft:bucket");
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + XP_GATHER);
    assert_eq!(camp.herd[0].data.next_product, vec![25_000]);
}

fn layer_def() -> AnimalDef {
    AnimalDef {
        products: Some(vec![Product { kind: ProductType::Lays, tool: None, result: "minecraft:egg".into(), count: 1, extra: Vec::new(), interval: 6000 }]),
        ..Default::default()
    }
}

#[test]
fn a_handler_collects_laid_eggs_from_the_same_job_haulers_use() {
    use super::super::gather::laid_items;
    let mut camp = Camp::new(1, "Eggs", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp.recruit(100, "Ada", 0).expect("room");
    camp.recruit(101, "Bo", 0).expect("room");
    for (i, work) in [(0, Work::Ranch), (1, Work::Haul)] {
        for other in Work::ALL {
            camp.colonists[i].priorities.set(other, 0);
        }
        camp.colonists[i].priorities.set(work, 3);
        camp.colonists[i].hired = None;
    }
    camp.herd.push(herd_row(15, "minecraft:chicken", 1.0));
    let mut w = TestWorld::default();
    w.defs.insert("minecraft:chicken".into(), layer_def());
    let loose = |handle, item: &str, x: f64| Loose { handle, item: item.into(), count: 1, pos: [x, 64.0, 2.5] };
    w.loose = vec![loose(1, "minecraft:egg", 3.5), loose(2, "minecraft:brown_egg", 4.5), loose(3, "minecraft:egg", 20.5), loose(4, "minecraft:cobblestone", 3.5)];

    camp.rt.laid_items = laid_items(&camp, &w);
    assert_eq!(camp.rt.laid_items.iter().copied().collect::<Vec<_>>(), vec![1, 2], "only eggs by the chicken are laid products");

    let collect = |handle| Job { key: JobKey::Collect { handle }, at: [3, 64, 2], urgent: false, detail: Detail::Collect { item: "minecraft:egg".into() } };
    camp.rt.board = vec![collect(3)];
    assert_eq!(camp.choose(0, &w), None, "an egg nobody's animal laid stays hauling work");
    camp.rt.board = vec![collect(1)];
    assert_eq!(camp.choose(0, &w).map(|j| j.key), Some(JobKey::Collect { handle: 1 }));
    assert_eq!(camp.choose(1, &w).map(|j| j.key), Some(JobKey::Collect { handle: 1 }), "haulers still take it");
    let handler = camp.colonists[0].id;
    camp.rt.claims.insert(JobKey::Collect { handle: 1 }, handler);
    assert_eq!(camp.choose(1, &w), None, "one egg is one job");
}
