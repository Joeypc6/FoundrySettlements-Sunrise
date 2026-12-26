//! `animals_tests::jobs` (specs/ANIMALS.md 5, H1).

use super::super::data::AnimalDef;
use super::super::{AnimalData, CorpseState, HerdAnimal, Marks, Owner, handle_of, herd, jobs, ranch, tame};
use crate::core::animals::corpse::keeps_corpse;
use crate::core::camp::{Camp, Task, TaskKind, Workplace, Zone, ZoneKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::titles::{built_in_titles, earned_titles};
use crate::core::work::HERD_CAP;
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Priorities, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    time: u64,
    creatures: Vec<Creature>,
    containers: HashMap<Pos, Counts>,
    defs: HashMap<String, AnimalDef>,
    animal_data: HashMap<u64, AnimalData>,
    colonist_pos: HashMap<ColonistId, Vec3>,
    tame_result: Option<Result<bool, Reason>>,
    tame_calls: Vec<(ColonistId, u64, String)>,
}

impl World for TestWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.colonist_pos.get(&c).copied()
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
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn tame_animal(&mut self, c: ColonistId, handle: u64, item: &str, sure: bool) -> Result<bool, Reason> {
        self.tame_calls.push((c, handle, item.to_owned()));
        if sure {
            return Ok(true);
        }
        self.tame_result.clone().unwrap_or(Ok(true))
    }
}

fn camp_with_id(colony_id: u32) -> Camp {
    let mut camp = Camp::new(1, "HerdCamp", [0, 64, 0]);
    camp.colony_id = colony_id;
    camp
}

fn add_handler(camp: &mut Camp, uuid: u128, name: &str, level: u32, hired_wp: Option<u32>) -> ColonistId {
    let id = camp.recruit(uuid, name, 0).expect("recruit handler");
    let c = camp.colonists.iter_mut().find(|c| c.id == id).unwrap();
    c.traits.clear();
    c.passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    c.priorities = Priorities::starting();
    c.priorities.set(Work::Ranch, 1);
    c.set_skill(Work::Ranch, i64::from(level));
    if let Some(wp) = hired_wp {
        c.hired = Some(Work::Ranch);
        c.workplace = Some(wp);
    }
    id
}

fn cow_def() -> AnimalDef {
    AnimalDef {
        wildness: Some(0.0),
        min_handling: Some(0),
        foods: Some(vec!["minecraft:wheat".into()]),
        body_size: Some(2.4),
        pen: Some(true),
        herd: Some("cowboy".into()),
        ..Default::default()
    }
}

fn sheep_def() -> AnimalDef {
    AnimalDef {
        wildness: Some(0.0),
        min_handling: Some(0),
        foods: Some(vec!["minecraft:wheat".into()]),
        body_size: Some(1.2),
        pen: Some(true),
        herd: Some("shepherd".into()),
        ..Default::default()
    }
}

fn horse_def() -> AnimalDef {
    AnimalDef {
        wildness: Some(0.35),
        min_handling: Some(6),
        foods: Some(vec!["minecraft:apple".into(), "minecraft:wheat".into()]),
        body_size: Some(2.0),
        pen: Some(true),
        herd: Some("stable".into()),
        ..Default::default()
    }
}

fn workplace(id: u32, building: &str, tier: u8) -> Workplace {
    Workplace {
        id,
        work: Work::Ranch,
        tier,
        origin: [0, 64, 0],
        rot: 0,
        station: [0, 64, 0],
        upgrading: None,
        style: None,
        building: building.into(),
    }
}

