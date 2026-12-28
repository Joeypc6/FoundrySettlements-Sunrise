//! `animals_tests::hunger` (specs/ANIMALS.md 5A).

use super::super::data::AnimalDef;
use super::super::hunger::{
    self, DAY_TICKS, DROP_FEED_COUNT, GRAZE_NUTRITION, Hunger, MALNUTRITION_DEATH, MALNUTRITION_DOWNED,
    TROUGH_CAP, Troughs, XP_FEED, advance, catch_up_unloaded, eat_nutrition, hunger_stage, is_starvation_dead,
    is_starvation_downed, malnutrition_hunger_mult, malnutrition_speed_mult, max_food, needs_food,
};
use super::super::{AnimalData, FEED_TROUGH, FEEDING_SPOT, HerdAnimal, Owner, Settings, handle_of};
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Loose, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

fn cow_def() -> AnimalDef {
    AnimalDef {
        body_size: Some(2.0),
        hunger: Some(0.86),
        grazes: Some(true),
        foods: Some(vec!["minecraft:wheat".into(), "minecraft:hay_block".into()]),
        ..Default::default()
    }
}

#[derive(Default)]
struct HungerWorld {
    time: u64,
    blocks: HashMap<Pos, String>,
    containers: HashMap<Pos, Counts>,
    defs: HashMap<String, AnimalDef>,
    animal_data: HashMap<u64, AnimalData>,
    loose: Vec<Loose>,
    stocked: Vec<(Pos, String, u32)>,
    fed: Vec<(u64, String)>,
}

impl World for HungerWorld {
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
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None => BlockView::Air,
        }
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
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn items(&self, around: Pos, radius: i32) -> Vec<Loose> {
        let r = f64::from(radius);
        self.loose
            .iter()
            .filter(|l| (l.pos[0] - f64::from(around[0])).abs() <= r && (l.pos[2] - f64::from(around[2])).abs() <= r)
            .cloned()
            .collect()
    }
    fn stock_feed(&mut self, _c: ColonistId, pos: Pos, item: &str, count: u32) -> Result<u32, Reason> {
        self.stocked.push((pos, item.to_owned(), count));
        Ok(count)
    }
    fn feed_animal(&mut self, _c: ColonistId, handle: u64, item: &str) -> Result<(), Reason> {
        self.fed.push((handle, item.to_owned()));
        Ok(())
    }
}

#[test]
fn stage_thresholds_and_factors() {
    let def = cow_def(); // max adult = 2.0, max baby = 1.2
    let mut data = AnimalData::default();

    data.food = 0.51; // > 25% of 2.0
    assert_eq!(hunger_stage(&data, &def, false), Hunger::Fed);
    assert_eq!(Hunger::Fed.product_factor(), 1.0);
    assert_eq!(Hunger::Fed.growth_factor(), 1.0);
    assert!(Hunger::Fed.may_breed());

    data.food = 0.50; // exactly 25% -> Hungry
    assert_eq!(hunger_stage(&data, &def, false), Hunger::Hungry);
    assert_eq!(Hunger::Hungry.product_factor(), 0.5);
    assert!(!Hunger::Hungry.may_breed());

    data.food = 0.25; // exactly 12.5% -> Hungry
    assert_eq!(hunger_stage(&data, &def, false), Hunger::Hungry);

    data.food = 0.24; // < 12.5%, > 0 -> Urgent
    assert_eq!(hunger_stage(&data, &def, false), Hunger::Urgent);
    assert_eq!(Hunger::Urgent.product_factor(), 0.25);

    data.food = 0.0;
    assert_eq!(hunger_stage(&data, &def, false), Hunger::Starving);
    assert_eq!(Hunger::Starving.product_factor(), 0.0);
    assert_eq!(Hunger::Starving.growth_factor(), 0.0);

    // Baby max is 0.6x = 1.2 -> 25% is 0.30, 12.5% is 0.15
    assert!((max_food(&def, true) - 1.2).abs() < 1e-5);
    data.food = 0.31;
    assert_eq!(hunger_stage(&data, &def, true), Hunger::Fed);
    data.food = 0.20;
    assert_eq!(hunger_stage(&data, &def, true), Hunger::Hungry);
    data.food = 0.10;
    assert_eq!(hunger_stage(&data, &def, true), Hunger::Urgent);
    assert!(needs_food(&data, &def, true));
}

