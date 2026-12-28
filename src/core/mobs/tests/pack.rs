//! `mobs_tests::pack`.

use crate::core::animals::data::{AnimalDef, Breed};
use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use crate::core::animals::{AnimalData, HerdAnimal, Owner, handle_of};
use crate::core::camp::Camp;
use crate::core::factions::KILL_ALLIED_VISITOR;
use crate::core::goodwill::{self, Killer};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::mobs::pack::{
    self, MIN_HAUL_DIST, ONE_LOAD, caravan_animal_kind, caravan_animals, effective_pack_slots,
    eligible_for_haul, owed_before_peaceful, scale_offers, stock_factor,
};
use crate::core::mobs::ui_pack::{self, PackLive};
use crate::core::mobs::MobClick;
use crate::core::screens::{Click, Live, Screen};
use crate::core::traders::{Kind, Offer};
use crate::core::ui::paper::Row;
use crate::core::ui::view::Body;
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
struct TaggedStack {
    item: String,
    count: u32,
    tag: String,
}

#[derive(Default)]
struct PackWorld {
    defs: HashMap<String, AnimalDef>,
    data: HashMap<u64, AnimalData>,
    creatures: Vec<Creature>,
    containers: HashMap<Pos, Vec<TaggedStack>>,
    packs: HashMap<u64, Vec<TaggedStack>>,
    leashes: Vec<(ColonistId, u64, bool)>,
    desert: bool,
    spawned: Vec<(String, u128, u128)>,
    removed: Vec<u128>,
    next_uuid: u128,
}

impl PackWorld {
    fn with_defaults() -> Self {
        let mut w = PackWorld { next_uuid: 1000, ..Default::default() };
        for (kind, slots) in [
            ("minecraft:horse", 4),
            ("minecraft:donkey", 6),
            ("minecraft:mule", 6),
            ("minecraft:llama", 5),
            ("minecraft:camel", 7),
            ("minecraft:strider", 5),
        ] {
            w.defs.insert(kind.into(), AnimalDef { pack_slots: Some(slots), ..Default::default() });
        }
        w
    }

    fn add_animal(&mut self, camp: &mut Camp, uuid: u128, kind: &str, pos: Pos) -> u64 {
        let handle = handle_of(uuid);
        let data = AnimalData { owner: Some(Owner::Colony(camp.colony_id)), ..Default::default() };
        self.data.insert(handle, data.clone());
        let c = Creature {
            handle,
            kind: kind.into(),
            pos: [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5],
            tamed: true,
            ..Default::default()
        };
        self.creatures.push(c);
        camp.herd.push(HerdAnimal {
            uuid,
            kind: kind.into(),
            name: kind.into(),
            pos,
            data,
            ..Default::default()
        });
        handle
    }
}

