//! RAIDS R3: raider movement, after MineColonies' `RaiderWalkAI`, `PathingStuckHandler` and
//! `EntityAIBreakDoor` (GPL-3.0; see NOTICE): camp-fire strolls, the march by waypoints to building targets,
//! the stuck ladder (detours, ladders, leaf bridges, breaking) and door breaking.
//! What a raid places is on its point's restore list; what it breaks goes to REPAIR's damage book first.

use super::body::Rng;
use super::camp::Camp;
use super::construction::{Class, classify};
use super::damage::Cause;
use super::mobs::constructs;
use super::raid_tactics::Tactic;
use super::raids::{self, Active, Phase, Point, Replaced, Role};
use super::{BlockView, Pos, Vec3, World, blueprint, defence, raid_fate, raid_sappers, raiders};
use std::collections::{HashMap, HashSet};

/// Each raider thinks once in this many ticks, staggered by its id.
pub const THINK: u64 = 20;
pub const PATHS_PER_TICK: u32 = 4;
pub const STUCK_EVERY: u64 = 100;
pub(super) const STUCK_MOVE: f64 = 2.0;
/// Door progress that breaks it (vanilla).
pub const DOOR_TICKS: u32 = 240;
const WAYPOINT_STEP: f64 = 20.0;
const SHIP_STEP: f64 = 30.0;
const ARRIVE: f64 = 5.0;
const FAR: f64 = 50.0;
const FAST: f64 = 1.8;
const SLOW: f64 = 1.1;
const STROLL: f64 = 1.0;
const RETARGET: u64 = 4800;
const LINGER: u64 = 600;
const CAMP_ROAM: i32 = 10;
const INSIDE_ROAM: i32 = 5;
const MELEE_REACH: f64 = 3.5;
const BOW_REACH: f64 = 15.0;
/// The most blocks one spawn point's raiders place.
pub const PLACED_CAP: usize = 256;
pub const LADDER: &str = "minecraft:ladder";
pub const LEAVES: &str = "minecraft:oak_leaves";
pub const BREAK_RUBBLE: u8 = 3;

/// What one raider is doing; not saved, so a loaded raid starts its march again.
#[derive(Clone, Debug, Default)]
struct Mover {
    goal: Option<Pos>,
    generator_goal: bool,
    goal_until: u64,
    linger_until: Option<u64>,
    roam: Option<Pos>,
    roam_until: u64,
    /// The next waypoint of its point.
    leg: usize,
    /// A point part of the way on a long leg.
    step: Option<Pos>,
    sent: Option<(Pos, bool)>,
    /// The tick after its last path request; the longest waiting is served first.
    sent_at: u64,
    seen: Vec3,
    checked: Option<(u64, Vec3)>,
    best: f64,
    level: u8,
    turns: u8,
    detour: Option<Pos>,
    door: Option<Door>,
    /// What a breacher digs at, and when it is through.
    dig: Option<(Vec<Pos>, u64)>,
    /// It holds the breachers' pickaxe.
    tool: bool,
}

#[derive(Clone, Copy, Debug)]
struct Door {
    at: Pos,
    progress: u32,
}

#[derive(Clone, Debug, Default)]
pub struct MoveRt {
    movers: HashMap<u128, Mover>,
    /// The building the next raiders go for, and how many already do.
    shared: Option<(Pos, u32)>,
    held: HashSet<u128>,
    /// Where each point's breachers dig, and when they last did.
    fronts: HashMap<usize, (Pos, u64)>,
    /// The tick of the last path request and how many it saw.
    paths: (u64, u32),
}