#[test]
fn rate_with_baby_and_percent() {
    let def = cow_def(); // 0.86 per day
    let rules = Settings::default();

    // Adult at 100% for 1 day loses 0.86.
    let mut adult = AnimalData { food: 2.0, ..Default::default() };
    advance(&mut adult, &def, false, DAY_TICKS, &rules);
    assert!((adult.food - (2.0 - 0.86)).abs() < 1e-4, "adult food={}", adult.food);

    // Baby at 100% for 1 day loses 0.86 * 0.6 = 0.516.
    let mut baby = AnimalData { food: 1.2, ..Default::default() };
    advance(&mut baby, &def, true, DAY_TICKS, &rules);
    assert!((baby.food - (1.2 - 0.86 * 0.6)).abs() < 1e-4, "baby food={}", baby.food);

    // 500% hunger rate for 1/5 day = 1 full day of loss (0.86).
    let mut fast_rules = Settings::default();
    fast_rules.hunger_percent = 500;
    let mut fast = AnimalData { food: 2.0, ..Default::default() };
    advance(&mut fast, &def, false, DAY_TICKS / 5, &fast_rules);
    assert!((fast.food - (2.0 - 0.86)).abs() < 1e-4, "fast food={}", fast.food);

    // 0% hunger rate freezes food loss.
    let mut zero_rules = Settings::default();
    zero_rules.hunger_percent = 0;
    let mut zero = AnimalData { food: 1.0, ..Default::default() };
    advance(&mut zero, &def, false, DAY_TICKS, &zero_rules);
    assert!((zero.food - 1.0).abs() < 1e-6);
}

#[test]
fn malnutrition_up_down_downed_death_and_multipliers() {
    let def = cow_def();
    let rules = Settings::default();

    // Multipliers per spec 5A.
    assert_eq!(malnutrition_hunger_mult(0.0), 1.0);
    assert_eq!(malnutrition_hunger_mult(0.05), 1.5);
    assert_eq!(malnutrition_hunger_mult(0.2), 2.0);
    assert_eq!(malnutrition_hunger_mult(0.4), 2.5);
    assert_eq!(malnutrition_hunger_mult(0.6), 3.0);
    assert!((malnutrition_speed_mult(0.0) - 1.0).abs() < 1e-5);
    assert!((malnutrition_speed_mult(0.8) - 0.6).abs() < 1e-5);
    assert!((malnutrition_speed_mult(1.0) - 0.5).abs() < 1e-5);

    // Starving: rises 0.45 per day.
    let mut data = AnimalData { food: 0.0, malnutrition: 0.0, ..Default::default() };
    advance(&mut data, &def, false, DAY_TICKS, &rules);
    assert!((data.malnutrition - 0.45).abs() < 1e-4);
    assert!(!is_starvation_downed(&data));

    // Another day -> 0.90 -> downed (>= 0.8), not yet dead (< 1.0).
    advance(&mut data, &def, false, DAY_TICKS, &rules);
    assert!((data.malnutrition - 0.90).abs() < 1e-4);
    assert!(is_starvation_downed(&data));
    assert!(!is_starvation_dead(&data));

    // Feeding raises food > 0, malnutrition falls 0.45/day -> after 1 day falls to 0.45 (no longer downed).
    assert!(eat_nutrition(&mut data, &def, false, 2.0));
    advance(&mut data, &def, false, DAY_TICKS / 2, &rules); // half day -> drops 0.225 -> 0.675
    assert!((data.malnutrition - (0.90 - 0.225)).abs() < 1e-4);
    assert!(!is_starvation_downed(&data));

    // Starving all the way to 1.0 -> dead.
    let mut dying = AnimalData { food: 0.0, malnutrition: MALNUTRITION_DOWNED, ..Default::default() };
    advance(&mut dying, &def, false, DAY_TICKS, &rules);
    assert_eq!(dying.malnutrition, MALNUTRITION_DEATH);
    assert!(is_starvation_dead(&dying));
}