#[test]
fn herd_upsert_mark_forget_and_tick_refreshes_loaded_and_drops_dead() {
    let mut camp = camp_with_id(7);
    let mut w = TestWorld::default();

    let u1: u128 = 101;
    let u2: u128 = 102;
    let u3: u128 = 103;
    let u4: u128 = 104;

    // Wild row marked tame, then cleared -> dropped.
    herd::upsert(
        &mut camp,
        HerdAnimal { uuid: u1, kind: "minecraft:cow".into(), name: "Bessie".into(), pos: [1, 64, 1], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
    );
    assert!(herd::row(&camp, u1).is_some());
    assert_eq!(herd::mark(&mut camp, u1, Marks::default()), herd::Marked::Set);
    assert!(herd::row(&camp, u1).is_none(), "clearing marks on an untamed row drops it");
    assert_eq!(herd::mark(&mut camp, u1, Marks { tame: true, ..Default::default() }), herd::Marked::NoRow);

    // Tamed loaded animal: tick refreshes pos and data from live entity and clears tame mark.
    herd::upsert(
        &mut camp,
        HerdAnimal {
            uuid: u2,
            kind: "minecraft:cow".into(),
            name: "Daisy".into(),
            pos: [1, 64, 1],
            marks: Marks { tame: true, ..Default::default() },
            pen: Some(99), // stale pen id (not in camp.zones)
            data: AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() },
            ..Default::default()
        },
    );
    // Unloaded ("Away") tamed animal: stays in herd.
    herd::upsert(
        &mut camp,
        HerdAnimal {
            uuid: u3,
            kind: "minecraft:sheep".into(),
            name: "Woolly".into(),
            pos: [5, 64, 5],
            marks: Marks::default(),
            pen: None,
            data: AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() },
            ..Default::default()
        },
    );
    // Dead animal: dropped by tick.
    herd::upsert(
        &mut camp,
        HerdAnimal {
            uuid: u4,
            kind: "minecraft:pig".into(),
            name: "Porky".into(),
            pos: [2, 64, 2],
            marks: Marks::default(),
            pen: None,
            data: AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() },
            ..Default::default()
        },
    );

    let h2 = handle_of(u2);
    let h4 = handle_of(u4);
    w.creatures.push(Creature { handle: h2, kind: "minecraft:cow".into(), pos: [8.4, 64.0, 9.2], tamed: true, owner: Some(Owner::Colony(7)), ..Default::default() });
    w.creatures.push(Creature { handle: h4, kind: "minecraft:pig".into(), pos: [2.0, 64.0, 2.0], corpse: true, ..Default::default() });
    w.animal_data.insert(h2, AnimalData { owner: Some(Owner::Colony(7)), food: 1.5, ..Default::default() });

    camp.watch(&w);
    herd::tick(&mut camp, &mut w, 200);

    let r2 = herd::row(&camp, u2).expect("loaded tamed animal remains");
    assert_eq!(r2.pos, [8, 64, 9]);
    assert!(!r2.marks.tame);
    assert_eq!(r2.pen, None, "stale pen reference cleared");
    assert!((r2.data.food - 1.5).abs() < 1e-5, "entity data wins when loaded");

    assert!(herd::row(&camp, u3).is_some(), "unloaded tamed animal stays as Away");
    assert!(herd::row(&camp, u4).is_none(), "dead animal is dropped from herd");

    // Forget removes remaining row.
    assert!(herd::forget(&mut camp, u3));
    assert!(!herd::forget(&mut camp, u3));

    // Ownership transfer to player drops row on tick.
    w.animal_data.insert(h2, AnimalData { owner: Some(Owner::Player(42)), ..Default::default() });
    herd::tick(&mut camp, &mut w, 240);
    assert!(herd::row(&camp, u2).is_none(), "animal transferred to player is dropped from colony herd");

    // CorpseState in cached data also drops row even if unloaded.
    herd::upsert(
        &mut camp,
        HerdAnimal {
            uuid: u1,
            kind: "minecraft:cow".into(),
            name: "Gone".into(),
            pos: [0, 64, 0],
            marks: Marks::default(),
            pen: None,
            data: AnimalData { owner: Some(Owner::Colony(7)), corpse: Some(CorpseState { died: 10, rot: 0.0, last: 10, burnt: false, ..CorpseState::default() }), ..Default::default() },
            ..Default::default()
        },
    );
    herd::tick(&mut camp, &mut w, 260);
    assert!(herd::row(&camp, u1).is_none());
}

