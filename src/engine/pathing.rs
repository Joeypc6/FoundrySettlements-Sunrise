//! Colonists follow the mod's own paths (`core::pathing`); the brain's walking is the fallback.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use mod_api::*;

use super::state::steer;
use crate::core::areas::Cells;
use crate::core::pathing::{Cell, Kind, Order, Traversal, Walker, drop_beside};
use crate::core::{Pos, Vec3};

#[derive(Default)]
struct Follow {
    walker: Walker,
    /// The navigation holds the mod's path (or the mod climbs), so the brain must not walk elsewhere.
    own: bool,
    sprint_managed: bool,
    swimming: bool,
    cautious: bool,
    /// The tick `cautious` was last judged.
    walked: u64,
    caution: Caution,
    recovery: Option<Pos>,
    /// The goal a swim was last planned to, so it is not searched again every tick.
    crossing: Option<Pos>,
    iron: super::iron_doors::IronWork,
    /// The live-wire generation the path was planned at.
    live_seen: u64,
}

/// The allowed areas of the entities that have one.
static BOUNDS: Mutex<Option<HashMap<EntityRef, Arc<Cells>>>> = Mutex::new(None);

/// Sneaking is 30% of walking pace.
const SNEAK_PACE: f64 = 0.3;
/// Ticks without headway after which a crouched walker goes on upright until its next cell.
const STALL: u64 = 40;

/// The speed setting of a crouched walk: a mob's pace goes with the square of it.
fn crouched(speed: f64) -> f64 {
    speed * SNEAK_PACE.sqrt()
}

/// Whether a walk is crouched beside a drop.
#[derive(Default)]
struct Caution {
    cells: Option<(Pos, Option<Pos>)>,
    drop: bool,
    since: u64,
    from: Vec3,
}

impl Caution {
    /// Judged anew only when the walk takes a new cell. Never unless `allowed`, off its path or in water.
    fn judge(&mut self, read: &dyn Fn(Pos) -> Cell, loaded: &dyn Fn(Pos) -> bool, at: Vec3, order: &Order, allowed: bool, now: u64) -> bool {
        let feet = [at[0].floor() as i32, (at[1] + 0.01).floor() as i32, at[2].floor() as i32];
        let wet = [feet, [feet[0], feet[1] - 1, feet[2]]].into_iter().any(|p| read(p).kind == Kind::Water);
        if !allowed || wet || matches!(order, Order::Climb(_) | Order::Blocked) {
            *self = Caution::default();
            return false;
        }
        let next = match order {
            Order::Follow(nodes) => nodes.first().copied(),
            _ => None,
        };
        if self.cells != Some((feet, next)) {
            self.cells = Some((feet, next));
            let cells = [Some(feet), next];
            let climbing = cells.iter().flatten().any(|&p| read(p).kind == Kind::Climb || read([p[0], p[1] - 1, p[2]]).kind == Kind::Climb);
            self.drop = !climbing && cells.iter().flatten().any(|&p| drop_beside(read, loaded, p));
            (self.since, self.from) = (now, at);
        } else if (0..3).map(|i| (at[i] - self.from[i]).abs()).sum::<f64>() > 0.25 {
            (self.since, self.from) = (now, at);
        } else if now.saturating_sub(self.since) >= STALL {
            self.drop = false;
        }
        self.drop
    }
}

/// Colonists that walk upright past drops now: in a rush, or building.
static HURRIED: Mutex<Option<HashSet<EntityRef>>> = Mutex::new(None);

pub fn set_careful(entity: EntityRef, careful: bool) {
    let mut hurried = HURRIED.lock().unwrap_or_else(|e| e.into_inner());
    let hurried = hurried.get_or_insert_with(HashSet::new);
    if careful {
        hurried.remove(&entity);
    } else {
        hurried.insert(entity);
    }
}

pub fn careful(entity: EntityRef) -> bool {
    HURRIED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|h| !h.contains(&entity))
}

static FOLLOWS: Mutex<Option<HashMap<EntityRef, Follow>>> = Mutex::new(None);

/// PvP: doors a walker leaves shut because its body is there to break them, until the tick given.
static LEFT_SHUT: Mutex<Vec<(EntityRef, Pos, u64)>> = Mutex::new(Vec::new());