#[test]
fn unload_catch_up_drops_food_without_accruing_malnutrition() {
    let def = cow_def();
    let rules = Settings::default();
    let mut data = AnimalData { food: 0.5, malnutrition: 0.1, ..Default::default() };
    catch_up_unloaded(&mut data, &def, false, DAY_TICKS * 5, &rules);
    assert_eq!(data.food, 0.0);
    assert!((data.malnutrition - 0.1).abs() < 1e-6, "malnutrition must not accrue while unloaded");
}

#[test]
fn rule_off_freezes_both_values_and_suppresses_planning() {
    let def = cow_def();
    let mut rules = Settings::default();
    rules.hunger = false;
    let mut data = AnimalData { food: 0.0, malnutrition: 0.3, ..Default::default() };
    advance(&mut data, &def, false, DAY_TICKS, &rules);
    assert_eq!(data.food, 0.0);
    assert!((data.malnutrition - 0.3).abs() < 1e-6);

    // Also test grazing helper adds 0.5 and clamps at max.
    assert!(eat_nutrition(&mut data, &def, false, GRAZE_NUTRITION));
    assert!((data.food - GRAZE_NUTRITION).abs() < 1e-6);

    // Master switch off also freezes.
    let mut off_all = Settings::default();
    off_all.animals = false;
    advance(&mut data, &def, false, DAY_TICKS, &off_all);
    assert!((data.food - GRAZE_NUTRITION).abs() < 1e-6);
    assert!((data.malnutrition - 0.3).abs() < 1e-6);
}

#[test]
fn trough_ledger_fill_eat_and_break() {
    let pos = [10, 64, 10];
    let other = [12, 64, 10];
    let mut troughs = Troughs::default();
    assert!(troughs.is_empty());

    // Fill respects cap 64 across mixed items.
    assert_eq!(troughs.fill(pos, "minecraft:wheat", 40), 40);
    assert_eq!(troughs.fill(pos, "minecraft:carrot", 30), 24);
    assert_eq!(troughs.total_at(pos), TROUGH_CAP);
    assert_eq!(troughs.fill(pos, "minecraft:wheat", 5), 0);

    // Independent trough at `other`.
    assert_eq!(troughs.fill(other, "minecraft:wheat", 10), 10);

    // Eat decrements and cleans up zero rows.
    assert!(troughs.eat(pos, "minecraft:wheat"));
    assert_eq!(troughs.total_at(pos), 63);
    assert!(!troughs.eat(pos, "minecraft:apple"));

    // Break returns all items at `pos` and leaves `other` untouched.
    let dropped = troughs.remove(pos);
    assert_eq!(dropped, vec![("minecraft:wheat".to_owned(), 39), ("minecraft:carrot".to_owned(), 24)]);
    assert_eq!(troughs.total_at(pos), 0);
    assert_eq!(troughs.total_at(other), 10);
    assert!(!troughs.is_empty());

    let dropped_other = troughs.remove(other);
    assert_eq!(dropped_other, vec![("minecraft:wheat".to_owned(), 10)]);
    assert!(troughs.is_empty());
}