#[test]
fn tame_job_planned_only_when_marked_ready_and_loaded() {
    let mut camp = camp_with_id(1);
    let mut w = TestWorld { time: 500, ..Default::default() };
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.defs.insert(
        "minecraft:chicken".into(),
        AnimalDef { wildness: Some(0.0), min_handling: Some(0), foods: Some(vec!["#minecraft:chicken_food".into()]), ..Default::default() },
    );
    w.defs.insert(
        "minecraft:spider".into(),
        AnimalDef { wildness: Some(0.85), min_handling: Some(12), foods: Some(vec!["minecraft:spider_eye".into()]), tame_only_when_downed: Some(true), ..Default::default() },
    );

    let cow_u: u128 = 201;
    let cd_u: u128 = 202;
    let chick_u: u128 = 203;
    let spider_u: u128 = 204;
    let cow_h = handle_of(cow_u);
    let cd_h = handle_of(cd_u);
    let chick_h = handle_of(chick_u);
    let spider_h = handle_of(spider_u);

    w.creatures = vec![
        Creature { handle: cow_h, kind: "minecraft:cow".into(), pos: [3.0, 64.0, 2.0], ..Default::default() },
        Creature { handle: cd_h, kind: "minecraft:cow".into(), pos: [4.0, 64.0, 2.0], ..Default::default() },
        Creature { handle: chick_h, kind: "minecraft:chicken".into(), pos: [5.0, 64.0, 2.0], ..Default::default() },
        Creature { handle: spider_h, kind: "minecraft:spider".into(), pos: [6.0, 64.0, 2.0], hostile: true, ..Default::default() },
    ];
    w.animal_data.insert(cd_h, AnimalData { next_tame: 1000, ..Default::default() });

    // Mark all four for taming.
    for (uuid, kind) in [(cow_u, "minecraft:cow"), (cd_u, "minecraft:cow"), (chick_u, "minecraft:chicken"), (spider_u, "minecraft:spider")] {
        herd::upsert(
            &mut camp,
            HerdAnimal { uuid, kind: kind.into(), name: kind.into(), pos: [3, 64, 2], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
        );
    }

    camp.watch(&w);
    let mut board = Vec::new();
    jobs::plan(&camp, &w, &mut board);

    // Cow and chicken are planned; cooldown cow and standing spider are skipped.
    assert!(board.iter().any(|j| matches!(&j.key, JobKey::Tame { target } if *target == cow_h)));
    assert!(!board.iter().any(|j| matches!(&j.key, JobKey::Tame { target } if *target == cd_h)), "cooldown suppresses Tame");
    assert!(!board.iter().any(|j| matches!(&j.key, JobKey::Tame { target } if *target == spider_h)), "standing spider cannot be tamed");
    let chick_job = board.iter().find(|j| matches!(&j.key, JobKey::Tame { target } if *target == chick_h)).expect("chicken planned");
    assert!(
        matches!(&chick_job.detail, Detail::Tame { food, .. } if food == "minecraft:wheat_seeds"),
        "tag-only food resolves to concrete breed_food fallback"
    );

    // Once cooldown expires, the second cow is planned too.
    w.time = 1000;
    board.clear();
    jobs::plan(&camp, &w, &mut board);
    assert!(board.iter().any(|j| matches!(&j.key, JobKey::Tame { target } if *target == cd_h)));

    // Turning taming rule off suppresses all Tame jobs.
    camp.rt.animal_rules.taming = false;
    board.clear();
    jobs::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
}

#[test]
fn tame_job_stage_refusal_reasons_and_permitted_skill_gate() {
    assert_eq!(jobs::skill(1), 2);
    assert_eq!(jobs::skill(5), 10);
    assert_eq!(jobs::skill(10), 20);

    let mut camp = camp_with_id(1);
    let mut w = TestWorld { time: 100, ..Default::default() };
    w.defs.insert("minecraft:horse".into(), horse_def()); // min_handling = 6 -> needs level 3

    let horse_u: u128 = 301;
    let horse_h = handle_of(horse_u);
    w.creatures.push(Creature { handle: horse_h, kind: "minecraft:horse".into(), pos: [4.0, 64.0, 0.0], ..Default::default() });
    herd::upsert(
        &mut camp,
        HerdAnimal { uuid: horse_u, kind: "minecraft:horse".into(), name: "Horse".into(), pos: [4, 64, 0], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
    );

    add_handler(&mut camp, 1, "Novice", 2, None); // s = 4 < 6
    add_handler(&mut camp, 2, "Skilled", 3, None); // s = 6 >= 6

    camp.watch(&w);
    camp.plan(&w);

    let tame_job = camp.rt.board.iter().find(|j| matches!(j.key, JobKey::Tame { target } if target == horse_h)).cloned().expect("Tame job planned");

    // Skill gate in permitted: novice refused, skilled allowed.
    assert!(!jobs::permitted(&camp, &camp.colonists[0], &tame_job));
    assert!(jobs::permitted(&camp, &camp.colonists[1], &tame_job));

    // Staging by novice returns handling-skill refusal.
    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    let err = jobs::stage(&mut camp, 0, &tame_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap_err();
    assert!(matches!(err, Reason::Refused(ref msg) if msg.contains("handling")));

    // Staging by skilled handler with no apples in stock returns WaitingFor("minecraft:apple").
    let err = jobs::stage(&mut camp, 1, &tame_job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap_err();
    assert_eq!(err, Reason::WaitingFor("minecraft:apple".into()));

    // Put wheat (second accepted food) in stockpile: plan picks stocked wheat and stage succeeds.
    let chest = [1, 64, 0];
    camp.rt.stockpiles.push(chest);
    w.containers.insert(chest, Counts::from([("minecraft:wheat".into(), 4)]));
    let mut board = Vec::new();
    jobs::plan(&camp, &w, &mut board);
    let tame_job = board.into_iter().find(|j| matches!(j.key, JobKey::Tame { target } if target == horse_h)).expect("Tame job planned with wheat");
    assert!(matches!(&tame_job.detail, Detail::Tame { food, .. } if food == "minecraft:wheat"));

    stages.clear();
    reserved.clear();
    jobs::stage(&mut camp, 1, &tame_job, &w, &Counts::new(), &mut stages, &mut reserved).expect("stage succeeds with stocked wheat");
    assert_eq!(stages.len(), 2, "fetch stage + TameAnimal stage");
    assert!(matches!(stages[0].action, Action::Take { ref item, count: 1, .. } if item == "minecraft:wheat"));
    assert!(matches!(stages[1].action, Action::TameAnimal { target, ref item } if target == horse_h && item == "minecraft:wheat"));
}

#[test]
fn tame_job_act_awards_handling_xp_and_updates_herd() {
    let mut camp = camp_with_id(3);
    let mut w = TestWorld { time: 200, ..Default::default() };
    let u: u128 = 401;
    let h = handle_of(u);
    add_handler(&mut camp, 1, "Ada", 1, None);
    herd::upsert(
        &mut camp,
        HerdAnimal { uuid: u, kind: "minecraft:cow".into(), name: "Cow".into(), pos: [2, 64, 0], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
    );

    // Failed attempt: awards 6 Handling XP, keeps tame mark, sets cooldown.
    w.tame_result = Some(Ok(false));
    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    let done = jobs::act(&mut camp, 0, &mut w, &Action::TameAnimal { target: h, item: "minecraft:wheat".into() }, 200).unwrap();
    assert!(done);
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + jobs::XP_TAME);
    assert!(!camp.colonists[0].title_progress.counters.contains_key("animals_tamed"));
    let row = herd::row(&camp, u).unwrap();
    assert!(row.marks.tame, "failed tame keeps tame mark for retry after cooldown");
    assert_eq!(row.data.next_tame, 200 + tame::TAME_COOLDOWN);

    // Successful attempt: awards 6 more Handling XP, clears tame mark, records colony owner.
    w.tame_result = Some(Ok(true));
    let done = jobs::act(&mut camp, 0, &mut w, &Action::TameAnimal { target: h, item: "minecraft:wheat".into() }, 15_000).unwrap();
    assert!(done);
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + 2 * jobs::XP_TAME);
    assert_eq!(camp.colonists[0].title_progress.counters.get("animals_tamed"), Some(&1));
    let row = herd::row(&camp, u).unwrap();
    assert!(!row.marks.tame);
    assert_eq!(row.data.owner, Some(Owner::Colony(3)));
}

#[test]
fn a_downed_hostile_creature_is_tamed_like_any_other_animal() {
    let mut camp = camp_with_id(3);
    let mut w = TestWorld { time: 200, ..Default::default() };
    w.defs.insert(
        "scorpions:scorpion".into(),
        AnimalDef { wildness: Some(0.5), min_handling: Some(0), foods: Some(vec!["minecraft:spider_eye".into()]), tame_only_when_downed: Some(true), ..Default::default() },
    );
    let u: u128 = 402;
    let h = handle_of(u);
    w.creatures.push(Creature { handle: h, kind: "scorpions:scorpion".into(), pos: [4.0, 64.0, 0.0], hostile: true, downed: true, ..Default::default() });
    add_handler(&mut camp, 1, "Ada", 1, None);
    herd::upsert(
        &mut camp,
        HerdAnimal { uuid: u, kind: "scorpions:scorpion".into(), name: "Scorpion".into(), pos: [4, 64, 0], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
    );
    let chest = [1, 64, 0];
    camp.rt.stockpiles.push(chest);
    w.containers.insert(chest, Counts::from([("minecraft:spider_eye".into(), 1)]));

    camp.watch(&w);
    assert!(camp.rt.threats.is_empty(), "nobody is sent to fight a downed creature");
    let mut board = Vec::new();
    jobs::plan(&camp, &w, &mut board);
    let job = board.into_iter().find(|j| matches!(j.key, JobKey::Tame { target } if target == h)).expect("Tame job planned");
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    jobs::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).expect("food is fetched and offered");
    assert!(matches!(stages.last().map(|s| &s.action), Some(Action::TameAnimal { target, .. }) if *target == h));

    w.tame_result = Some(Ok(true));
    jobs::act(&mut camp, 0, &mut w, &Action::TameAnimal { target: h, item: "minecraft:spider_eye".into() }, 200).unwrap();
    assert_eq!(w.tame_calls.len(), 1);
    assert_eq!(herd::row(&camp, u).unwrap().data.owner, Some(Owner::Colony(3)));
}

#[test]
fn herder_hut_worker_takes_own_hut_kinds_first() {
    let mut camp = camp_with_id(1);
    let mut w = TestWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.defs.insert("minecraft:sheep".into(), sheep_def());

    // Cowboy hut uses canonical building id "ranch" (empty `building` on Work::Ranch workplace).
    camp.workplaces.push(workplace(10, "", 1));
    camp.workplaces.push(workplace(11, "shepherd", 1));

    let cowboy_id = add_handler(&mut camp, 1, "Cowboy", 2, Some(10));
    let shepherd_id = add_handler(&mut camp, 2, "Shepherd", 2, Some(11));
    let freelance_id = add_handler(&mut camp, 3, "Freelance", 2, None);
    w.colonist_pos.insert(cowboy_id, [0.0, 64.0, 0.0]);
    w.colonist_pos.insert(shepherd_id, [0.0, 64.0, 0.0]);
    w.colonist_pos.insert(freelance_id, [0.0, 64.0, 0.0]);

    // Sheep job is closer (at x=1), cow job is farther (at x=10).
    let sheep_job = Job {
        key: JobKey::FeedAnimal { target: 1 },
        at: [1, 64, 0],
        urgent: false,
        detail: Detail::FeedAnimal { kind: "minecraft:sheep".into(), food: "minecraft:wheat".into() },
    };
    let cow_job = Job {
        key: JobKey::FeedAnimal { target: 2 },
        at: [10, 64, 0],
        urgent: false,
        detail: Detail::FeedAnimal { kind: "minecraft:cow".into(), food: "minecraft:wheat".into() },
    };
    camp.rt.board = vec![sheep_job.clone(), cow_job.clone()];

    // Cowboy takes the cow job first despite it being farther away.
    assert_eq!(camp.choose(0, &w).unwrap().key, cow_job.key);
    // Shepherd takes the sheep job first.
    assert_eq!(camp.choose(1, &w).unwrap().key, sheep_job.key);
    // Freelance handler (no hut) picks the closer sheep job.
    assert_eq!(camp.choose(2, &w).unwrap().key, sheep_job.key);
}

#[test]
fn herder_hut_level_raises_pasture_herd_cap_and_skips_hungry_tamed_breeders() {
    let mut camp = camp_with_id(1);
    let mut w = TestWorld::default();
    let def = cow_def();
    w.defs.insert("minecraft:cow".into(), def.clone());

    let zone = Zone { name: None, id: 1, kind: ZoneKind::Pasture, min: [-10, 60, -10], max: [10, 70, 10] };
    camp.zones.push(zone);
    let chest = [0, 64, 0];
    camp.rt.stockpiles.push(chest);
    w.containers.insert(chest, Counts::from([("minecraft:wheat".into(), 16)]));

    // 12 cows (= HERD_CAP) in the pasture: no hut -> cap 12 -> no Breed job.
    for h in 1..=(HERD_CAP as u64) {
        w.creatures.push(Creature { handle: h, kind: "minecraft:cow".into(), pos: [0.0, 64.0, 0.0], can_breed: true, ..Default::default() });
    }
    camp.watch(&w);
    assert_eq!(ranch::herd_cap(&camp, Some(&def)), HERD_CAP);
    let mut board = Vec::new();
    ranch::plan(&camp, &w, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })), "at base HERD_CAP without hut, no Breed");

    // Level 1 cowboy hut raises cap by 4 -> 16 -> Breed is now planned.
    camp.workplaces.push(workplace(1, "cowboy", 1));
    assert_eq!(ranch::herd_cap(&camp, Some(&def)), HERD_CAP + 4);
    board.clear();
    ranch::plan(&camp, &w, &mut board);
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })), "level 1 hut raises cap to 16");

    // 16 cows at level 1 -> capped again; upgrading hut to level 2 raises cap to 20.
    for h in ((HERD_CAP as u64) + 1)..=((HERD_CAP + 4) as u64) {
        w.creatures.push(Creature { handle: h, kind: "minecraft:cow".into(), pos: [0.0, 64.0, 0.0], can_breed: true, ..Default::default() });
    }
    camp.watch(&w);
    board.clear();
    ranch::plan(&camp, &w, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })));

    camp.workplaces[0].tier = 2;
    assert_eq!(ranch::herd_cap(&camp, Some(&def)), HERD_CAP + 8);
    board.clear();
    ranch::plan(&camp, &w, &mut board);
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })));

    // Only Fed tamed animals breed (spec 5A).
    w.creatures = vec![
        Creature { handle: 50, kind: "minecraft:cow".into(), pos: [0.0, 64.0, 0.0], can_breed: true, tamed: true, owner: Some(Owner::Colony(1)), ..Default::default() },
        Creature { handle: 51, kind: "minecraft:cow".into(), pos: [1.0, 64.0, 0.0], can_breed: true, tamed: true, owner: Some(Owner::Colony(1)), ..Default::default() },
    ];
    w.animal_data.insert(50, AnimalData { owner: Some(Owner::Colony(1)), food: 2.0, ..Default::default() }); // Fed
    w.animal_data.insert(51, AnimalData { owner: Some(Owner::Colony(1)), food: 0.1, ..Default::default() }); // Urgent (not Fed)
    camp.watch(&w);
    board.clear();
    ranch::plan(&camp, &w, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })), "hungry tamed cow does not breed");

    w.animal_data.insert(51, AnimalData { owner: Some(Owner::Colony(1)), food: 2.0, ..Default::default() }); // Fed
    board.clear();
    ranch::plan(&camp, &w, &mut board);
    assert!(board.iter().any(|j| matches!(j.key, JobKey::Breed { .. })), "two Fed tamed cows breed");
}