/// Leaves a raider alone (downed or carried off) until it is released.
pub fn hold(camp: &mut Camp, uuid: u128, held: bool) {
    let rt = &mut camp.rt.raid_move;
    if held {
        rt.held.insert(uuid);
        rt.movers.remove(&uuid);
    } else {
        rt.held.remove(&uuid);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Repath,
    Sideways,
    Wait,
    Ladders,
    Bridge,
    Break,
    Desperate,
}

/// The stuck ladder (RAIDS 3.4); the two rolls are in `0..1`.
pub fn stuck_action(level: u8, sideways_roll: f32, ladder_roll: f32) -> Action {
    match level {
        0 => Action::Repath,
        1 => Action::Sideways,
        2..=8 if sideways_roll < 0.2 => Action::Sideways,
        2 => Action::Wait,
        3..=5 if ladder_roll < 0.5 => Action::Ladders,
        3..=5 => Action::Bridge,
        6..=8 => Action::Break,
        _ => Action::Desperate,
    }
}

/// One up each stuck check; one time in six it falls back two. Level 9 starts over.
pub fn next_level(level: u8, fall_back: bool) -> u8 {
    match level {
        9.. => 0,
        _ if fall_back => (level + 1).saturating_sub(2),
        _ => level + 1,
    }
}

/// MineColonies' door chance: progress advances one tick in this many.
pub fn door_chance(destroy_speed: f32, raiders_near: u32) -> u32 {
    let hardness = 1.0 + destroy_speed;
    ((hardness / (1.0 + raiders_near as f32 / 2.5)).floor() as u32).max(1)
}

fn cell(at: Vec3) -> Pos {
    [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn flat(a: Vec3, b: Pos) -> f64 {
    let b = centre(b);
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(super) fn offset(p: Pos, d: [i32; 2], steps: i32, up: i32) -> Pos {
    [p[0] + d[0] * steps, p[1] + up, p[2] + d[1] * steps]
}

/// The main horizontal direction from `from` to `to`.
pub(super) fn heading(from: Vec3, to: Vec3) -> [i32; 2] {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    if dx.abs() >= dz.abs() { [if dx < 0.0 { -1 } else { 1 }, 0] } else { [0, if dz < 0.0 { -1 } else { 1 }] }
}

pub(super) fn clockwise(d: [i32; 2]) -> [i32; 2] {
    [-d[1], d[0]]
}

fn facing_back(d: [i32; 2]) -> &'static str {
    match d {
        [1, 0] => "west",
        [-1, 0] => "east",
        [0, 1] => "north",
        _ => "south",
    }
}

fn pick(rng: &mut Rng, n: u64) -> u64 {
    rng.next_u64() % n.max(1)
}

/// A spot to stand within `radius` of `p`.
fn spot_near(w: &dyn World, p: Pos, radius: i32, rng: &mut Rng) -> Pos {
    let side = 2 * radius as u64 + 1;
    let near = [p[0] + pick(rng, side) as i32 - radius, p[1], p[2] + pick(rng, side) as i32 - radius];
    raids::floor_near(w, near, 2, 4).unwrap_or(p)
}

/// Points every 20 blocks (30 for ships) on the straight line to the nearest building, on the ground.
fn waypoints(w: &dyn World, point: &Point, buildings: &[Pos]) -> Vec<Pos> {
    let from = centre(point.spawn);
    let Some(&to) = buildings.iter().min_by(|a, b| flat(from, **a).total_cmp(&flat(from, **b))) else { return Vec::new() };
    let step = if point.ship { SHIP_STEP } else { WAYPOINT_STEP };
    let length = flat(from, to);
    (1..)
        .map(|k| f64::from(k) * step / length)
        .take_while(|&t| t < 1.0)
        .filter_map(|t| {
            let along = |a: i32, b: i32| a + (f64::from(b - a) * t).round() as i32;
            let at = [along(point.spawn[0], to[0]), along(point.spawn[1], to[1]), along(point.spawn[2], to[2])];
            raids::floor_near(w, at, 2, 16)
        })
        .collect()
}

/// Whether nothing solid is between the eyes of two standing at `from` and `to`.
fn clear_line(w: &dyn World, from: Vec3, to: Vec3) -> bool {
    let eye = |p: Vec3| [p[0], p[1] + 1.5, p[2]];
    clear_ray(w, eye(from), eye(to))
}

/// Whether no solid block or door is between the points `a` and `b`.
pub(super) fn clear_ray(w: &dyn World, a: Vec3, b: Vec3) -> bool {
    let steps = (dist(a, b) * 2.0).ceil().max(1.0);
    (1..steps as u32).all(|i| {
        let t = f64::from(i) / steps;
        let p = cell([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
        !w.block(p).id().is_some_and(|id| id.ends_with("_door") || classify(id) == Class::Solid)
    })
}

/// Whether the raider is fighting where it stands.
fn engaged(w: &dyn World, kind: &str, at: Vec3, foe: Vec3) -> bool {
    let reach = match raids::member(kind) {
        Some((_, Role::Archer)) if constructs::is_construct(kind) => constructs::RANGE,
        Some((_, Role::Archer)) => BOW_REACH,
        _ => MELEE_REACH,
    };
    dist(at, foe) <= reach && clear_line(w, at, foe)
}

fn live_generators(camp: &Camp, w: &dyn World) -> Vec<Pos> {
    w.raid_generators(camp.hall.unwrap_or(camp.center), camp.claim_radius).into_iter()
        .filter(|&p| w.block(p).id().is_some_and(|id| super::power_machines::ALL_GENERATOR_IDS.contains(&id)))
        .collect()
}

/// Raiders never break a neighbour's land, huts, containers, beds, graves, bedrock, anything unbreakable, or the raid's own blocks.
pub fn breakable(camp: &Camp, w: &dyn World, raid: &Active, p: Pos) -> bool {
    !(spared(camp, w, p) || w.foreign_claim(p, camp.hall.unwrap_or(camp.center)) || raid.points.iter().any(|point| point.restore.iter().any(|r| r.pos == p) || super::raid_ships::is_ship_block(point, p)))
}

/// What no attack breaks: air, unloaded cells, huts, containers, beds, closed-off doors and unbreakables.
pub(super) fn spared(camp: &Camp, w: &dyn World, p: Pos) -> bool {
    let BlockView::Block { id, .. } = w.block(p) else { return true };
    let generator = super::power_machines::ALL_GENERATOR_IDS.contains(&id.as_str())
        && w.raid_generators(camp.hall.unwrap_or(camp.center), camp.claim_radius).contains(&p);
    id.starts_with("foundry_settlements:") && !generator
        || blueprint::acts_as(&id).ends_with("_bed")
        || matches!(id.as_str(), "minecraft:obsidian" | "minecraft:ender_chest" | "minecraft:bedrock" | "minecraft:water" | "minecraft:lava")
        || (id.ends_with("_door") && !camp.rt.raid_settings.break_doors)
        || w.container(p).is_some()
        || w.hardness(p).is_none_or(|h| h < 0.0)
}

pub(super) fn smash(camp: &mut Camp, w: &mut dyn World, raid: &Active, p: Pos) -> bool {
    if !breakable(camp, w, raid, p) {
        return false;
    }
    camp.damage(w, p, Cause::Raider);
    if !w.raider_break(p, true) {
        return false;
    }
    camp.add_filth(w, p, super::filth::Kind::Rubble, BREAK_RUBBLE);
    true
}

/// Puts a raid block where there is room, remembering what was there.
fn put(camp: &Camp, w: &mut dyn World, restore: &mut Vec<Replaced>, p: Pos, block: &str, props: &[(&str, &str)]) -> bool {
    if restore.len() >= PLACED_CAP || camp.damage.contains(p) || restore.iter().any(|r| r.pos == p) {
        return false;
    }
    let Some((was, was_props)) = w.full_state(p) else { return false };
    if !matches!(was.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:water") {
        return false;
    }
    let props: Vec<(String, String)> = props.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect();
    if !w.restore_block(p, block, &props) {
        return false;
    }
    restore.push(Replaced { pos: p, block: was, props: was_props, placed: block.to_owned() });
    true
}

/// Ladders at the feet, +1 and +2, against the wall ahead.
pub(super) fn ladders(camp: &Camp, w: &mut dyn World, restore: &mut Vec<Replaced>, at: Pos, d: [i32; 2]) {
    let wall = |w: &dyn World, p: Pos| w.block(p).id().is_some_and(|id| classify(id) == Class::Solid);
    let Some(column) = (0..=1).find(|&s| (0..=2).any(|h| wall(w, offset(at, d, s + 1, h)))) else { return };
    for h in 0..=2 {
        if wall(w, offset(at, d, column + 1, h)) {
            put(camp, w, restore, offset(at, d, column, h), LADDER, &[("facing", facing_back(d))]);
        }
    }
}

/// Leaves under the next three steps where there is no ground.
pub(super) fn bridge(camp: &Camp, w: &mut dyn World, restore: &mut Vec<Replaced>, at: Pos, d: [i32; 2]) {
    for s in 1..=3 {
        put(camp, w, restore, offset(at, d, s, -1), LEAVES, &[("persistent", "true")]);
    }
}

struct Raider {
    uuid: u128,
    kind: String,
    elite: bool,
    at: Vec3,
}

/// Sends a path request when the order is new or the raider stands still, within the tick's budget.
fn order(paths: &mut (u64, u32), mover: &mut Mover, w: &mut dyn World, who: &Raider, to: Pos, speed: f64, camping: bool) {
    let now = w.time();
    let still = dist(who.at, mover.seen) < 0.5 && flat(who.at, to) > 1.5;
    if mover.sent == Some((to, camping)) && !still {
        return;
    }
    if paths.0 != now {
        *paths = (now, 0);
    }
    if paths.1 >= PATHS_PER_TICK {
        return;
    }
    paths.1 += 1;
    mover.sent = Some((to, camping));
    mover.sent_at = now + 1;
    if camping {
        w.raider_stroll(who.uuid, to, speed);
    } else {
        w.raider_walk(who.uuid, to, speed);
    }
}

fn stroll(rt: &mut MoveRt, mover: &mut Mover, w: &mut dyn World, point: &Point, who: &Raider, rng: &mut Rng) {
    let now = w.time();
    if mover.roam.is_none() || now >= mover.roam_until {
        let fire = point.campfires.get((who.uuid % point.campfires.len().max(1) as u128) as usize).copied().unwrap_or(point.spawn);
        mover.roam = Some(spot_near(w, fire, CAMP_ROAM, rng));
        mover.roam_until = now + 100 + pick(rng, 100);
    }
    if let Some(to) = mover.roam {
        order(&mut rt.paths, mover, w, who, to, STROLL, true);
    }
}

/// The next building to go for: drawn afresh once `share` raiders have the current one.
pub fn ranked_targets(buildings: &[Pos], generators: &[Pos], hall: Option<Pos>) -> Vec<(u8, Pos)> {
    let mut targets = Vec::with_capacity(buildings.len() + generators.len() + usize::from(hall.is_some()));
    if let Some(hall) = hall { targets.push((0u8, hall)); }
    targets.extend(generators.iter().copied().map(|p| (1, p)));
    targets.extend(buildings.iter().copied().filter(|p| Some(*p) != hall).map(|p| (2, p)));
    targets.sort_unstable_by_key(|&(priority, pos)| (priority, pos));
    let mut seen = HashSet::new();
    targets.retain(|target| seen.insert(target.1));
    targets
}

fn draw_goal(rt: &mut MoveRt, buildings: &[Pos], generators: &[Pos], hall: Option<Pos>, share: u32, rng: &mut Rng) -> Option<Pos> {
    let targets = ranked_targets(buildings, generators, hall);
    if rt.shared.is_none_or(|(pos, users)| users >= share || !targets.iter().any(|target| target.1 == pos)) {
        let priority = if hall.is_some() && rt.shared.is_some_and(|(pos, _)| Some(pos) == hall) && targets.iter().any(|target| target.0 == 1) {
            1
        } else {
            targets.first()?.0
        };
        let eligible: Vec<Pos> = targets.into_iter().filter(|target| target.0 == priority).map(|target| target.1).collect();
        rt.shared = Some((*eligible.get(pick(rng, eligible.len() as u64) as usize)?, 0));
    }
    let (at, users) = rt.shared.as_mut()?;
    *users += 1;
    Some(*at)
}

/// Where the march takes the raider now, and how fast. `detours`: its waypoints may lead away from the goal.
fn march(mover: &mut Mover, w: &dyn World, point: &Point, who: &Raider, goal: Pos, generator: bool, detours: bool, rng: &mut Rng) -> Option<(Pos, f64)> {
    let now = w.time();
    if let Some(until) = mover.linger_until {
        if now >= until {
            mover.goal = None;
            return None;
        }
        let arrived = mover.roam.is_some_and(|r| flat(who.at, r) < 2.5);
        if arrived && rng.chance(0.25) {
            mover.goal = None;
            return None;
        }
        if mover.roam.is_none() || arrived {
            mover.roam = Some(spot_near(w, goal, INSIDE_ROAM, rng));
        }
        return mover.roam.map(|r| (r, SLOW));
    }
    if !generator && flat(who.at, goal) <= ARRIVE {
        mover.linger_until = Some(now + LINGER);
        mover.roam = None;
        mover.detour = None;
        return None;
    }
    let left = flat(who.at, goal);
    while point.waypoints.get(mover.leg).is_some_and(|&p| flat(who.at, p) <= ARRIVE || (!detours && flat(centre(p), goal) >= left)) {
        mover.leg += 1;
        mover.step = None;
    }
    let waypoint = point.waypoints.get(mover.leg).copied();
    let mut to = waypoint.unwrap_or(goal);
    if flat(who.at, to) > WAYPOINT_STEP + 4.0 {
        if mover.step.is_none_or(|s| flat(who.at, s) <= ARRIVE) {
            let t = WAYPOINT_STEP / flat(who.at, to);
            let here = cell(who.at);
            let along = |a: i32, b: i32| a + (f64::from(b - a) * t).round() as i32;
            let part = [along(here[0], to[0]), along(here[1], to[1]), along(here[2], to[2])];
            mover.step = Some(raids::floor_near(w, part, 2, 16).unwrap_or(part));
        }
        to = mover.step.unwrap_or(to);
    }
    let speed = match (waypoint, point.waypoints.first()) {
        (Some(_), Some(&first)) if flat(who.at, first) > FAR => FAST,
        _ => SLOW,
    };
    Some((mover.detour.unwrap_or(to), speed))
}

/// Both halves of the shut doors within `reach` blocks round `at`.
pub(super) fn shut_doors_near(w: &dyn World, at: Vec3, reach: i32) -> impl Iterator<Item = Pos> + '_ {
    let here = cell(at);
    (-reach..=reach)
        .flat_map(move |dx| (-reach..=reach).flat_map(move |dz| (-1..=2).map(move |dy| [here[0] + dx, here[1] + dy, here[2] + dz])))
        .filter(|&p| w.block(p).id().is_some_and(|id| id.ends_with("_door")) && w.property(p, "open").as_deref() != Some("true"))
}

/// The closed door beside the raider on its way, lower half.
pub(super) fn door_ahead(w: &dyn World, at: Vec3, to: Vec3) -> Option<Pos> {
    let here = cell(at);
    let mut best: Option<(f64, Pos)> = None;
    for dx in -1..=1 {
        for dz in -1..=1 {
            let p = [here[0] + dx, here[1], here[2] + dz];
            let door = w.block(p).id().is_some_and(|id| id.ends_with("_door"));
            if !door || w.property(p, "open").as_deref() == Some("true") {
                continue;
            }
            let c = centre(p);
            if (dx, dz) != (0, 0) && (c[0] - at[0]) * (to[0] - at[0]) + (c[2] - at[2]) * (to[2] - at[2]) <= 0.0 {
                continue;
            }
            let d = flat(at, p);
            let lower = if w.property(p, "half").as_deref() == Some("upper") { [p[0], p[1] - 1, p[2]] } else { p };
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, lower));
            }
        }
    }
    best.map(|b| b.1)
}

/// Starts or keeps the raider's work on a door; the first one at a door calls the guards three blocks past it.
fn watch_door(camp: &mut Camp, rt: &MoveRt, mover: &mut Mover, w: &dyn World, who: &Raider, to: Vec3) {
    let breaks = camp.rt.raid_settings.break_doors && w.difficulty_id() >= 2;
    let Some(at) = door_ahead(w, who.at, to).filter(|_| breaks) else {
        mover.door = None;
        return;
    };
    if mover.door.is_some_and(|d| d.at == at) {
        return;
    }
    mover.door = Some(Door { at, progress: 0 });
    if !rt.movers.values().any(|m| m.door.is_some_and(|d| d.at == at)) {
        defence::alert(camp, w, at, offset(at, heading(who.at, centre(at)), 3, 0), defence::DOOR_REACH);
    }
}

/// The stuck check: every [`STUCK_EVERY`] ticks of walking.
#[allow(clippy::too_many_arguments)]
fn unstick(camp: &mut Camp, w: &mut dyn World, raid: &mut Active, point: usize, mover: &mut Mover, who: &Raider, to: Pos, rng: &mut Rng) {
    let now = w.time();
    let Some((since, from)) = mover.checked else {
        mover.checked = Some((now, who.at));
        mover.best = f64::MAX;
        return;
    };
    if now < since + STUCK_EVERY {
        return;
    }
    mover.checked = Some((now, who.at));
    mover.detour = None;
    let foe = w.raider_foe(who.uuid);
    if mover.door.is_some() || foe.is_some_and(|f| engaged(w, &who.kind, who.at, f)) {
        mover.level = 0;
        return;
    }
    let aim = foe.unwrap_or_else(|| centre(to));
    let left = dist(who.at, aim);
    if left <= mover.best - STUCK_MOVE {
        if mover.best < f64::MAX {
            mover.level = 0;
        }
        mover.best = left;
    }
    if dist(who.at, from) >= STUCK_MOVE {
        return;
    }
    let (here, d) = (cell(who.at), heading(who.at, aim));
    let action = stuck_action(mover.level, rng.f32(), rng.f32());
    mover.level = next_level(mover.level, pick(rng, 6) == 0);
    let breaks = camp.rt.raid_settings.break_blocks;
    match action {
        Action::Repath => mover.sent = None,
        Action::Sideways => {
            mover.turns = (mover.turns + 1) % 4;
            let side = (0..mover.turns).fold(d, |d, _| clockwise(d));
            let far = offset(here, side, 20 + pick(rng, 20) as i32, 0);
            mover.detour = Some(raids::floor_near(w, far, 3, 8).unwrap_or(far));
        }
        Action::Wait => {}
        Action::Ladders => ladders(camp, w, &mut raid.points[point].restore, here, d),
        Action::Bridge => bridge(camp, w, &mut raid.points[point].restore, here, d),
        Action::Break if breaks => {
            let top = if aim[1] - who.at[1] >= 2.0 { 2 } else { 1 };
            for h in 0..=top {
                smash(camp, w, raid, offset(here, d, 1, h));
            }
        }
        Action::Break => {}
        Action::Desperate => {
            if let Some(stats) = raiders::stats(&who.kind, raid.level, raid.diff_mod, who.elite) {
                w.raider_hurt(who.uuid, 0.4 * stats.health as f32);
            }
            if breaks {
                for s in 1..=6 {
                    for h in 0..=1 {
                        smash(camp, w, raid, offset(here, d, s, h));
                    }
                }
            }
        }
    }
}

/// The waypoint to begin at: the first, but sappers who lost their place join their way where they stand.
fn first_leg(raid: &Active, point: usize, at: Vec3) -> usize {
    if raid.tactic != Tactic::Sappers {
        return 0;
    }
    let way = &raid.points[point].waypoints;
    (0..way.len()).min_by(|&a, &b| flat(at, way[a]).total_cmp(&flat(at, way[b]))).unwrap_or(0)
}

/// Where a sapper raider goes while its point digs: breachers to the wall in their way, the others to cover them.
/// `None` when nothing is to be dug, so it marches on.
#[allow(clippy::too_many_arguments)]
fn sap(camp: &mut Camp, rt: &mut MoveRt, mover: &mut Mover, w: &mut dyn World, raid: &mut Active, point: usize, who: &Raider, to: Pos, rng: &mut Rng) -> Option<Pos> {
    let (now, rules) = (w.time(), camp.rt.raid_settings);
    let foe = w.raider_foe(who.uuid).is_some_and(|f| engaged(w, &who.kind, who.at, f));
    if foe || !rules.break_blocks || raid.breached >= rules.breach_blocks {
        return None;
    }
    let busy = |id| camp.raid_ai.fire.is_torch_carrier(id) || rt.held.contains(&id) || raid_fate::out_of_action(camp, id);
    if !raid_sappers::breachers(&raid.points[point], busy).contains(&who.uuid) {
        put_tool_away(mover, w, who.uuid);
        let (at, _) = rt.fronts.get(&point).filter(|f| now <= f.1 + 3 * THINK)?;
        if mover.roam.is_none_or(|r| flat(centre(*at), r) > f64::from(INSIDE_ROAM) * 1.5) {
            mover.roam = Some(spot_near(w, *at, INSIDE_ROAM - 1, rng));
        }
        return mover.roam;
    }
    let front = raid_sappers::front(w, who.at, to).filter(|f| f.wall.iter().all(|&p| raid_sappers::may_dig(camp, w, raid, p)));
    let front = front?;
    rt.fronts.insert(point, (front.stand, now));
    if flat(who.at, front.stand) > 1.5 {
        return Some(front.stand);
    }
    match mover.dig.take() {
        Some((wall, until)) if wall == front.wall => {
            if now < until {
                mover.dig = Some((wall, until));
            } else {
                for p in wall {
                    if raid.breached < rules.breach_blocks && smash(camp, w, raid, p) {
                        raid.breached += 1;
                    }
                }
            }
        }
        _ => {
            if !std::mem::replace(&mut mover.tool, true) {
                w.raider_offhand(who.uuid, Some(raid_sappers::TOOL));
            }
            defence::alert(camp, w, front.stand, front.stand, defence::DOOR_REACH);
            mover.dig = Some((front.wall.clone(), now + raid_sappers::dig_ticks(w, &front.wall)));
        }
    }
    Some(front.stand)
}

/// A breacher that stops digging puts its pickaxe away.
fn put_tool_away(mover: &mut Mover, w: &mut dyn World, who: u128) {
    mover.dig = None;
    if std::mem::take(&mut mover.tool) {
        w.raider_offhand(who, None);
    }
}

fn think(camp: &mut Camp, rt: &mut MoveRt, w: &mut dyn World, raid: &mut Active, point: usize, who: &Raider, buildings: &[Pos]) {
    let now = w.time();
    let mut rng = Rng::new(now ^ (who.uuid as u64) ^ ((who.uuid >> 64) as u64).rotate_left(32) ^ 0x4d4f_5645);
    let mut mover = rt.movers.remove(&who.uuid).unwrap_or_else(|| Mover { seen: who.at, leg: first_leg(raid, point, who.at), ..Mover::default() });
    if raid.phase == Phase::Preparing {
        stroll(rt, &mut mover, w, &raid.points[point], who, &mut rng);
    } else {
        let generators = live_generators(camp, w);
        let stale = mover.goal.is_some_and(|goal| if mover.generator_goal { !generators.contains(&goal) } else { Some(goal) != camp.hall && !buildings.contains(&goal) });
        if mover.goal.is_none() || now >= mover.goal_until || stale {
            let share = (raid.amount / 3).max(6);
            let before = rt.shared.map(|s| s.0);
            mover.goal = draw_goal(rt, buildings, &generators, camp.hall, share, &mut rng);
            mover.generator_goal = mover.goal.is_some_and(|goal| Some(goal) != camp.hall && generators.contains(&goal));
            if let Some((old, new)) = before.zip(mover.goal).filter(|(old, new)| old != new) {
                defence::alert(camp, w, old, new, defence::TARGET_REACH);
            }
            mover.goal_until = now + RETARGET;
            mover.linger_until = None;
            mover.step = None;
            mover.checked = None;
            mover.level = 0;
        }
        if let Some(goal) = mover.goal.filter(|_| mover.generator_goal) {
            if camp.rt.raid_settings.break_blocks && dist(who.at, centre(goal)) <= MELEE_REACH {
                if smash(camp, w, raid, goal) {
                    mover.goal = None;
                    rt.shared = None;
                }
            }
        }
        if raid.points[point].waypoints.is_empty() {
            raid.points[point].waypoints = waypoints(w, &raid.points[point], buildings);
        }
        let (generator_goal, sappers) = (mover.generator_goal, raid.tactic == Tactic::Sappers);
        let next = mover.goal.and_then(|goal| march(&mut mover, w, &raid.points[point], who, goal, generator_goal, sappers, &mut rng));
        if let Some((to, speed)) = next {
            let aim = w.raider_foe(who.uuid).unwrap_or_else(|| centre(to));
            if let Some(at) = Some(to).filter(|_| sappers && mover.linger_until.is_none()).and_then(|to| sap(camp, rt, &mut mover, w, raid, point, who, to, &mut rng)) {
                (mover.checked, mover.detour, mover.door, mover.level) = (None, None, None, 0);
                order(&mut rt.paths, &mut mover, w, who, at, SLOW, false);
                mover.seen = who.at;
                rt.movers.insert(who.uuid, mover);
                return;
            }
            put_tool_away(&mut mover, w, who.uuid);
            watch_door(camp, rt, &mut mover, w, who, aim);
            if mover.linger_until.is_none() {
                unstick(camp, w, raid, point, &mut mover, who, to, &mut rng);
            }
            let to = mover.detour.unwrap_or(to);
            order(&mut rt.paths, &mut mover, w, who, to, speed, false);
        } else {
            put_tool_away(&mut mover, w, who.uuid);
        }
    }
    mover.seen = who.at;
    rt.movers.insert(who.uuid, mover);
}

/// Every tick of a raider at a door: progress by chance, then the door goes.
fn break_doors(camp: &mut Camp, rt: &mut MoveRt, w: &mut dyn World, raid: &Active) {
    let now = w.time();
    let mut at_doors: Vec<u128> = rt.movers.iter().filter(|(_, m)| m.door.is_some()).map(|(&id, _)| id).collect();
    if at_doors.is_empty() {
        return;
    }
    at_doors.sort_unstable();
    let positions: Vec<Vec3> = raid.points.iter().flat_map(|p| &p.members).filter_map(|m| w.raider_pos(m.uuid)).collect();
    let mut broken = Vec::new();
    for uuid in at_doors {
        let Some(mover) = rt.movers.get_mut(&uuid) else { continue };
        let Some(door) = mover.door.as_mut() else { continue };
        let close = w.raider_pos(uuid).is_some_and(|at| flat(at, door.at) <= 2.0);
        let closed = w.block(door.at).id().is_some_and(|id| id.ends_with("_door")) && w.property(door.at, "open").as_deref() != Some("true");
        if !close || !closed {
            mover.door = None;
            continue;
        }
        let near = positions.iter().filter(|&&p| dist(p, centre(door.at)) <= 5.0).count() as u32;
        let chance = door_chance(w.hardness(door.at).unwrap_or(0.0), near);
        let mut rng = Rng::new(now ^ (uuid as u64).rotate_left(17) ^ 0x444f_4f52);
        if pick(&mut rng, u64::from(chance)) == 0 {
            door.progress += 1;
        }
        if door.progress >= DOOR_TICKS {
            broken.push(door.at);
            mover.door = None;
        }
    }
    for at in broken {
        if breakable(camp, w, raid, at) {
            camp.damage(w, at, Cause::Raider);
            if w.raider_break(at, false) {
                camp.add_filth(w, at, super::filth::Kind::Rubble, BREAK_RUBBLE);
            }
        }
    }
}

/// Every camp tick, after `raid_run::tick`: moves the active raid's raiders.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    let Some(mut raid) = camp.raids.active.take() else {
        camp.rt.raid_move = MoveRt::default();
        return;
    };
    let mut rt = std::mem::take(&mut camp.rt.raid_move);
    let now = w.time();
    let roster: HashSet<u128> = raid.points.iter().flat_map(|p| &p.members).map(|m| m.uuid).collect();
    rt.movers.retain(|&id, _| roster.contains(&id) && !raid_fate::out_of_action(camp, id));
    rt.held.retain(|id| roster.contains(id));
    let mut buildings: Vec<Pos> = raids::buildings(camp).iter().map(|s| s.at).collect();
    if buildings.is_empty() {
        buildings.push(camp.hall.unwrap_or(camp.center));
    }
    for point in 0..raid.points.len() {
        let mut due: Vec<(u128, String, bool)> = raid.points[point]
            .members
            .iter()
            .filter(|m| (now + (m.uuid % u128::from(THINK)) as u64) % THINK == 0 && !rt.held.contains(&m.uuid) && !raid_fate::out_of_action(camp, m.uuid))
            .map(|m| (m.uuid, m.kind.clone(), m.elite))
            .collect();
        due.sort_by_key(|(uuid, ..)| rt.movers.get(uuid).map_or(0, |m| m.sent_at));
        for (uuid, kind, elite) in due {
            let Some(at) = w.raider_pos(uuid) else { continue };
            think(camp, &mut rt, w, &mut raid, point, &Raider { uuid, kind, elite, at }, &buildings);
        }
    }
    break_doors(camp, &mut rt, w, &raid);
    camp.rt.raid_move = rt;
    camp.raids.active = Some(raid);
}