impl World for PackWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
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
    fn block(&self, p: Pos) -> BlockView {
        if p[1] == 63 {
            BlockView::Block { id: "minecraft:stone".into(), mature: false }
        } else {
            BlockView::Air
        }
    }

    fn container(&self, p: Pos) -> Option<Counts> {
        let stacks = self.containers.get(&p)?;
        let mut out = Counts::new();
        for s in stacks {
            *out.entry(s.item.clone()).or_default() += s.count;
        }
        Some(out)
    }

    fn creatures(&self, _around: Pos, _radius: i32) -> Vec<Creature> {
        self.creatures.clone()
    }

    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }

    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.data.get(&handle).cloned()
    }

    fn leash_animal(&mut self, c: ColonistId, handle: u64, on: bool) -> Result<(), Reason> {
        self.leashes.push((c, handle, on));
        Ok(())
    }

    fn pack_load(&mut self, handle: u64, from: Pos, item: &str, count: u32) -> Result<u32, Reason> {
        let kind = self.creatures.iter().find(|c| c.handle == handle).map(|c| c.kind.clone()).unwrap_or_default();
        let def = self.defs.get(&kind).ok_or_else(|| Reason::Refused("no def".into()))?;
        let breed = self.data.get(&handle).map_or(0, |d| d.breed);
        let slots = usize::from(effective_pack_slots(def, breed));
        let src = self.containers.get_mut(&from).ok_or_else(|| Reason::Refused("no src".into()))?;
        let pack = self.packs.entry(handle).or_default();
        let mut moved = 0u32;
        let mut i = 0;
        while i < src.len() && moved < count && pack.len() < slots {
            if src[i].item == item {
                let take = src[i].count.min(count - moved);
                let tag = src[i].tag.clone();
                if take == src[i].count {
                    let st = src.remove(i);
                    pack.push(st);
                } else {
                    src[i].count -= take;
                    pack.push(TaggedStack { item: item.into(), count: take, tag });
                    i += 1;
                }
                moved += take;
            } else {
                i += 1;
            }
        }
        Ok(moved)
    }

    fn pack_unload(&mut self, handle: u64, to: Pos) -> Result<u32, Reason> {
        let stacks = self.packs.remove(&handle).unwrap_or_default();
        let dst = self.containers.entry(to).or_default();
        let mut moved = 0u32;
        for s in stacks {
            moved += s.count;
            dst.push(s);
        }
        Ok(moved)
    }

    fn is_desert(&self, _pos: Pos) -> bool {
        self.desert
    }

    fn guest_spawn(&mut self, _name: &str, _at: Vec3) -> Result<u128, Reason> {
        self.next_uuid += 1;
        Ok(self.next_uuid)
    }

    fn guest_walk(&mut self, _uuid: u128, _to: Pos, _speed: f64) {}

    fn guest_remove(&mut self, uuid: u128) {
        self.removed.push(uuid);
    }

    fn spawn_caravan_animal(&mut self, kind: &str, _at: Vec3, leader: u128) -> Result<u128, ()> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.spawned.push((kind.into(), u, leader));
        Ok(u)
    }
}

#[test]
fn slot_limits_and_breed_bonus_cap_at_nine() {
    let donkey = AnimalDef { pack_slots: Some(6), ..Default::default() };
    assert_eq!(effective_pack_slots(&donkey, 0), 6);
    let wolf = AnimalDef {
        pack_slots: Some(0),
        breeds: Some(vec![Breed { key: "carries_more".into(), pack_slots: 2, train_bonus: 0 }]),
        ..Default::default()
    };
    assert_eq!(effective_pack_slots(&wolf, 0), 0);
    assert_eq!(effective_pack_slots(&wolf, 1), 2);
    let capped = AnimalDef {
        pack_slots: Some(8),
        breeds: Some(vec![Breed { key: "big".into(), pack_slots: 4, train_bonus: 0 }]),
        ..Default::default()
    };
    assert_eq!(effective_pack_slots(&capped, 1), 9);
    assert!(eligible_for_haul("minecraft:donkey", 6));
    assert!(!eligible_for_haul("minecraft:strider", 5));
    assert!(!eligible_for_haul("minecraft:cow", 0));
}