pub fn leave_shut(entity: EntityRef, door: Pos, now: u64, until: u64) {
    let Ok(mut left) = LEFT_SHUT.lock() else { return };
    left.retain(|&(e, p, till)| till > now && (e, p) != (entity, door));
    left.push((entity, door, until));
}

fn left_shut(entity: EntityRef, door: Pos, now: u64) -> bool {
    LEFT_SHUT.lock().is_ok_and(|left| left.iter().any(|&(e, p, till)| (e, p) == (entity, door) && till > now))
}

/// The ways colonists shut lately: where and at which game tick. A click cannot open and shut one in less.
static SHUT: Mutex<Vec<(LevelRef, Pos, u64)>> = Mutex::new(Vec::new());
const LATELY: u64 = 3;

fn shut_list<T>(f: impl FnOnce(&mut Vec<(LevelRef, Pos, u64)>) -> T) -> T {
    f(&mut SHUT.lock().unwrap_or_else(|e| e.into_inner()))
}

fn game_tick(host: &dyn Host, level: LevelRef) -> u64 {
    level.game_time(host).unwrap_or(0).max(0) as u64
}

/// Whether [`set_open`] shut the way at `p` within the last [`LATELY`] ticks.
pub fn shut_lately(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    let now = game_tick(host, level);
    shut_list(|list| list.iter().any(|&(l, at, t)| l == level && at == p && now.saturating_sub(t) <= LATELY))
}