#[test]
fn feed_job_planning_staging_and_acting() {
    let mut camp = Camp::new(1, "TestCamp", [0, 64, 0]);
    camp.enlist(0xAA, "Hannah", 0);
    camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [-5, 63, -5], max: [5, 68, 5] });
    let trough_pos = [2, 64, 2];
    let spot_pos = [-2, 64, -2];
    camp.rt.feed_troughs.push(trough_pos);
    camp.rt.feeding_spots.push(spot_pos);
    camp.rt.tamed_animals.push(Creature {
        handle: 77,
        kind: "minecraft:cow".into(),
        pos: [1.0, 64.0, 1.0],
        tamed: true,
        ..Default::default()
    });

    let mut w = HungerWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.blocks.insert(trough_pos, FEED_TROUGH.into());
    w.blocks.insert(spot_pos, FEEDING_SPOT.into());

    // 1. With no stock yet, planning still posts FillTrough & DropFeed, and staging reports WaitingFor("minecraft:wheat").
    let mut board = Vec::new();
    hunger::plan(&camp, &w, &mut board);
    let fill_job = board.iter().find(|j| matches!(j.key, JobKey::FillTrough { pos } if pos == trough_pos)).cloned().expect("FillTrough planned");
    let drop_job = board.iter().find(|j| matches!(j.key, JobKey::DropFeed { pos } if pos == spot_pos)).cloned().expect("DropFeed planned");
    assert_eq!(fill_job.detail, Detail::FillTrough { item: "minecraft:wheat".into(), count: TROUGH_CAP });
    assert_eq!(drop_job.detail, Detail::DropFeed { item: "minecraft:wheat".into(), count: DROP_FEED_COUNT });

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    let err = hunger::stage(&mut camp, 0, &fill_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap_err();
    assert_eq!(err, Reason::WaitingFor("minecraft:wheat".into()));

    // 2. Add a stockpile with 20 wheat: stage fetches 20 wheat and schedules StockFeed.
    let chest = [0, 64, 0];
    camp.rt.stockpiles.push(chest);
    let mut inv = Counts::new();
    inv.insert("minecraft:wheat".into(), 20);
    w.containers.insert(chest, inv);

    stages.clear();
    reserved.clear();
    hunger::stage(&mut camp, 0, &fill_job, &w, &Counts::new(), &mut stages, &mut reserved).expect("stage succeeds with stock");
    assert_eq!(stages.len(), 2);
    assert!(matches!(&stages[1], Stage { action: Action::StockFeed { pos, item, count: 20 }, .. } if *pos == trough_pos && item == "minecraft:wheat"));

    // 3. Act fills camp.troughs with 20 wheat.
    let done = hunger::act(&mut camp, 0, &mut w, &stages[1].action, 100).expect("act succeeds");
    assert!(done);
    assert_eq!(camp.troughs.total_at(trough_pos), 20);

    // 4. Once trough is at >= 32 (half) and spot has loose wheat, neither job is planned.
    camp.troughs.fill(trough_pos, "minecraft:wheat", 12);
    assert_eq!(camp.troughs.total_at(trough_pos), 32);
    w.loose.push(Loose { handle: 5, item: "minecraft:wheat".into(), count: 4, pos: [-2.0, 64.0, -2.0] });
    board.clear();
    hunger::plan(&camp, &w, &mut board);
    assert!(board.is_empty(), "full-enough trough and stocked spot plan no jobs: {board:?}");

    // 5. Rule off suppresses all hunger planning.
    camp.troughs.remove(trough_pos);
    camp.rt.animal_rules.hunger = false;
    board.clear();
    hunger::plan(&camp, &w, &mut board);
    assert!(board.is_empty());

    // 6. Downed starving tamed animal plans FeedAnimal.
    camp.rt.animal_rules.hunger = true;
    camp.rt.downed_animals.push(Creature {
        handle: 88,
        kind: "minecraft:cow".into(),
        pos: [0.0, 64.0, 0.0],
        tamed: true,
        downed: true,
        ..Default::default()
    });
    w.animal_data.insert(88, AnimalData { food: 0.0, malnutrition: 0.85, ..Default::default() });
    board.clear();
    hunger::plan(&camp, &w, &mut board);
    let feed_job: Job = board.into_iter().find(|j| matches!(j.key, JobKey::FeedAnimal { target: 88 })).expect("FeedAnimal planned");
    assert!(feed_job.urgent);
}