#[test]
fn hauler_picks_nearest_free_animal_never_strider_never_under_24_blocks() {
    let mut camp = Camp::new(1, "PackTown", [0, 64, 0]);
    camp.colony_id = 7;
    let stock = [0, 64, 0];
    let near_to = [10, 64, 0];
    let far_to = [MIN_HAUL_DIST as i32 + 4, 64, 0];
    camp.rt.stockpiles.push(stock);
    let mut w = PackWorld::with_defaults();
    w.containers.insert(
        stock,
        vec![
            TaggedStack { item: "minecraft:cobblestone".into(), count: 64, tag: "named:quarry".into() },
            TaggedStack { item: "minecraft:cobblestone".into(), count: 64, tag: "named:quarry2".into() },
        ],
    );
    let _strider = w.add_animal(&mut camp, 10, "minecraft:strider", [1, 64, 0]);
    let far_horse = w.add_animal(&mut camp, 20, "minecraft:horse", [12, 64, 0]);
    let near_donkey = w.add_animal(&mut camp, 30, "minecraft:donkey", [3, 64, 0]);

    // Under 24 blocks: no PackHaul planned.
    let mut board = vec![Job {
        key: JobKey::Deliver { order: 1, item: "minecraft:cobblestone".into(), batch: 0 },
        at: near_to,
        urgent: false,
        detail: Detail::Deliver { item: "minecraft:cobblestone".into(), count: 32, to: near_to },
    }];
    pack::plan(&camp, &w, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::PackHaul { .. })));

    // 24+ blocks and > ONE_LOAD: picks nearest non-strider (donkey, not strider or far horse).
    let mut board = vec![Job {
        key: JobKey::Deliver { order: 1, item: "minecraft:cobblestone".into(), batch: 0 },
        at: far_to,
        urgent: false,
        detail: Detail::Deliver { item: "minecraft:cobblestone".into(), count: 32, to: far_to },
    }];
    pack::plan(&camp, &w, &mut board);
    let job = board.iter().find(|j| matches!(j.key, JobKey::PackHaul { .. })).expect("pack haul job");
    assert_eq!(job.key, JobKey::PackHaul { animal: near_donkey });
    assert_ne!(job.key, JobKey::PackHaul { animal: far_horse });

    // Rule off: nothing planned.
    camp.rt.mob_rules.pack_animals = false;
    let mut board_off = vec![Job {
        key: JobKey::Deliver { order: 1, item: "minecraft:cobblestone".into(), batch: 0 },
        at: far_to,
        urgent: false,
        detail: Detail::Deliver { item: "minecraft:cobblestone".into(), count: 32, to: far_to },
    }];
    pack::plan(&camp, &w, &mut board_off);
    assert!(!board_off.iter().any(|j| matches!(j.key, JobKey::PackHaul { .. })));
    assert!(ONE_LOAD == 64);
}

#[test]
fn components_survive_pack_load_and_unload_and_slot_limit_is_enforced() {
    let mut camp = Camp::new(1, "PackTown", [0, 64, 0]);
    camp.colony_id = 7;
    camp.enlist(55, "Ada", 0);
    let from = [0, 64, 0];
    let to = [30, 64, 0];
    let mut w = PackWorld::with_defaults();
    let horse = w.add_animal(&mut camp, 40, "minecraft:horse", [2, 64, 0]);
    // 5 stacks in source, horse has 4 pack_slots: at most 4 stacks load, tags survive unload.
    w.containers.insert(
        from,
        (0..5)
            .map(|k| TaggedStack { item: "minecraft:cobblestone".into(), count: 64, tag: format!("comp:{k}") })
            .collect(),
    );
    let job = Job {
        key: JobKey::PackHaul { animal: horse },
        at: from,
        urgent: false,
        detail: Detail::PackHaul { animal: horse, from, to, item: "minecraft:cobblestone".into(), count: 320 },
    };
    let mut stages: Vec<Stage> = Vec::new();
    let mut reserved = Vec::new();
    pack::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert_eq!(stages.len(), 4);
    assert!(matches!(stages[0].action, Action::Leash { target } if target == horse));
    assert!(matches!(stages[1].action, Action::PackLoad { target, .. } if target == horse));
    assert!(matches!(stages[2].action, Action::PackUnload { target, .. } if target == horse));
    assert!(matches!(stages[3].action, Action::Unleash { target, .. } if target == horse));

    pack::act(&mut camp, 0, &mut w, &stages[1].action, 100).unwrap();
    assert_eq!(w.packs[&horse].len(), 4, "capped at horse pack_slots = 4");
    assert_eq!(w.containers[&from].len(), 1, "5th stack left behind");
    pack::act(&mut camp, 0, &mut w, &stages[2].action, 120).unwrap();
    assert!(!w.packs.contains_key(&horse));
    let landed = &w.containers[&to];
    assert_eq!(landed.len(), 4);
    assert_eq!(landed[0].tag, "comp:0");
    assert_eq!(landed[3].tag, "comp:3");
}

