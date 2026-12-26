//! RAIDS R3: raider movement on a small world of its own.

use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::camp::BuildOrder;
use crate::core::construction::Kind;
use crate::core::raid_run::{self, Ending};
use crate::core::raids::Member;
use crate::core::{ColonistId, Counts, Face, Reason, Work};
use std::collections::{HashMap, HashSet};

const STONE: &str = "minecraft:stone";
const DOOR: &str = "minecraft:oak_door";
const HOME: Pos = [0, 64, 0];

/// Dirt below y 64, air above, plus what a test puts there.
#[derive(Default)]
struct Ground {
    time: u64,
    difficulty: u8,
    blocks: HashMap<Pos, (String, Vec<(String, String)>)>,
    containers: HashSet<Pos>,
    generators: HashSet<Pos>,
    colonists: HashMap<ColonistId, Vec3>,
    raiders: HashMap<u128, Vec3>,
    foe: HashMap<u128, Vec3>,
    walks: Vec<(u64, u128, Pos, f64, bool)>,
    /// (tick, block, its items fell)
    broken: Vec<(u64, Pos, bool)>,
    hurt: Vec<(u64, u128, f32)>,
    /// (tick, block id) of every raid placement.
    set: Vec<(u64, String)>,
    filth: HashMap<Pos, (crate::core::filth::Kind, u8)>,
    offhand: HashMap<u128, Option<String>>,
    /// Another settlement's blocks.
    foreign: HashSet<Pos>,
}

impl Ground {
    fn set_block(&mut self, p: Pos, id: &str, props: &[(&str, &str)]) {
        self.blocks.insert(p, (id.to_owned(), props.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect()));
    }

    fn id(&self, p: Pos) -> String {
        match self.blocks.get(&p) {
            Some((id, _)) => id.clone(),
            None if p[1] < 64 => "minecraft:dirt".to_owned(),
            None => "minecraft:air".to_owned(),
        }
    }

    fn door(&mut self, p: Pos) {
        self.set_block(p, DOOR, &[("half", "lower"), ("open", "false")]);
        self.set_block([p[0], p[1] + 1, p[2]], DOOR, &[("half", "upper"), ("open", "false")]);
    }

    /// A wall across the way at `x`, `height` high.
    fn wall(&mut self, x: i32, height: i32) {
        for z in -8..=8 {
            for y in 64..64 + height {
                self.set_block([x, y, z], STONE, &[]);
            }
        }
    }
}