#[test]
fn herd_and_pens_round_trip_save_and_old_save_loads_empty() {
    let mut camp = camp_with_id(5);
    herd::upsert(
        &mut camp,
        HerdAnimal {
            uuid: 0xDEAD_BEEF_CAFE_BABE,
            kind: "minecraft:cow".into(),
            name: "Bessie".into(),
            pos: [12, 64, -4],
            marks: Marks { tame: false, slaughter: true, release: false },
            pen: Some(2),
            data: AnimalData { owner: Some(Owner::Colony(5)), food: 1.8, ..Default::default() },
            ..Default::default()
        },
    );

    let json = serde_json::to_string(&camp).expect("serialize camp");
    let loaded: Camp = serde_json::from_str(&json).expect("deserialize camp");
    assert_eq!(loaded.herd, camp.herd);

    // Strip `herd` and `pens` to simulate an older save.
    let mut val: serde_json::Value = serde_json::from_str(&json).unwrap();
    val.as_object_mut().unwrap().remove("herd");
    val.as_object_mut().unwrap().remove("pens");
    let old: Camp = serde_json::from_value(val).expect("old save loads cleanly");
    assert!(old.herd.is_empty());
    assert!(old.pens.is_empty());
}

const HUNT_UUID: u128 = 7;

fn start_hunt(camp: &mut Camp, target: u64) {
    let hunt = TaskKind::Job(JobKey::Hunt { target });
    camp.colonists[0].task = Some(Task::new(hunt, vec![Stage::new([1, 64, 1], Action::Attack { target })], vec![], 0));
}