#[test]
fn caravan_animal_count_stock_factor_biome_switch_and_kill_penalty() {
    assert_eq!(caravan_animals(0), 1);
    assert_eq!(caravan_animals(399), 1);
    assert_eq!(caravan_animals(400), 2);
    assert_eq!(caravan_animals(800), 3);
    assert_eq!(caravan_animals(5000), 3);
    assert!((stock_factor(0) - 1.0).abs() < 1e-6);
    assert!((stock_factor(1) - 1.15).abs() < 1e-6);
    assert!((stock_factor(2) - 1.30).abs() < 1e-6);
    assert!((stock_factor(3) - 1.45).abs() < 1e-6);
    assert_eq!(caravan_animal_kind(false), "minecraft:llama");
    assert_eq!(caravan_animal_kind(true), "minecraft:camel");

    let mut offers = vec![Offer { item: "minecraft:bread".into(), lot: 8, left: 10 }];
    scale_offers(&mut offers, 2);
    assert_eq!(offers[0].left, 13);

    // Desert caravan spawns camels, leaves with them, and killing an allied one costs KILL_ALLIED_VISITOR.
    let mut camp = Camp::new(1, "Oasis", [0, 64, 0]);
    camp.factions.ensure(1, 0);
    let faction = crate::core::factions::FactionKind::CivilSettlement.slot();
    camp.factions.set(faction, 90.0);
    let mut w = PackWorld::with_defaults();
    w.desert = true;
    assert!(camp.begin_caravan(&mut w, 1000, Kind::Bulk, faction));
    let car = camp.trade.caravan.as_ref().expect("caravan");
    assert!(!car.pack_animals.is_empty());
    assert!(w.spawned.iter().all(|(k, _, _)| k == "minecraft:camel"));
    let first_camel = car.pack_animals[0];
    let before_gw = camp.factions.get(faction).unwrap().goodwill;
    assert!(goodwill::member_killed(std::slice::from_mut(&mut camp), first_camel, Killer::Player(1), 1100));
    let after_gw = camp.factions.get(faction).unwrap().goodwill;
    assert!(after_gw <= before_gw + KILL_ALLIED_VISITOR + 1e-3, "expected <= {}, got {after_gw}", before_gw + KILL_ALLIED_VISITOR);

    // Event spawn switch off -> caravan arrives with no pack animals.
    let mut camp2 = Camp::new(2, "Plain", [0, 64, 0]);
    camp2.factions.ensure(2, 0);
    camp2.rt.rules.mobs.insert(
        "minecraft:llama".into(),
        MobRule { behaviour: Some(Behaviour::Vanilla), spawn: BTreeMap::from([(Group::Event, false)]) },
    );
    let mut w2 = PackWorld::with_defaults();
    assert!(camp2.begin_caravan(&mut w2, 2000, Kind::Bulk, 0));
    assert!(camp2.trade.caravan.as_ref().unwrap().pack_animals.is_empty());
    assert!(w2.spawned.is_empty());
}

#[test]
fn pack_ui_uses_paper_window_and_respects_slot_limit() {
    let camp = Camp::new(1, "PackTown", [0, 64, 0]);
    let uuid = 0xDEAD_BEEF;
    let mut live = Live {
        pack: Some(PackLive {
            uuid,
            name: "Donkey".into(),
            slots: 2,
            stacks: vec![("minecraft:cobblestone".into(), 64)],
            inventory: vec![(3, "minecraft:oak_log".into(), 32)],
        }),
        ..Default::default()
    };
    let (view, targets) = ui_pack::view(&camp, uuid, 1, &live, 0).expect("pack view");
    let Body::Letter(paper) = &view.body else { panic!("pack page must use paper window") };
    let load = MobClick::PackLoad { uuid, slot: 3, item: "minecraft:oak_log".into() };
    let at = targets.rows.iter().position(|c| *c == Click::Mob(load.clone())).expect("load row");
    assert!(matches!(&paper.rows[at], Row::Goods { buttons, .. } if buttons[0].enabled));
    assert!(targets.offers(&Click::Mob(MobClick::PackUnload { uuid, slot: 0 })));
    assert_eq!(ui_pack::apply(&mut camp.clone(), Screen::Animal(uuid), &load), Some(Screen::Animal(uuid)));

    // A full pack disables loading.
    live.pack.as_mut().unwrap().stacks.push(("minecraft:dirt".into(), 16));
    let (full_view, _) = ui_pack::view(&camp, uuid, 1, &live, 0).expect("full view");
    let Body::Letter(full_paper) = &full_view.body else { panic!("paper") };
    assert!(matches!(full_paper.rows.last(), Some(Row::Goods { buttons, .. }) if !buttons[0].enabled));

    // Zero slots returns None.
    live.pack.as_mut().unwrap().slots = 0;
    assert!(ui_pack::view(&camp, uuid, 1, &live, 0).is_none());
    let _ = HashSet::<u64>::new();
}