#[cfg(test)]
mod target_tests {
    use super::ranked_targets;

    #[test]
    fn generator_targets_rank_above_generic_buildings_and_sort_by_position() {
        let buildings = [[30, 64, 0], [5, 64, 0]];
        let generators = [[20, 64, 0], [10, 64, 0]];
        assert_eq!(ranked_targets(&buildings, &generators, None), vec![
            (1, [10, 64, 0]), (1, [20, 64, 0]), (2, [5, 64, 0]), (2, [30, 64, 0]),
        ]);
    }

    #[test]
    fn town_hall_remains_a_higher_priority_than_generators() {
        assert_eq!(ranked_targets(&[[8, 64, 0]], &[[2, 64, 0]], Some([4, 64, 0])), vec![
            (0, [4, 64, 0]), (1, [2, 64, 0]), (2, [8, 64, 0]),
        ]);
    }

    #[test]
    fn duplicate_generator_and_building_positions_are_ranked_once() {
        assert_eq!(ranked_targets(&[[2, 64, 0], [3, 64, 0]], &[[3, 64, 0]], None), vec![
            (1, [3, 64, 0]), (2, [2, 64, 0]),
        ]);
    }
}

#[cfg(test)]
#[path = "tests/raid_move_tests.rs"]
mod tests;