impl World for Ground {
    fn time(&self) -> u64 {
        self.time
    }
    fn raid_generators(&self, heart: Pos, radius: i32) -> Vec<Pos> {
        let home = crate::core::claims::chunk(heart);
        self.generators.iter().copied().filter(|&p| {
            let at = crate::core::claims::chunk(p);
            (at[0] - home[0]).abs() <= radius && (at[1] - home[1]).abs() <= radius && self.id(p) == "foundry_settlements:steam_turbine_lv"
        }).collect()
    }
    fn is_night(&self) -> bool {
        true
    }
    fn difficulty_id(&self) -> u8 {
        self.difficulty
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.colonists.get(&c).copied()
    }
    fn walk_to(&mut self, _c: ColonistId, _t: Pos, _s: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if let Some((kind, _)) = self.filth.get(&p) {
            return BlockView::Block { id: kind.id().to_owned(), mature: false };
        }
        match self.id(p).as_str() {
            "minecraft:air" | "minecraft:water" => BlockView::Air,
            id => BlockView::Block { id: id.to_owned(), mature: false },
        }
    }
    fn sturdy_top(&self, p: Pos) -> bool {
        !matches!(self.id(p).as_str(), "minecraft:air" | "minecraft:water") && !self.filth.contains_key(&p)
    }
    fn filth_at(&self, p: Pos) -> Option<(crate::core::filth::Kind, u8)> {
        self.filth.get(&p).copied()
    }
    fn set_filth(&mut self, p: Pos, filth: Option<(crate::core::filth::Kind, u8)>) -> Result<(), Reason> {
        match filth {
            Some(f) => {
                self.filth.insert(p, f);
            }
            None => {
                self.filth.remove(&p);
            }
        }
        Ok(())
    }
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        self.blocks.get(&p)?.1.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        Some((self.id(p), self.blocks.get(&p).map(|b| b.1.clone()).unwrap_or_default()))
    }
    fn restore_block(&mut self, p: Pos, block: &str, props: &[(String, String)]) -> bool {
        self.set.push((self.time, block.to_owned()));
        self.blocks.insert(p, (block.to_owned(), props.to_vec()));
        true
    }
    fn hardness(&self, p: Pos) -> Option<f32> {
        Some(match self.id(p).as_str() {
            "minecraft:bedrock" | "minecraft:barrier" => -1.0,
            DOOR => 3.0,
            "minecraft:obsidian" => 50.0,
            _ => 1.5,
        })
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool {
        self.foreign.contains(&p)
    }
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
        self.raiders.get(&uuid).copied()
    }
    fn raider_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        self.walks.push((self.time, uuid, target, speed, false));
    }
    fn raider_stroll(&mut self, uuid: u128, target: Pos, speed: f64) {
        self.walks.push((self.time, uuid, target, speed, true));
    }
    fn raider_foe(&self, uuid: u128) -> Option<Vec3> {
        self.foe.get(&uuid).copied()
    }
    fn raider_offhand(&mut self, uuid: u128, item: Option<&str>) {
        self.offhand.insert(uuid, item.map(str::to_owned));
    }
    fn raider_hurt(&mut self, uuid: u128, amount: f32) {
        self.hurt.push((self.time, uuid, amount));
    }
    fn raider_break(&mut self, p: Pos, drop: bool) -> bool {
        self.broken.push((self.time, p, drop));
        self.blocks.insert(p, ("minecraft:air".to_owned(), Vec::new()));
        true
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.contains(&p).then(Counts::new)
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Err(Reason::NoFood)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

/// A camp at [`HOME`] under a raid of `n` barbarians standing at `at`, marching.
fn raid(n: u128, at: Vec3) -> (Camp, Ground) {
    let mut camp = Camp::new(7, "Test", HOME);
    let mut w = Ground { difficulty: 2, ..Ground::default() };
    let members: Vec<Member> = (1..=n).map(|i| Member { uuid: i * u128::from(THINK), kind: "foundry_settlements:barbarian".into(), elite: false, turned_record: None }).collect();
    for m in &members {
        w.raiders.insert(m.uuid, at);
    }
    let spawn = [at[0].floor() as i32, at[1] as i32, at[2].floor() as i32];
    let point = Point { spawn, members, ..Point::default() };
    camp.raids.active = Some(Active { phase: Phase::Raiding, amount: n as u32, initial: n as u32, level: 100, diff_mod: 1.0, points: vec![point], ..Active::default() });
    (camp, w)
}

fn run(camp: &mut Camp, w: &mut Ground, ticks: u64) {
    for _ in 0..ticks {
        tick(camp, w);
        w.time += 1;
    }
}

fn point(camp: &Camp) -> &Point {
    &camp.raids.active.as_ref().unwrap().points[0]
}

/// A finished building at [`HOME`] made of these blocks, standing in the world.
fn building(camp: &mut Camp, w: &mut Ground, blocks: &[(Pos, &str)]) {
    let parts = blocks.iter().map(|&(at, block)| Part { at: [at[0] - HOME[0], at[1] - HOME[1], at[2] - HOME[2]], block: block.into(), item: block.into(), facing: Some(0), props: Vec::new() }).collect();
    for &(at, block) in blocks {
        if block == DOOR {
            w.door(at);
        } else {
            w.set_block(at, block, &[]);
        }
    }
    camp.orders.push(BuildOrder {
        id: 1,
        blueprint: Blueprint { name: "test".into(), parts, style: None, graves: Vec::new(), volume: None },
        origin: HOME,
        rot: 0,
        staging: None,
        urgent: false,
        done: true,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind: Kind::Build,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    });
}

/// A hired guard standing at `at`.
fn guard(camp: &mut Camp, w: &mut Ground, at: Vec3) -> ColonistId {
    let id = camp.recruit(900, "Guard", 0).unwrap();
    camp.colonists.last_mut().unwrap().hired = Some(Work::Guard);
    w.colonists.insert(id, at);
    id
}

fn alerted(camp: &Camp, id: ColonistId) -> Option<Pos> {
    camp.rt.defence.alerts.get(&id).map(|a| a.0)
}

#[test]
fn a_new_target_building_calls_the_guards_near_the_old_one() {
    let (mut camp, mut w) = raid(1, [60.5, 64.0, 0.5]);
    let id = guard(&mut camp, &mut w, [30.0, 64.0, 30.0]);
    camp.rt.raid_move.shared = Some(([40, 64, 40], 6));
    run(&mut camp, &mut w, 1);
    assert_eq!(alerted(&camp, id), Some(HOME));
}

#[test]
fn stuck_levels_in_order() {
    use Action::*;
    let actions: Vec<Action> = (0..=9).map(|level| stuck_action(level, 0.9, 0.0)).collect();
    assert_eq!(actions, [Repath, Sideways, Wait, Ladders, Ladders, Ladders, Break, Break, Break, Desperate]);
    assert_eq!(stuck_action(4, 0.9, 0.9), Bridge);
    assert_eq!(stuck_action(7, 0.1, 0.0), Sideways, "one time in five a later level goes round");
    assert_eq!(stuck_action(9, 0.1, 0.0), Desperate);
    assert_eq!((next_level(0, false), next_level(4, false), next_level(4, true), next_level(0, true), next_level(9, false)), (1, 5, 3, 0, 0));

    let (mut camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    w.wall(39, 6);
    run(&mut camp, &mut w, 6000);
    let placed = w.set.first().expect("ladders or leaves").0;
    let broke = w.broken.first().expect("breaks the wall").0;
    let hurt = w.hurt.first().expect("hurts itself last");
    assert!(placed < broke && broke < hurt.0, "placed {placed}, broke {broke}, hurt {}", hurt.0);
    assert!(placed >= 3 * STUCK_EVERY, "levels 0 to 2 touch no block");
    let max = crate::core::raiders::stats("foundry_settlements:barbarian", 100, 1.0, false).unwrap().health as f32;
    assert_eq!(hurt.2, 0.4 * max);
}

#[test]
fn a_fighting_raider_is_not_stuck() {
    let (mut camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    w.foe.insert(u128::from(THINK), [38.5, 64.0, 0.5]);
    run(&mut camp, &mut w, 3000);
    assert!(w.set.is_empty() && w.broken.is_empty() && w.hurt.is_empty());
    w.wall(39, 4);
    run(&mut camp, &mut w, 3000);
    assert!(!w.set.is_empty() || !w.broken.is_empty(), "the same foe behind a wall is not within reach");
}

#[test]
fn never_breaks_protected() {
    let (mut camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    let cells = [
        "foundry_settlements:town_hall",
        "foundry_settlements:hut_miner",
        "foundry_settlements:named_grave",
        "minecraft:chest",
        "minecraft:red_bed",
        "minecraft:bedrock",
        "minecraft:barrier",
        "minecraft:campfire",
    ];
    for (i, id) in cells.iter().enumerate() {
        w.set_block([i as i32, 64, 0], id, &[]);
    }
    w.containers.insert([3, 64, 0]);
    let mut active = camp.raids.active.take().unwrap();
    active.points[0].restore.push(Replaced { pos: [7, 64, 0], block: "minecraft:air".into(), props: Vec::new(), placed: "minecraft:campfire".into() });
    for (i, id) in cells.iter().enumerate() {
        assert!(!breakable(&camp, &w, &active, [i as i32, 64, 0]), "{id}");
    }
    w.set_block([20, 64, 0], "minecraft:oak_planks", &[]);
    w.door([21, 64, 0]);
    assert!(breakable(&camp, &w, &active, [20, 64, 0]));
    assert!(breakable(&camp, &w, &active, [21, 64, 0]));
    assert!(!breakable(&camp, &w, &active, [22, 64, 0]), "air");
    camp.rt.raid_settings.break_doors = false;
    assert!(!breakable(&camp, &w, &active, [21, 64, 0]));
}

#[test]
fn breaking_off_leaves_the_world_alone() {
    let (mut camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    camp.rt.raid_settings.break_blocks = false;
    w.wall(39, 6);
    run(&mut camp, &mut w, 6000);
    assert!(w.broken.is_empty());
    assert!(!w.hurt.is_empty(), "the last level still hurts the raider");
}

#[test]
fn what_raiders_break_is_recorded_for_repair() {
    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    let wall: Vec<(Pos, &str)> = (-4..=4).flat_map(|z| (64..70).map(move |y| ([7, y, z], STONE))).collect();
    building(&mut camp, &mut w, &wall);
    run(&mut camp, &mut w, 6000);
    let (_, at, drop) = *w.broken.first().expect("breaks in");
    assert!(drop);
    let ghost = camp.damage.get(at).expect("a ghost where it broke");
    assert_eq!((ghost.cause, ghost.block.as_str()), (Cause::Raider, STONE));
}

#[test]
fn door_break_chance() {
    assert_eq!(door_chance(3.0, 0), 4);
    assert_eq!(door_chance(3.0, 1), 2);
    assert_eq!(door_chance(3.0, 10), 1);
    assert_eq!(door_chance(0.0, 0), 1);

    let doorway = |difficulty: u8, doors: bool| {
        let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
        w.difficulty = difficulty;
        camp.rt.raid_settings.break_doors = doors;
        camp.rt.raid_settings.break_blocks = false;
        building(&mut camp, &mut w, &[([7, 64, 0], DOOR)]);
        (camp, w)
    };
    let (mut camp, mut w) = doorway(2, true);
    let id = guard(&mut camp, &mut w, [0.0, 64.0, 0.0]);
    run(&mut camp, &mut w, u64::from(DOOR_TICKS));
    assert!(w.broken.is_empty(), "one tick in two at most");
    assert_eq!(alerted(&camp, id), Some([4, 64, 0]), "guards are wanted three blocks inside");
    run(&mut camp, &mut w, 4 * u64::from(DOOR_TICKS));
    assert_eq!(w.broken.iter().map(|b| (b.1, b.2)).collect::<Vec<_>>(), [([7, 64, 0], false)]);
    assert!(camp.damage.contains([7, 64, 0]) && camp.damage.contains([7, 65, 0]), "both halves wait for repair");

    for (difficulty, doors) in [(1, true), (2, false)] {
        let (mut camp, mut w) = doorway(difficulty, doors);
        run(&mut camp, &mut w, 6 * u64::from(DOOR_TICKS));
        assert!(w.broken.is_empty(), "difficulty {difficulty}, doors {doors}");
    }
}

#[test]
fn placed_ladders_restored() {
    let (mut camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    w.wall(39, 6);
    let mut active = camp.raids.active.take().unwrap();
    ladders(&camp, &mut w, &mut active.points[0].restore, [40, 64, 0], [-1, 0]);
    w.set_block([40, 63, 1], "minecraft:water", &[("level", "0")]);
    bridge(&camp, &mut w, &mut active.points[0].restore, [40, 64, 1], [1, 0]);
    w.set_block([41, 63, 5], "minecraft:water", &[("level", "0")]);
    bridge(&camp, &mut w, &mut active.points[0].restore, [40, 64, 5], [1, 0]);
    camp.raids.active = Some(active);
    for y in 64..=66 {
        assert_eq!(w.id([40, y, 0]), LADDER);
        assert_eq!(w.property([40, y, 0], "facing").as_deref(), Some("east"), "the wall is west");
    }
    assert_eq!(w.id([41, 63, 5]), LEAVES);
    assert_eq!(w.property([41, 63, 5], "persistent").as_deref(), Some("true"));
    assert!(point(&camp).restore.iter().all(|r| r.placed == LADDER || r.placed == LEAVES));
    assert_eq!(point(&camp).restore.len(), 4, "ground under the steps needs no leaves");

    w.set_block([40, 65, 0], STONE, &[]);
    raid_run::end(&mut camp, &mut w, Ending::Defeated);
    assert_eq!((w.id([40, 64, 0]), w.id([40, 66, 0])), ("minecraft:air".to_owned(), "minecraft:air".to_owned()));
    assert_eq!(w.id([40, 65, 0]), STONE, "what somebody built there stays");
    assert_eq!(w.id([41, 63, 5]), "minecraft:water");
    assert!(camp.raids.restore.is_empty());
}

#[test]
fn no_raid_block_goes_into_a_ghost() {
    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    building(&mut camp, &mut w, &[([8, 64, 0], STONE)]);
    assert!(camp.damage(&w, [8, 64, 0], Cause::Raider));
    w.blocks.remove(&[8, 64, 0]);
    w.wall(7, 3);
    let mut active = camp.raids.active.take().unwrap();
    ladders(&camp, &mut w, &mut active.points[0].restore, [8, 64, 0], [-1, 0]);
    assert_eq!(w.id([8, 64, 0]), "minecraft:air", "left for the builders");
    assert_eq!(w.id([8, 65, 0]), LADDER);
}

#[test]
fn path_budget_per_tick() {
    let (mut camp, mut w) = raid(24, [60.5, 64.0, 0.5]);
    run(&mut camp, &mut w, 6 * THINK);
    let mut per_tick: HashMap<u64, u32> = HashMap::new();
    for walk in &w.walks {
        *per_tick.entry(walk.0).or_default() += 1;
    }
    assert!(per_tick.values().all(|&n| n <= PATHS_PER_TICK), "{per_tick:?}");
    let sent: HashSet<u128> = w.walks.iter().map(|w| w.1).collect();
    assert_eq!(sent.len(), 24, "the rest are served at their next turns");
}

#[test]
fn preparing_raiders_stroll_by_their_camp_fire() {
    let (mut camp, mut w) = raid(3, [60.5, 64.0, 0.5]);
    let active = camp.raids.active.as_mut().unwrap();
    active.phase = Phase::Preparing;
    active.points[0].campfires = vec![[64, 64, 2]];
    run(&mut camp, &mut w, 1000);
    assert!(!w.walks.is_empty());
    for &(_, _, to, speed, camping) in &w.walks {
        assert!(camping && speed == STROLL);
        assert!((to[0] - 64).abs() <= CAMP_ROAM + 2 && (to[2] - 2).abs() <= CAMP_ROAM + 2, "{to:?}");
    }
    assert!(w.set.is_empty() && w.broken.is_empty(), "no stuck ladder at the camp");
}

#[test]
fn the_march_follows_waypoints_then_walks_into_the_building() {
    let (mut camp, mut w) = raid(1, [100.5, 64.0, 0.5]);
    let id = u128::from(THINK);
    run(&mut camp, &mut w, 1);
    assert_eq!(point(&camp).waypoints, [[80, 64, 0], [60, 64, 0], [40, 64, 0], [20, 64, 0]]);
    assert_eq!(w.walks.last().map(|w| (w.2, w.3)), Some(([80, 64, 0], SLOW)), "slow near the first waypoint");
    w.raiders.insert(id, [20.5, 64.0, 0.5]);
    run(&mut camp, &mut w, THINK);
    assert_eq!(w.walks.last().map(|w| (w.2, w.3)), Some((HOME, SLOW)), "the last leg");
    w.raiders.insert(id, [2.5, 64.0, 0.5]);
    run(&mut camp, &mut w, 2 * THINK);
    let to = w.walks.last().unwrap().2;
    assert!((to[0] - HOME[0]).abs() <= INSIDE_ROAM + 2 && (to[2] - HOME[2]).abs() <= INSIDE_ROAM + 2, "{to:?}");
    assert_eq!(camp.rt.raid_move.shared.map(|s| s.0), Some(HOME));
}

#[test]
fn far_from_the_first_waypoint_raiders_hurry() {
    let (mut camp, mut w) = raid(1, [200.5, 64.0, 0.5]);
    run(&mut camp, &mut w, 1);
    w.raiders.insert(u128::from(THINK), [100.5, 64.0, 0.5]);
    run(&mut camp, &mut w, THINK);
    assert_eq!(w.walks.last().map(|w| w.3), Some(FAST));
}

#[test]
fn a_held_raider_and_an_ended_raid_are_left_alone() {
    let (mut camp, mut w) = raid(1, [60.5, 64.0, 0.5]);
    hold(&mut camp, u128::from(THINK), true);
    run(&mut camp, &mut w, 100);
    assert!(w.walks.is_empty());
    hold(&mut camp, u128::from(THINK), false);
    run(&mut camp, &mut w, 100);
    assert!(!w.walks.is_empty());
    camp.raids.active = None;
    run(&mut camp, &mut w, 1);
    assert!(camp.rt.raid_move.shared.is_none());
}

#[test]
fn out_of_action_raiders_are_not_moved() {
    let (mut camp, mut w) = raid(2, [60.5, 64.0, 0.5]);
    let downed = u128::from(THINK);
    let fleeing = 2 * u128::from(THINK);
    camp.raid_ai.fates.downed.push(raid_fate::Down { uuid: downed, kind: "foundry_settlements:barbarian".into(), faction: None, since: 0, turned_record: None, stunned: None });
    camp.raid_ai.register(0, 0, vec![raid_fate::handle(fleeing)], 0, 1);
    camp.raid_ai.groups[0].fleeing = true;
    assert!(raid_fate::out_of_action(&camp, downed) && raid_fate::out_of_action(&camp, fleeing));
    run(&mut camp, &mut w, 100);
    assert!(w.walks.is_empty());
    camp.raid_ai.fates.downed.clear();
    camp.raid_ai.groups[0].fleeing = false;
    run(&mut camp, &mut w, 100);
    let moved: HashSet<u128> = w.walks.iter().map(|walk| walk.1).collect();
    assert!(moved.contains(&downed) && moved.contains(&fleeing));
}

#[test]
fn door_and_block_breaks_leave_rubble_3() {
    use crate::core::filth::Kind as Filth;

    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    w.difficulty = 2;
    camp.rt.raid_settings.break_doors = true;
    camp.rt.raid_settings.break_blocks = false;
    building(&mut camp, &mut w, &[([7, 64, 0], DOOR)]);
    run(&mut camp, &mut w, 5 * u64::from(DOOR_TICKS));
    assert_eq!(w.filth_at([7, 64, 0]), Some((Filth::Rubble, BREAK_RUBBLE)));

    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    w.set_block([7, 64, 0], STONE, &[]);
    let active = camp.raids.active.clone().unwrap();
    assert!(smash(&mut camp, &mut w, &active, [7, 64, 0]));
    assert_eq!(w.filth_at([7, 64, 0]), Some((Filth::Rubble, BREAK_RUBBLE)));
}

// ---------------------------------------------------------------- REPAIR-RP6

#[test]
fn rp6_broken_door_records_both_halves_with_raider_cause() {
    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    w.difficulty = 2;
    camp.rt.raid_settings.break_doors = true;
    camp.rt.raid_settings.break_blocks = false;
    camp.rt.damage.settings.auto = false;
    building(&mut camp, &mut w, &[([7, 64, 0], DOOR)]);
    run(&mut camp, &mut w, 5 * u64::from(DOOR_TICKS));
    camp.damage_tick(&w, w.time);
    for pos in [[7, 64, 0], [7, 65, 0]] {
        let g = camp.damage.get(pos).expect("door half ghost");
        assert_eq!((g.cause, g.block.as_str()), (Cause::Raider, DOOR), "{pos:?}");
    }
    let ordered = camp.repair_now();
    assert_eq!(ordered.orders, 1);
    assert_eq!(camp.ghost_order(HOME).unwrap().blueprint.parts.len(), 1, "one part re-hangs both halves");
}

#[test]
fn rp6_hut_blocks_and_beds_are_never_broken_or_ghosted_by_raiders() {
    let (mut camp, mut w) = raid(1, [8.5, 64.0, 0.5]);
    let mut cells: Vec<(Pos, &str)> = Vec::new();
    for z in -4..=4 {
        for y in 64..70 {
            let block = if z == 0 && y == 64 { "foundry_settlements:builder_hut" } else if z == 1 && y == 64 { "minecraft:red_bed" } else { "minecraft:bedrock" };
            cells.push(([7, y, z], block));
        }
    }
    building(&mut camp, &mut w, &cells);
    run(&mut camp, &mut w, 6000);
    assert!(w.broken.is_empty(), "raiders never break hut blocks, beds or bedrock");
    assert!(camp.damage.ghosts().is_empty(), "no ghosts from unbroken hut blocks or beds");
}

#[test]
fn generator_groups_are_selected_with_a_hall_and_attack_their_goal() {
    let (mut camp, mut w) = raid(12, [3.5, 64.0, 2.5]);
    camp.hall = Some(HOME);
    let generator = [2, 64, 2];
    w.set_block(generator, "foundry_settlements:steam_turbine_lv", &[]);
    w.generators.insert(generator);
    run(&mut camp, &mut w, 1);
    assert!(w.broken.iter().any(|broken| broken.1 == generator));
    assert!(camp.rt.raid_move.movers.values().any(|m| m.goal == Some(HOME)));
    run(&mut camp, &mut w, THINK);
    assert!(camp.rt.raid_move.movers.values().all(|m| m.goal != Some(generator)));
}

#[test]
fn only_live_claimed_generators_bypass_mod_block_protection() {
    let (camp, mut w) = raid(1, [40.5, 64.0, 0.5]);
    let generator = [2, 64, 0];
    let other = [3, 64, 0];
    let outside = [10000, 64, 0];
    w.set_block(generator, "foundry_settlements:steam_turbine_lv", &[]);
    w.set_block(other, "foundry_settlements:hut_miner", &[]);
    w.set_block(outside, "foundry_settlements:steam_turbine_lv", &[]);
    w.generators.extend([generator, outside]);
    let mut active = camp.raids.active.clone().unwrap();
    assert!(breakable(&camp, &w, &active, generator));
    assert!(!breakable(&camp, &w, &active, other));
    assert!(!breakable(&camp, &w, &active, outside));
    w.containers.insert(generator);
    assert!(!breakable(&camp, &w, &active, generator));
    w.containers.clear();
    active.points[0].restore.push(Replaced { pos: generator, block: "minecraft:air".into(), props: Vec::new(), placed: "foundry_settlements:steam_turbine_lv".into() });
    assert!(!breakable(&camp, &w, &active, generator));
    active.points[0].restore.clear();
    w.set_block(generator, "foundry_settlements:hut_miner", &[]);
    assert!(!breakable(&camp, &w, &active, generator));
}

/// Sappers marching on the town hall at [`HOME`], a stone wall across their way.
fn sappers(n: u128) -> (Camp, Ground) {
    let (mut camp, mut w) = raid(n, [30.5, 64.0, 0.5]);
    camp.hall = Some(HOME);
    let raid = camp.raids.active.as_mut().unwrap();
    raid.tactic = Tactic::Sappers;
    raid.points[0].waypoints = vec![HOME];
    w.wall(25, 3);
    (camp, w)
}

/// Runs the raid with its raiders standing where they were last sent.
fn follow(camp: &mut Camp, w: &mut Ground, ticks: u64) {
    for _ in 0..ticks {
        run(camp, w, 1);
        for (_, uuid, at, _, _) in std::mem::take(&mut w.walks) {
            w.raiders.insert(uuid, [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5]);
        }
    }
}

#[test]
fn the_first_wall_in_the_way_is_the_front() {
    let (_, mut w) = sappers(1);
    let front = |w: &Ground, at| raid_sappers::front(w, at, HOME);
    let found = front(&w, [30.5, 64.0, 0.5]).unwrap();
    assert_eq!((found.stand, found.wall), ([26, 64, 0], vec![[25, 65, 0], [25, 64, 0]]));
    assert!(front(&w, [45.5, 64.0, 0.5]).is_none(), "too far ahead");
    // A single step is climbed, a fence is not, an open door is walked through.
    for z in -8..=8 {
        for y in 64..67 {
            w.blocks.remove(&[25, y, z]);
        }
        w.set_block([25, 64, z], STONE, &[]);
    }
    assert!(front(&w, [30.5, 64.0, 0.5]).is_none());
    w.set_block([25, 64, 0], "minecraft:oak_fence", &[]);
    assert_eq!(front(&w, [30.5, 64.0, 0.5]).unwrap().wall, [[25, 64, 0]]);
    w.set_block([25, 64, 0], DOOR, &[("half", "lower"), ("open", "true")]);
    w.set_block([25, 65, 0], DOOR, &[("half", "upper"), ("open", "true")]);
    assert!(front(&w, [30.5, 64.0, 0.5]).is_none());
}

#[test]
fn breachers_dig_through_the_wall_while_the_others_cover_them() {
    let (mut camp, mut w) = sappers(6);
    let digger = u128::from(THINK);
    run(&mut camp, &mut w, THINK);
    let to = |w: &Ground, id: u128| w.walks.iter().rev().find(|o| o.1 == id).map(|o| o.2);
    assert_eq!(to(&w, digger), Some([26, 64, 0]));
    w.raiders.insert(digger, [26.5, 64.0, 0.5]);
    run(&mut camp, &mut w, THINK);
    assert!(w.broken.is_empty(), "digging takes time");
    assert_eq!(w.offhand, HashMap::from([(digger, Some(raid_sappers::TOOL.to_owned()))]));
    for escort in 2..=6 {
        let at = to(&w, escort * u128::from(THINK)).expect("covers");
        assert!((at[0] - 26).abs() <= 6 && at[2].abs() <= 6, "{at:?}");
    }
    run(&mut camp, &mut w, 6 * THINK);
    let gone: Vec<Pos> = w.broken.iter().map(|b| b.1).collect();
    assert_eq!(gone, [[25, 65, 0], [25, 64, 0]]);
    assert_eq!(camp.raids.active.as_ref().unwrap().breached, 2);
    run(&mut camp, &mut w, THINK);
    assert_eq!(w.offhand.get(&digger), Some(&None), "the way is open: the pickaxe is put away");
}

#[test]
fn breaching_stops_at_the_server_limit() {
    let (mut camp, mut w) = sappers(6);
    w.wall(24, 3);
    w.wall(23, 3);
    camp.rt.raid_settings.breach_blocks = 3;
    follow(&mut camp, &mut w, 600);
    assert_eq!(camp.raids.active.as_ref().unwrap().breached, 3);
    let (mut camp, mut w) = sappers(6);
    camp.rt.raid_settings.break_blocks = false;
    follow(&mut camp, &mut w, 600);
    assert!(w.broken.is_empty() && camp.raids.active.as_ref().unwrap().breached == 0);
}

#[test]
fn breachers_dig_on_the_raided_land_only() {
    let wall: Pos = [25, 64, 0];
    let (camp, mut w) = sappers(1);
    let raid = camp.raids.active.clone().unwrap();
    assert!(raid_sappers::may_dig(&camp, &w, &raid, wall));
    w.foreign.insert(wall);
    assert!(!raid_sappers::may_dig(&camp, &w, &raid, wall) && !breakable(&camp, &w, &raid, wall), "a neighbour's");
    w.foreign.clear();
    w.containers.insert(wall);
    assert!(!raid_sappers::may_dig(&camp, &w, &raid, wall), "a chest");
    w.containers.clear();
    for id in ["minecraft:bedrock", "minecraft:obsidian", "minecraft:ender_chest"] {
        w.set_block(wall, id, &[]);
        assert!(!raid_sappers::may_dig(&camp, &w, &raid, wall), "{id}");
    }
    let far = [10_000, 64, 0];
    w.set_block(far, STONE, &[]);
    assert!(!raid_sappers::may_dig(&camp, &w, &raid, far), "wild land");
    // A neighbour's wall stays whole for the whole raid.
    let (mut camp, mut w) = sappers(6);
    w.foreign.extend((-8..=8).flat_map(|z| (64..67).map(move |y| [25, y, z])));
    follow(&mut camp, &mut w, 600);
    assert!(w.broken.is_empty());
}

#[test]
fn sappers_follow_their_detour_point_by_point() {
    let (mut camp, mut w) = raid(1, [60.5, 64.0, 0.5]);
    camp.hall = Some(HOME);
    let active = camp.raids.active.as_mut().unwrap();
    active.tactic = Tactic::Sappers;
    active.points[0].waypoints = vec![[60, 64, 40], [0, 64, 40], HOME];
    run(&mut camp, &mut w, THINK);
    let first = w.walks.last().unwrap().2;
    assert!(first[2] > 0, "away from the hall first: {first:?}");
}