/// A town with a donkey, 640 cobblestone in stock and a site 30 blocks away waiting for 128.
fn hauling_town() -> (Camp, PackWorld, u64, Pos, Pos) {
    let mut camp = Camp::new(1, "PackTown", [0, 64, 0]);
    camp.colony_id = 7;
    let stock = [0, 64, 0];
    let site = [30, 64, 0];
    camp.rt.stockpiles.push(stock);
    let mut w = PackWorld::with_defaults();
    let donkey = w.add_animal(&mut camp, 30, "minecraft:donkey", [3, 64, 0]);
    w.containers.insert(stock, (0..10).map(|k| TaggedStack { item: "minecraft:cobblestone".into(), count: 64, tag: format!("{k}") }).collect());
    (camp, w, donkey, stock, site)
}

fn delivery(item: &str, batch: u32, to: Pos) -> Job {
    Job {
        key: JobKey::Deliver { order: 1, item: item.into(), batch },
        at: to,
        urgent: false,
        detail: Detail::Deliver { item: item.into(), count: 64, to },
    }
}

#[test]
fn the_pack_animal_takes_over_the_deliveries_it_covers() {
    let (camp, w, donkey, _, site) = hauling_town();
    let mut board = vec![delivery("minecraft:cobblestone", 0, site), delivery("minecraft:cobblestone", 1, site), delivery("minecraft:oak_log", 0, site)];
    board[1].urgent = true;
    pack::plan(&camp, &w, &mut board);
    let left: Vec<&JobKey> = board.iter().map(|j| &j.key).collect();
    assert_eq!(left, [&JobKey::Deliver { order: 1, item: "minecraft:oak_log".into(), batch: 0 }, &JobKey::PackHaul { animal: donkey }]);
    assert!(board[1].urgent, "an urgent delivery stays urgent on the animal");
}

#[test]
fn a_resting_pack_animal_leaves_the_delivery_to_haulers() {
    let (mut camp, w, donkey, _, site) = hauling_town();
    camp.rt.backoff.insert(JobKey::PackHaul { animal: donkey }, (100, Reason::NoPath));
    let mut board = vec![delivery("minecraft:cobblestone", 0, site)];
    pack::plan(&camp, &w, &mut board);
    assert_eq!(board, [delivery("minecraft:cobblestone", 0, site)]);
}

#[test]
fn a_pack_haul_ranks_as_the_delivery_of_the_order_it_serves() {
    let (mut camp, _, donkey, stock, site) = hauling_town();
    let id = camp.add_order(crate::core::blueprint::Blueprint::named("farm_hut").unwrap(), [40, 64, 0], 0, Some(site)).unwrap();
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().priority = 7;
    let job = |to: Pos| Job {
        key: JobKey::PackHaul { animal: donkey },
        at: stock,
        urgent: false,
        detail: Detail::PackHaul { animal: donkey, from: stock, to, item: "minecraft:cobblestone".into(), count: 128 },
    };
    assert_eq!(camp.job_rank(&job(site)), 7);
    assert_eq!(camp.job_rank(&job([99, 64, 0])), 0);
}