#[test]
fn chicken_tag_food_resolves_to_seeds_not_wheat() {
    let mut camp = Camp::new(1, "Coop", [0, 64, 0]);
    camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [-4, 63, -4], max: [4, 68, 4] });
    let trough_pos = [1, 64, 1];
    camp.rt.feed_troughs.push(trough_pos);
    camp.rt.tamed_animals.push(Creature {
        handle: 42,
        kind: "minecraft:chicken".into(),
        pos: [0.0, 64.0, 0.0],
        tamed: true,
        ..Default::default()
    });

    let mut w = HungerWorld::default();
    w.defs.insert(
        "minecraft:chicken".into(),
        AnimalDef {
            body_size: Some(0.3),
            hunger: Some(0.22),
            grazes: Some(true),
            foods: Some(vec!["#minecraft:chicken_food".into()]),
            ..Default::default()
        },
    );
    w.blocks.insert(trough_pos, FEED_TROUGH.into());

    let mut board = Vec::new();
    hunger::plan(&camp, &w, &mut board);
    let fill = board
        .iter()
        .find(|j| matches!(j.key, JobKey::FillTrough { pos } if pos == trough_pos))
        .expect("chicken trough planned");
    assert_eq!(fill.detail, Detail::FillTrough { item: "minecraft:wheat_seeds".into(), count: TROUGH_CAP });
}

#[test]
fn explicit_pen_assignment_and_zero_hunger_animals() {
    let mut camp = Camp::new(1, "Pens", [0, 64, 0]);
    camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [-4, 63, -4], max: [4, 68, 4] });
    let trough_pos = [0, 64, 0];
    camp.rt.feed_troughs.push(trough_pos);

    let uuid = 0x1234_5678_9abc_def0_u128;
    let handle = handle_of(uuid);
    camp.herd.push(HerdAnimal {
        uuid,
        kind: "minecraft:cow".into(),
        pen: Some(1),
        data: AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() },
        ..Default::default()
    });
    // Cow is temporarily outside pasture 1, but explicitly assigned to pen 1.
    camp.rt.tamed_animals.push(Creature {
        handle,
        kind: "minecraft:cow".into(),
        pos: [20.0, 64.0, 20.0],
        tamed: true,
        ..Default::default()
    });

    let mut w = HungerWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.blocks.insert(trough_pos, FEED_TROUGH.into());

    let mut board = Vec::new();
    hunger::plan(&camp, &w, &mut board);
    assert!(
        board.iter().any(|j| matches!(j.key, JobKey::FillTrough { pos } if pos == trough_pos)),
        "assigned pen animal should plan trough refill"
    );

    // Zero-hunger animal (e.g. jellyfish) plans no feed jobs even when starving.
    let mut zero_camp = Camp::new(2, "Aquarium", [0, 64, 0]);
    zero_camp.rt.feed_troughs.push(trough_pos);
    zero_camp.rt.tamed_animals.push(Creature {
        handle: 99,
        kind: "jellyfish:jellyfish".into(),
        pos: [0.0, 64.0, 0.0],
        tamed: true,
        ..Default::default()
    });
    w.defs.insert(
        "jellyfish:jellyfish".into(),
        AnimalDef { hunger: Some(0.0), ..Default::default() },
    );
    w.animal_data.insert(99, AnimalData { food: 0.0, ..Default::default() });
    board.clear();
    hunger::plan(&zero_camp, &w, &mut board);
    assert!(board.is_empty(), "zero-hunger animal must plan no feed jobs: {board:?}");
}

#[test]
fn standing_starving_animal_plans_feed_only_when_no_food_reachable() {
    let mut camp = Camp::new(1, "Barn", [0, 64, 0]);
    camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [-4, 63, -4], max: [4, 68, 4] });
    let trough_pos = [2, 64, 2];
    camp.rt.tamed_animals.push(Creature {
        handle: 55,
        kind: "minecraft:cow".into(),
        pos: [0.0, 64.0, 0.0],
        tamed: true,
        ..Default::default()
    });

    let mut w = HungerWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.animal_data.insert(55, AnimalData { food: 0.0, malnutrition: 0.2, ..Default::default() });

    let mut board = Vec::new();
    hunger::plan(&camp, &w, &mut board);
    assert!(
        board.iter().any(|j| matches!(j.key, JobKey::FeedAnimal { target: 55 }) && j.urgent),
        "standing starving cow with no food in pen should plan urgent FeedAnimal"
    );

    // Once a trough inside the pen has wheat, FeedAnimal is no longer needed.
    camp.troughs.fill(trough_pos, "minecraft:wheat", 4);
    board.clear();
    hunger::plan(&camp, &w, &mut board);
    assert!(
        !board.iter().any(|j| matches!(j.key, JobKey::FeedAnimal { target: 55 })),
        "cow with stocked trough in pen should eat from it instead of needing hand-feed"
    );
}