fn hunted(camp: &Camp, i: usize) -> u64 {
    camp.colonists[i].title_progress.counters.get("animals_hunted").copied().unwrap_or(0)
}

fn hunt_camp() -> (Camp, TestWorld) {
    let mut camp = camp_with_id(1);
    add_handler(&mut camp, HUNT_UUID, "Ada", 1, None);
    (camp, TestWorld::default())
}

fn hunt_step(camp: &mut Camp, w: &mut TestWorld) {
    camp.run_stage(0, w, [1.5, 64.0, 1.5], 100);
}

fn corpse_of(handle: u64) -> Creature {
    Creature { handle, kind: "minecraft:chicken".into(), pos: [1.5, 64.0, 1.5], corpse: true, ..Default::default() }
}

#[test]
fn a_hunt_kill_that_leaves_no_body_is_credited_once() {
    for corpses in [true, false] {
        let (mut camp, mut w) = hunt_camp();
        camp.rt.animal_rules.animals = true;
        camp.rt.animal_rules.corpses = corpses;
        assert!(!keeps_corpse(&camp, true), "no butcher table");
        start_hunt(&mut camp, 9);
        assert!(jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0));
        hunt_step(&mut camp, &mut w);
        assert_eq!(hunted(&camp, 0), 1, "corpses {corpses}");
        assert!(camp.colonists[0].task.is_none());
        assert!(!jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0), "the same kill again");
        assert_eq!(hunted(&camp, 0), 1);
    }
}