#[test]
fn a_running_pack_haul_counts_as_coming_and_is_reported() {
    let (mut camp, w, donkey, stock, site) = hauling_town();
    camp.enlist(55, "Ada", 0);
    let job = Job {
        key: JobKey::PackHaul { animal: donkey },
        at: stock,
        urgent: false,
        detail: Detail::PackHaul { animal: donkey, from: stock, to: site, item: "minecraft:cobblestone".into(), count: 128 },
    };
    camp.rt.board = vec![job.clone()];
    let open = pack::report(&camp, &w);
    assert_eq!(open, [format!("Pack job {donkey} open: 128 minecraft:cobblestone from 0 64 0 to 30 64 0")]);

    let mut stages: Vec<Stage> = Vec::new();
    let mut reserved = Vec::new();
    pack::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    camp.colonists[0].task = Some(crate::core::camp::Task::new(crate::core::camp::TaskKind::Job(job.key.clone()), stages, reserved, 0));
    assert_eq!(pack::bound_for(&camp, site, "minecraft:cobblestone"), 128);
    assert_eq!(pack::bound_for(&camp, site, "minecraft:oak_log"), 0);
    assert_eq!(pack::bound_for(&camp, stock, "minecraft:cobblestone"), 0);
    let under_way = pack::report(&camp, &w);
    assert_eq!(under_way, [format!("Pack job {donkey} by Ada: leading, animal at 3 64 0, 128 minecraft:cobblestone to 30 64 0")]);
}

#[test]
fn a_pack_load_is_done_at_the_source_not_beside_the_animal() {
    // Runs the load stage for 40 ticks (the work counts calls) with the colonist held on one spot: (loaded, where the stage stands).
    let run = |pos: [f64; 3]| {
        let (mut camp, mut w, donkey, _, site) = hauling_town();
        camp.enlist(55, "Ada", 0);
        camp.rt.tamed_animals.push(w.creatures[0].clone());
        w.containers.insert(site, vec![TaggedStack { item: "minecraft:oak_log".into(), count: 64, tag: String::new() }]);
        let load = Action::PackLoad { target: donkey, from: site, item: "minecraft:oak_log".into(), count: 64 };
        let key = crate::core::camp::TaskKind::Job(JobKey::PackHaul { animal: donkey });
        camp.colonists[0].task = Some(crate::core::camp::Task::new(key, vec![Stage::timed(site, load, 20)], Vec::new(), 0));
        for now in 1..=40 {
            camp.run_stage(0, &mut w, pos, now);
        }
        (!w.packs.is_empty(), camp.colonists[0].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at), site)
    };
    let (loaded, _, _) = run([30.5, 64.0, 0.5]);
    assert!(loaded, "not loaded at the source");
    let (loaded, at, site) = run([3.5, 64.0, 0.5]);
    assert!(!loaded, "loaded beside the donkey, 27 blocks from the source");
    assert_eq!(at, Some(site));
}

#[test]
fn an_empty_pack_load_fails_the_haul() {
    let (mut camp, mut w, donkey, stock, _) = hauling_town();
    camp.enlist(55, "Ada", 0);
    let load = Action::PackLoad { target: donkey, from: stock, item: "minecraft:oak_log".into(), count: 64 };
    assert!(pack::act(&mut camp, 0, &mut w, &load, 100).is_err());
    let load = Action::PackLoad { target: donkey, from: stock, item: "minecraft:cobblestone".into(), count: 64 };
    assert_eq!(pack::act(&mut camp, 0, &mut w, &load, 100), Ok(true));
}

#[test]
fn a_monster_gives_its_pack_and_hauled_stack_back_once() {
    let (mut key, mut hauling, mut hand) = (7, true, Some("iron"));
    assert_eq!(owed_before_peaceful(&mut key, &mut hauling, &mut hand), (7, Some("iron")));
    assert_eq!(owed_before_peaceful(&mut key, &mut hauling, &mut hand), (0, None));
}

#[test]
fn a_monster_keeps_what_it_holds_for_itself() {
    let (mut key, mut hauling, mut hand) = (0, false, Some("bow"));
    assert_eq!(owed_before_peaceful(&mut key, &mut hauling, &mut hand), (0, None));
    assert_eq!(hand, Some("bow"));
}