#[test]
fn feed_and_stock_actions_award_handling_xp_and_refresh_herd() {
    let mut camp = Camp::new(1, "XPTest", [0, 64, 0]);
    camp.enlist(0xBB, "Sam", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    let uuid = 0x5555_u128;
    let handle = handle_of(uuid);
    camp.herd.push(HerdAnimal {
        uuid,
        kind: "minecraft:cow".into(),
        data: AnimalData { owner: Some(Owner::Colony(1)), food: 0.0, ..Default::default() },
        ..Default::default()
    });
    let trough_pos = [1, 64, 1];
    camp.rt.feed_troughs.push(trough_pos);

    let mut w = HungerWorld::default();
    w.blocks.insert(trough_pos, FEED_TROUGH.into());
    w.animal_data.insert(handle, AnimalData { owner: Some(Owner::Colony(1)), food: 0.25, fed_at: 200, ..Default::default() });

    let xp0 = camp.colonists[0].xp.0[Work::Ranch.index()];
    hunger::act(&mut camp, 0, &mut w, &Action::StockFeed { pos: trough_pos, item: "minecraft:wheat".into(), count: 4 }, 100)
        .expect("stock succeeds");
    let xp1 = camp.colonists[0].xp.0[Work::Ranch.index()];
    assert_eq!(xp1 - xp0, XP_FEED);

    hunger::act(&mut camp, 0, &mut w, &Action::FeedAnimal { target: handle, item: "minecraft:wheat".into() }, 200)
        .expect("feed succeeds");
    let xp2 = camp.colonists[0].xp.0[Work::Ranch.index()];
    assert_eq!(xp2 - xp1, XP_FEED);
    assert!((camp.herd[0].data.food - 0.25).abs() < 1e-6);
    assert_eq!(camp.herd[0].data.fed_at, 200);
}

#[test]
fn every_concrete_food_in_animal_json_is_in_animal_food_json() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let animal_raw = std::fs::read_to_string(root.join("data/foundry_settlements/data_maps/entity_type/animal.json")).unwrap();
    let food_raw = std::fs::read_to_string(root.join("data/foundry_settlements/data_maps/item/animal_food.json")).unwrap();
    let animal_json: serde_json::Value = serde_json::from_str(&animal_raw).unwrap();
    let food_json: serde_json::Value = serde_json::from_str(&food_raw).unwrap();
    let food_values = food_json["values"].as_object().expect("animal_food values");

    for (kind, entry) in animal_json["values"].as_object().expect("animal values") {
        let obj = entry.get("value").unwrap_or(entry);
        let Some(foods) = obj.get("foods").and_then(|v| v.as_array()) else {
            continue;
        };
        for f in foods.iter().filter_map(|v| v.as_str()) {
            if f.starts_with('#') {
                continue;
            }
            let val = food_values.get(f).and_then(|v| v.as_f64()).unwrap_or(0.0);
            assert!(val > 0.0, "food {f} (used by {kind}) missing or non-positive in animal_food.json");
        }
    }
}

#[test]
fn a_starving_colony_animal_gives_nothing() {
    let def = cow_def();
    let starving = AnimalData { owner: Some(Owner::Colony(1)), fed_at: 40, ..Default::default() };
    assert!(hunger::gives_nothing(&starving, &def, false));
    let not_yet_fed = AnimalData { fed_at: 0, ..starving.clone() };
    assert!(!hunger::gives_nothing(&not_yet_fed, &def, false), "no hunger pass has reached it");
    let urgent = AnimalData { food: 0.1, ..starving.clone() };
    assert!(!hunger::gives_nothing(&urgent, &def, false));
    for owner in [None, Some(Owner::Player(7))] {
        assert!(!hunger::gives_nothing(&AnimalData { owner, ..starving.clone() }, &def, false), "{owner:?}");
    }
}