#[test]
fn a_hunt_dropped_after_the_kill_keeps_its_one_credit() {
    let (mut camp, mut w) = hunt_camp();
    start_hunt(&mut camp, 9);
    assert!(jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0));
    assert!(!jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0), "reported twice");
    camp.abort(0);
    hunt_step(&mut camp, &mut w);
    assert!(!jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0), "reported after the job was dropped");
    assert_eq!(hunted(&camp, 0), 1);
}

#[test]
fn a_hunt_kill_with_a_body_is_credited_once() {
    let (mut camp, mut w) = hunt_camp();
    camp.rt.dead_animals = vec![corpse_of(9)];
    start_hunt(&mut camp, 9);
    assert!(jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0));
    assert!(!jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 9, 0), "seen twice before the stage ran");
    hunt_step(&mut camp, &mut w);
    assert_eq!(hunted(&camp, 0), 1);
    start_hunt(&mut camp, 9);
    hunt_step(&mut camp, &mut w);
    assert_eq!(hunted(&camp, 0), 1, "the body alone is no kill");
}

#[test]
fn a_death_the_hunter_did_not_cause_is_not_credited() {
    let (mut camp, mut w) = hunt_camp();
    add_handler(&mut camp, 8, "Bea", 1, None);
    start_hunt(&mut camp, 9);
    assert!(!jobs::confirm_hunt_kill(&mut camp, 8, 9, 0), "a colonist not on that hunt");
    assert!(!jobs::confirm_hunt_kill(&mut camp, 99, 9, 0), "not a colonist");
    assert!(!jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, 10, 0), "another animal");
    camp.rt.dead_animals = vec![corpse_of(9)];
    hunt_step(&mut camp, &mut w);
    assert_eq!((hunted(&camp, 0), hunted(&camp, 1)), (0, 0));
    assert!(camp.colonists[0].task.is_none(), "the hunt is over");
}