/// Never held across a host call: a hook fired by one may ask [`following`].
fn follows<T>(f: impl FnOnce(&mut HashMap<EntityRef, Follow>) -> T) -> T {
    f(FOLLOWS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

fn bounds<T>(f: impl FnOnce(&mut HashMap<EntityRef, Arc<Cells>>) -> T) -> T {
    f(BOUNDS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

pub fn set_bounds(entity: EntityRef, cells: Option<Arc<Cells>>) {
    bounds(|m| match cells {
        Some(cells) => {
            m.insert(entity, cells);
        }
        None => {
            m.remove(&entity);
        }
    });
}

/// The entities walking their own paths now.
pub fn walkers() -> Vec<EntityRef> {
    follows(|m| m.iter().filter(|(_, f)| f.own).map(|(e, _)| *e).collect())
}

pub fn reset() {
    follows(HashMap::clear);
    *HURRIED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    bounds(HashMap::clear);
}

pub fn following(entity: EntityRef) -> bool {
    follows(|m| m.get(&entity).is_some_and(|f| f.own))
}

/// A walk that was dropped since the last tick stands up.
pub fn stand_abandoned(now: u64) {
    follows(|m| m.values_mut().for_each(|f| f.cautious &= now.saturating_sub(f.walked) <= 1));
}

pub fn motion_mode(entity: EntityRef) -> (bool, bool) {
    follows(|m| m.get(&entity).map_or((false, false), |f| (f.cautious, f.swimming)))
}

pub fn progressed(entity: EntityRef) -> Option<u64> {
    follows(|m| m.get(&entity).filter(|f| f.own).and_then(|f| f.walker.progressed()))
}

pub fn end(entity: EntityRef) -> Option<Vec3> {
    follows(|m| m.get(&entity).filter(|f| f.own).and_then(|f| f.walker.end()))
}

pub fn repath(entity: EntityRef) {
    follows(|m| {
        if let Some(f) = m.get_mut(&entity) {
            f.walker.repath();
        }
    });
}

/// One tick of walking `entity` toward `goal`.
pub fn walk(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, goal: Pos, speed: f64, now: u64, sprint: Option<bool>) {
    walk_with_traversal(host, level, entity, goal, speed, now, sprint, Traversal::default());
}

pub fn walk_with_traversal(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, goal: Pos, speed: f64, now: u64, sprint: Option<bool>, traversal: Traversal) {
    walk_with_caution(host, level, entity, goal, speed, now, sprint, false, traversal);
}

/// `careful`: it may slow to a crouch beside a drop.
pub fn walk_with_caution(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, goal: Pos, speed: f64, now: u64, sprint: Option<bool>, careful: bool, traversal: Traversal) {
    steer(entity, Some((goal, speed)));
    let Some(at) = entity.position(&*host) else { return };
    let Some(mob) = host.mob(entity) else { return };
    // A body lying down neither jumps nor climbs: the brain's walking crawls it.
    if entity.pose(&*host) != Some("standing") && traversal == Traversal::default() && entity.is_in_water(&*host) != Some(true) {
        if sprint.is_some() {
            let _ = entity.set_sprinting(host, false);
        }
        stop(host, level, entity);
        steer(entity, Some((goal, speed)));
        return;
    }
    if let Some(sprint) = sprint {
        let _ = entity.set_sprinting(host, sprint);
    }
    let mut follow = follows(|m| m.remove(&entity)).unwrap_or_default();
    follow.sprint_managed |= sprint.is_some();
    follow.walker.keep_in(bounds(|m| m.get(&entity).cloned()));
    follow.cautious = false;
    let live = super::power::live_generation();
    if follow.live_seen != live {
        follow.live_seen = live;
        follow.walker.repath();
    }
    if entity.is_in_water(&*host) == Some(true) {
        let water = |p| super::fire::is_water(&*host, level, p);
        let feet = at.map(|n| n.floor() as i32);
        let head = [feet[0], (at[1] + 1.6).floor() as i32, feet[2]];
        let breathing = breathing(water(head), entity.air_supply(&*host));
        if breathing != Breathing::Travel {
            let next = (breathing == Breathing::Surface).then(|| surface_step(feet, &water, &|p| cell(&*host, level, p))).flatten();
            let velocity = next.map_or([0.0; 3], |next| swim_velocity(at, next));
            mob.stop(host);
            follow.own = true;
            follow.swimming = true;
            follows(|m| m.insert(entity, follow));
            if let Err(e) = entity.set_delta_movement(host, velocity) {
                log::debug!("foundry: swimming velocity refused: {e:?}");
            }
            return;
        }
        if follow.recovery.is_none() && stays_crossing(follow.crossing, &|p| cell(&*host, level, p), at, goal, traversal) {
            follow.crossing = Some(goal);
        } else {
            let bank = follow.recovery.or_else(|| crate::core::pathing::bank(&|p| cell(&*host, level, p), at));
            if bank != follow.recovery {
                follow.walker.repath();
                follow.recovery = bank;
            }
            if bank.is_none() {
                mob.stop(host);
                follow.own = true;
                follow.swimming = true;
                follows(|m| m.insert(entity, follow));
                let _ = entity.set_delta_movement(host, [0.0; 3]);
                return;
            }
        }
    } else if follow.recovery.take().is_some() {
        follow.walker.repath();
    }
    follow.swimming = follow.recovery.is_some();
    let recovering = follow.swimming;
    let target = follow.recovery.unwrap_or(goal);
    super::iron_doors::tick(now);
    let mut iron = std::mem::take(&mut follow.iron);
    let settings = super::roads::settings();
    let road = |p: Pos| super::roads::path_cost(&*host, level, settings, p);
    let road: Option<crate::core::pathing::RoadCost> = if settings.preference { Some(&road) } else { None };
    let (order, doors) = follow.walker.drive_on_roads(&|p| cell(&*host, level, p), road, at, target, now, recovery_traversal(traversal, recovering));
    let loaded = |p: Pos| level.block_state(&*host, p).is_some();
    follow.cautious = follow.caution.judge(&|p| cell(&*host, level, p), &loaded, at, &order, careful && !follow.swimming, now);
    follow.walked = now;
    let speed = if follow.cautious { crouched(speed) } else { speed };
    // The brain's own walking takes the slower speed too.
    steer(entity, Some((goal, speed)));
    follow.own = follow.swimming || order != Order::Vanilla;
    let knocks = follow.walker.take_knocks();
    let (stand, gave_up) = super::iron_doors::work(&mut iron, host, level, entity, at, &knocks, now);
    if gave_up {
        follow.walker.repath();
    }
    follow.iron = iron;
    if matches!(order, Order::Vanilla | Order::Blocked) {
        follow.crossing = None;
    }
    follows(|m| m.insert(entity, follow));
    for (p, open) in doors {
        if !(open && left_shut(entity, p, now)) {
            set_open(host, level, p, open);
        }
    }
    if let Some(plate) = stand {
        let on = (at[0] - f64::from(plate[0]) - 0.5).abs() < 0.4 && (at[2] - f64::from(plate[2]) - 0.5).abs() < 0.4;
        if on {
            mob.stop(host);
        } else if let Err(e) = mob.move_to_path(host, vec![PathNode::new([f64::from(plate[0]), f64::from(plate[1]), f64::from(plate[2])])], speed) {
            log::debug!("foundry: the navigation refused the plate: {e:?}");
        }
        return;
    }
    match order {
        Order::Follow(nodes) => {
            let nodes = nodes.iter().map(|p| PathNode::new([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])).collect();
            if let Err(e) = mob.move_to_path(host, nodes, speed) {
                log::debug!("foundry: the navigation refused a path: {e:?}");
            }
        }
        Order::Climb(velocity) => {
            mob.stop(host);
            if let Err(e) = entity.set_delta_movement(host, velocity) {
                log::debug!("foundry: climbing velocity refused: {e:?}");
            }
        }
        Order::Vanilla if !recovering => {}
        Order::Blocked | Order::Vanilla => {
            mob.stop(host);
            let velocity = entity.delta_movement(&*host).unwrap_or([0.0; 3]);
            let _ = entity.set_delta_movement(host, [0.0, velocity[1], 0.0]);
        }
    }
}

/// Whether a colonist in water goes on to `goal` instead of making for the nearest bank.
fn swims_across(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    traversal.swim && crate::core::pathing::find_with_traversal(read, at, goal, traversal).is_some()
}

/// A crossing already planned is kept, but not by a colonist hurt too badly to swim.
fn stays_crossing(planned: Option<Pos>, read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    traversal.swim && (planned == Some(goal) || swims_across(read, at, goal, traversal))
}

/// What a colonist in water must do before it may travel: get its head out, then its breath back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Breathing {
    Surface,
    Rest,
    Travel,
}

fn breathing(head_under: bool, air: Option<i32>) -> Breathing {
    if head_under {
        Breathing::Surface
    } else if needs_air(air) {
        Breathing::Rest
    } else {
        Breathing::Travel
    }
}

fn recovery_traversal(mut traversal: Traversal, recovering: bool) -> Traversal {
    traversal.swim |= recovering;
    traversal
}

/// The doors and gates `entity`'s walk left open, now the caller's to shut.
pub fn take_opened(host: &dyn Host, level: LevelRef, entity: EntityRef) -> Vec<Pos> {
    let Some(mut follow) = follows(|m| m.remove(&entity)) else { return Vec::new() };
    let ways = follow.walker.hand_over(&|p| cell(host, level, p));
    follows(|m| m.insert(entity, follow));
    ways
}

/// Opens the door or gate at `p`; false while it is not loaded.
pub fn open(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if level.block_state(&*host, p).is_none() {
        return false;
    }
    set_open(host, level, p, true);
    true
}

/// Shuts the door or gate at `p`; false while it is not loaded.
pub fn shut(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if level.block_state(&*host, p).is_none() {
        return false;
    }
    set_open(host, level, p, false);
    true
}

/// Releases the colonist: its own path ends and the doors it held open shut.
pub fn stop(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
    steer(entity, None);
    let Some(mut follow) = follows(|m| m.remove(&entity)) else { return };
    if follow.sprint_managed {
        let _ = entity.set_sprinting(host, false);
    }
    if follow.swimming {
        let velocity = entity.delta_movement(&*host).unwrap_or([0.0; 3]);
        if let Err(e) = entity.set_delta_movement(host, [0.0, velocity[1], 0.0]) {
            log::debug!("foundry: swimming stop refused: {e:?}");
        }
    }
    if follow.own {
        if let Some(mob) = host.mob(entity) {
            mob.stop(host);
        }
    }
    if let Some(at) = entity.position(&*host) {
        for p in follow.walker.release(at) {
            set_open(host, level, p, false);
        }
        // A door it stands in is still its to shut.
        if follow.walker.holds_doors() {
            follows(|m| m.insert(entity, Follow { walker: follow.walker, ..Follow::default() }));
        }
    }
}

/// [`stop`] for an entity about to be removed: the door it stands in shuts too, and nothing is kept.
pub fn leave(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
    stop(host, level, entity);
    let Some(mut follow) = follows(|m| m.remove(&entity)) else { return };
    for p in follow.walker.hand_over(&|p| cell(&*host, level, p)) {
        set_open(host, level, p, false);
    }
}

fn needs_air(air: Option<i32>) -> bool {
    air.is_some_and(|air| air < 60)
}

fn surface_step(start: Pos, water: &dyn Fn(Pos) -> bool, read: &dyn Fn(Pos) -> Cell) -> Option<Pos> {
    let mut queue = VecDeque::from([(start, start)]);
    let mut seen = HashSet::from([start]);
    while let Some((p, first)) = queue.pop_front() {
        let head = [p[0], p[1] + 2, p[2]];
        let head_cell = read(head);
        if p != start && !water(head) && head_cell.kind != Kind::Danger && head_cell.solid.is_none() {
            return Some(first);
        }
        if seen.len() >= 512 { break; }
        for d in [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]] {
            let n = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if (0..3).any(|i| (n[i] - start[i]).abs() > 8) || seen.contains(&n) || !water(n) { continue; }
            let c = read(n);
            let above = read([n[0], n[1] + 1, n[2]]);
            if c.kind == Kind::Danger || c.solid.is_some() || above.kind == Kind::Danger || above.solid.is_some() { continue; }
            seen.insert(n);
            queue.push_back((n, if p == start { n } else { first }));
        }
    }
    None
}

fn swim_velocity(at: Vec3, next: Pos) -> Vec3 {
    let toward = |want: f64, have: f64| (want - have).clamp(-0.12, 0.12);
    [toward(f64::from(next[0]) + 0.5, at[0]), toward(f64::from(next[1]) + 0.5, at[1]), toward(f64::from(next[2]) + 0.5, at[2])]
}

#[cfg(test)]
mod movement_tests {
    use super::*;

    const FLOOR: Cell = Cell { kind: Kind::Plain, solid: Some((0.0, 1.0)), shut: false };
    const WATER: Cell = Cell { kind: Kind::Water, solid: None, shut: false };

    #[test]
    fn recovery_only_temporarily_permits_swimming() {
        let injured = Traversal { swim: false, climb: false };
        assert_eq!(recovery_traversal(injured, false), injured);
        assert_eq!(recovery_traversal(injured, true), Traversal { swim: true, climb: false });
    }

    #[test]
    fn a_swimmer_keeps_its_goal_across_water() {
        // Banks at x 0 and 4, deep water between them.
        let read = |p: Pos| match p {
            [x, _, z] if !(-2..=7).contains(&x) || z.abs() > 2 => Cell::UNKNOWN,
            [1..=3, -1..=0, _] => WATER,
            [_, y, _] if y <= 0 => FLOOR,
            _ => Cell::AIR,
        };
        let at = [2.5, 0.0, 0.5];
        assert!(swims_across(&read, at, [5, 1, 0], Traversal::default()));
        assert!(!swims_across(&read, at, [5, 1, 0], Traversal { swim: false, climb: true }));
        assert!(!swims_across(&read, at, [5, 6, 0], Traversal::default()));
    }

    /// Banks at x 0 and 4, water `depth` deep between them.
    fn moat(depth: i32) -> impl Fn(Pos) -> Cell {
        move |p: Pos| match p {
            [x, _, z] if !(-2..=7).contains(&x) || z.abs() > 2 => Cell::UNKNOWN,
            [1..=3, y, _] if y <= 0 && y > -depth => WATER,
            [_, y, _] if y <= 0 => FLOOR,
            _ => Cell::AIR,
        }
    }

    #[test]
    fn a_swimmer_keeps_its_goal_across_a_shallow_and_a_deep_moat() {
        for depth in [1, 2] {
            let read = moat(depth);
            assert!(stays_crossing(None, &read, [2.5, 0.0, 0.5], [5, 1, 0], Traversal::default()), "depth {depth}");
        }
    }

    #[test]
    fn a_hurt_colonist_in_the_moat_drops_the_crossing_and_has_a_way_to_a_bank() {
        let hurt = Traversal { swim: false, climb: false };
        for depth in [1, 2] {
            let read = moat(depth);
            let at = [2.5, 0.0, 0.5];
            assert!(!stays_crossing(Some([5, 1, 0]), &read, at, [5, 1, 0], hurt), "depth {depth}");
            let bank = crate::core::pathing::bank(&read, at).expect("a bank");
            let way = crate::core::pathing::find_with_traversal(&read, at, bank, recovery_traversal(hurt, true));
            assert!(way.is_some_and(|p| p.complete), "depth {depth}");
        }
    }

    #[test]
    fn low_air_holds_a_swimmer_at_the_surface_until_it_has_breathed() {
        assert_eq!(breathing(true, Some(300)), Breathing::Surface);
        assert_eq!(breathing(true, Some(0)), Breathing::Surface);
        assert_eq!(breathing(false, Some(59)), Breathing::Rest);
        assert_eq!(breathing(false, Some(60)), Breathing::Travel);
    }

    #[test]
    fn submerged_path_finds_open_surface_around_a_ceiling() {
        let water = |p: Pos| p[1] <= 2 && p[0].abs() <= 2 && p[2].abs() <= 2;
        let read = |p: Pos| if p == [0, 3, 0] { FLOOR } else if water(p) { WATER } else { Cell::AIR };
        let step = surface_step([0, 0, 0], &water, &read).unwrap();
        assert_ne!(step, [0, -1, 0]);
        assert!(needs_air(Some(20)));
        assert!(!needs_air(Some(300)));
        assert!(!needs_air(None));
        assert_eq!(surface_step([0, 0, 0], &|_| true, &|_| WATER), None);
    }

    /// A floor to `edge` along x, its top under y 0, over `below` air cells and then ground.
    fn cliff(edge: i32, below: i32) -> impl Fn(Pos) -> Cell {
        move |[x, y, _]: Pos| match y {
            -1 if x <= edge => FLOOR,
            _ if y < -1 - below => FLOOR,
            _ => Cell::AIR,
        }
    }

    fn all(_: Pos) -> bool {
        true
    }

    fn to(next: Pos) -> Order {
        Order::Follow(vec![next])
    }

    #[test]
    fn a_drop_past_a_safe_fall_is_beside_the_edge_only() {
        assert!(drop_beside(&cliff(0, 4), &all, [0, 0, 0]));
        assert!(drop_beside(&cliff(0, 3), &all, [0, 0, 0]), "a fall of four");
        assert!(!drop_beside(&cliff(0, 4), &all, [-1, 0, 0]), "one cell in from the edge");
        for below in 1..=3 {
            assert!(!drop_beside(&cliff(0, below - 1), &all, [0, 0, 0]), "a step of {below}");
        }
        assert!(!drop_beside(&|[_, y, _]: Pos| if y < 0 { FLOOR } else { Cell::AIR }, &all, [0, 0, 0]), "flat ground");
        assert!(!drop_beside(&|[x, y, _]: Pos| if y == -1 - x.max(0) { FLOOR } else { Cell::AIR }, &all, [1, -1, 0]), "a stair");
    }

    #[test]
    fn a_fence_or_wall_closes_the_side_and_an_unloaded_cell_is_no_drop() {
        let fence = Cell::of("minecraft:oak_fence", false, &[[0.0, 0.0, 0.0, 1.0, 1.5, 1.0]]);
        let walled = |p: Pos| if p == [1, 0, 0] || p == [1, 0, 1] { fence } else { cliff(0, 9)(p) };
        assert!(!drop_beside(&walled, &all, [0, 0, 0]));
        assert!(!drop_beside(&cliff(0, 9), &|p: Pos| p[0] <= 0, [0, 0, 0]));
    }

    #[test]
    fn lava_fire_and_deep_water_count_and_shallow_water_does_not() {
        let under = |top: Cell, next: Cell| move |p: Pos| match p {
            [1, -1, _] => top,
            [1, -2, _] => next,
            _ => cliff(0, 0)(p),
        };
        let lava = Cell::of("minecraft:lava", false, &[]);
        let fire = Cell::of("minecraft:fire", false, &[]);
        assert!(drop_beside(&under(lava, FLOOR), &all, [0, 0, 0]));
        assert!(drop_beside(&under(Cell::AIR, fire), &all, [0, 0, 0]));
        assert!(drop_beside(&under(WATER, WATER), &all, [0, 0, 0]));
        assert!(!drop_beside(&under(WATER, FLOOR), &all, [0, 0, 0]));
    }

    #[test]
    fn a_walk_crouches_along_a_cliff_and_stands_up_past_it() {
        let read = cliff(3, 6);
        let mut c = Caution::default();
        assert!(!c.judge(&read, &all, [0.5, 0.0, 0.5], &to([1, 0, 0]), true, 0));
        assert!(c.judge(&read, &all, [2.5, 0.0, 0.5], &to([3, 0, 0]), true, 10), "the next cell is at the edge");
        assert!(c.judge(&read, &all, [3.5, 0.0, 0.5], &to([2, 0, 0]), true, 20), "standing at it");
        assert!(!c.judge(&read, &all, [1.5, 0.0, 0.5], &to([0, 0, 0]), true, 30));
    }

    #[test]
    fn a_crouched_walk_that_gets_nowhere_stands_up_until_its_next_cell() {
        let read = cliff(0, 6);
        let mut c = Caution::default();
        let at = [0.5, 0.0, 0.5];
        assert!(c.judge(&read, &all, at, &to([0, 0, 1]), true, 100));
        assert!(c.judge(&read, &all, at, &to([0, 0, 1]), true, 139));
        assert!(!c.judge(&read, &all, at, &to([0, 0, 1]), true, 140));
        assert!(!c.judge(&read, &all, at, &to([0, 0, 1]), true, 200));
        assert!(c.judge(&read, &all, [0.5, 0.0, 1.5], &to([0, 0, 2]), true, 201));
    }

    #[test]
    fn a_crouched_walk_keeps_thirty_percent_of_the_pace() {
        let pace = (crouched(0.6) / 0.6).powi(2);
        assert!((pace - 0.3).abs() < 1e-9, "{pace}");
    }

    #[test]
    fn a_climber_does_not_crouch() {
        let ladder = Cell::of("minecraft:ladder", false, &[]);
        let read = |p: Pos| if p == [0, 0, 0] { ladder } else { cliff(0, 6)(p) };
        assert!(!Caution::default().judge(&read, &all, [0.5, 0.0, 0.5], &to([0, 1, 0]), true, 0));
    }

    #[test]
    fn a_swimmer_over_deep_water_does_not_crouch() {
        let read = moat(3);
        // Afloat, bobbing just above the surface, and then on the bank beside it.
        for y in [0.0, 1.0] {
            assert!(!Caution::default().judge(&read, &all, [2.5, y, 0.5], &to([3, 0, 0]), true, 0), "{y}");
        }
        assert!(Caution::default().judge(&read, &all, [0.5, 1.0, 0.5], &to([1, 0, 0]), true, 0), "the bank of deep water");
    }

    #[test]
    fn a_walk_that_may_not_crouch_or_leaves_its_path_stands_up() {
        let (read, at) = (cliff(0, 6), [0.5, 0.0, 0.5]);
        let next = to([0, 0, 1]);
        for (order, allowed) in [(next.clone(), false), (Order::Climb([0.0; 3]), true), (Order::Blocked, true)] {
            let mut c = Caution::default();
            assert!(c.judge(&read, &all, at, &next, true, 0));
            assert!(!c.judge(&read, &all, at, &order, allowed, 1), "{order:?}");
        }
        assert!(Caution::default().judge(&read, &all, at, &Order::Vanilla, true, 0), "the brain's walking too");
    }

    #[test]
    fn a_dropped_walk_stands_up_the_tick_after_next() {
        use mod_api::prelude::EntitiesHost;
        let mut fake = mod_api::testing::FakeHost::new();
        fake.join(0x337, 33_701);
        let e = fake.entity(33_701).expect("joined");
        follows(|m| m.insert(e, Follow { cautious: true, walked: 100, ..Follow::default() }));
        stand_abandoned(101);
        assert!(motion_mode(e).0, "walked a tick ago");
        stand_abandoned(102);
        assert!(!motion_mode(e).0);
        follows(|m| m.remove(&e));
        assert!(include_str!("mod.rs").contains("pathing::stand_abandoned(time);"), "the level tick stands walkers up");
    }

    #[test]
    fn a_powered_way_is_not_shut_by_hand() {
        assert!(turns("true", Some("false"), false));
        assert!(turns("true", None, false));
        assert!(!turns("true", Some("true"), false));
        assert!(turns("false", Some("true"), true));
        assert!(!turns("false", Some("false"), false));
        assert!(!turns("true", None, true));
    }

    #[test]
    fn blocked_bank_is_not_reachable() {
        let read = |p: Pos| if p[1] == 0 && p[0] == 0 && p[2] == 0 { WATER } else { FLOOR };
        assert_eq!(crate::core::pathing::bank(&read, [0.5, 0.0, 0.5]), None);
    }

    #[test]
    fn approach_path_rejects_an_enclosed_target() {
        let read = |p: Pos| {
            if p[1] == -1 || (p[0] == 2 && p[1] >= 0) { FLOOR } else { Cell::AIR }
        };
        assert!(reachable_with(&read, [0.5, 0.0, 0.5], [1, 0, 0], Traversal::default()));
        assert!(!reachable_with(&read, [0.5, 0.0, 0.5], [3, 0, 0], Traversal::default()));
    }

    #[test]
    fn bank_is_found_independently_of_the_original_goal() {
        let read = |p: Pos| {
            if p[1] == -1 && p[0].abs() <= 4 && p[2].abs() <= 4 { FLOOR }
            else if p[1] == 0 && p[0] == 0 && p[2] == 0 { WATER }
            else { Cell::AIR }
        };
        let at = [0.5, 0.0, 0.5];
        let bank = crate::core::pathing::bank(&read, at).unwrap();
        assert_ne!(bank, [0, 0, 0]);
        assert!(crate::core::pathing::find(&read, at, bank).is_some());
        assert_eq!(bank, crate::core::pathing::bank(&read, at).unwrap());
    }
}

pub(super) fn cell(host: &dyn Host, level: LevelRef, p: Pos) -> Cell {
    let Some(state) = level.block_state(host, p) else { return Cell::UNKNOWN };
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return Cell::AIR;
    }
    let Some(id) = state.block().id(host) else { return Cell::UNKNOWN };
    let open = states.metadata().is_some_and(|m| matches!(state.property(&*m, "open"), Ok(Some("true"))));
    let iron_door = id == "minecraft:iron_door";
    let controlled = (iron_door || id == "minecraft:iron_trapdoor") && !open && super::iron_doors::passable(host, level, p);
    if controlled && iron_door {
        return Cell::CONTROLLED_IRON_DOOR;
    }
    let boxes = match states.collision(state) {
        Some(StateCollision::Fixed(boxes) | StateCollision::Contextual(boxes)) => boxes,
        // A shape that differs by position: the mod's decals lie flat, anything else is a full block.
        _ if states.replaceable(state) == Some(true) || id == crate::core::filth::BLOCK => Vec::new(),
        _ => vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
    };
    let cell = Cell::of(id, open, &boxes);
    if controlled {
        Cell { kind: Kind::Iron, shut: true, ..cell }
    } else if crate::core::live_wires::is_bare_wire(id) && super::power::live_wire_at(p) {
        Cell { kind: Kind::Live, ..cell }
    } else {
        cell
    }
}

pub(super) fn reachable(host: &dyn Host, level: LevelRef, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    reachable_with(&|p| cell(host, level, p), at, goal, traversal)
}

fn reachable_with(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    crate::core::pathing::find_with_traversal(read, at, goal, traversal)
        .is_some_and(|path| path.complete && path.nodes.last() == Some(&goal))
}

/// Whether a way whose state reads `open` and `powered` is turned: redstone holds a powered one open.
fn turns(open: &str, powered: Option<&str>, want: bool) -> bool {
    (open == "true") != want && (want || powered != Some("true"))
}

/// Opens or shuts the door, gate or trapdoor at `p`, both halves of a door.
fn set_open(host: &mut dyn ServerHost, level: LevelRef, p: Pos, open: bool) {
    let want = if open { "true" } else { "false" };
    let half = |host: &dyn Host, p: Pos| {
        let state = level.block_state(host, p)?;
        let meta = host.block_states().metadata()?;
        let now = state.property(&*meta, "open").ok().flatten()?;
        if !turns(now, state.property(&*meta, "powered").ok().flatten(), open) {
            return None;
        }
        Some((state.block(), meta.with(state, "open", want).ok()?))
    };
    let Some((block, state)) = half(&*host, p) else { return };
    if !open {
        let now = game_tick(&*host, level);
        shut_list(|list| {
            list.retain(|&(_, _, t)| now.saturating_sub(t) <= LATELY);
            list.push((level, p, now));
        });
    }
    let above = [p[0], p[1] + 1, p[2]];
    let upper = half(&*host, above).filter(|(b, _)| *b == block);
    for (p, state) in [(p, Some(state)), (above, upper.map(|u| u.1))] {
        let Some(state) = state else { continue };
        super::world::intend_state(&*host, p, state);
        let _ = level.set_block(host, p, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
    }
}