#[test]
fn a_target_that_escapes_or_unloads_is_not_credited() {
    let (mut camp, mut w) = hunt_camp();
    start_hunt(&mut camp, 9);
    hunt_step(&mut camp, &mut w);
    assert_eq!(hunted(&camp, 0), 0);
    assert!(camp.colonists[0].task.is_none());
}

#[test]
fn thirty_hunt_kills_earn_the_hunter_title_and_twenty_nine_do_not() {
    let (mut camp, mut w) = hunt_camp();
    let titles = built_in_titles();
    let has_title = |camp: &Camp| earned_titles(&titles, &camp.colonists[0].title_progress, 0).iter().any(|t| t.id == "hunter");
    for target in 1..=30 {
        assert!(!has_title(&camp), "after {} kills", target - 1);
        start_hunt(&mut camp, target);
        assert!(jobs::confirm_hunt_kill(&mut camp, HUNT_UUID, target, 0));
        hunt_step(&mut camp, &mut w);
    }
    assert_eq!(hunted(&camp, 0), 30);
    assert!(has_title(&camp));
}

#[test]
fn an_inspired_handler_cannot_fail_one_taming() {
    use crate::core::inspirations::Kind;
    let mut camp = camp_with_id(3);
    let mut w = TestWorld { time: 200, tame_result: Some(Ok(false)), ..Default::default() };
    let u: u128 = 401;
    add_handler(&mut camp, 1, "Ada", 5, None);
    camp.colonists[0].priorities.0[Work::Ranch.index()] = 3;
    herd::upsert(
        &mut camp,
        HerdAnimal { uuid: u, kind: "minecraft:cow".into(), name: "Cow".into(), pos: [2, 64, 0], marks: Marks { tame: true, ..Default::default() }, pen: None, data: AnimalData::default(), ..Default::default() },
    );
    let action = Action::TameAnimal { target: handle_of(u), item: "minecraft:wheat".into() };
    assert!(camp.inspire(0, Kind::InspiredTaming, 200));
    jobs::act(&mut camp, 0, &mut w, &action, 200).unwrap();
    assert_eq!(herd::row(&camp, u).unwrap().data.owner, Some(Owner::Colony(3)));
    assert_eq!(camp.colonists[0].inspiration, None, "used up");
}
