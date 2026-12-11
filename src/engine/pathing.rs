//! Colonists follow the mod's own paths (`core::pathing`); the brain's walking is the fallback.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use mod_api::*;

use super::state::steer;
use crate::core::pathing::{Cell, Kind, Order, Traversal, Walker};
use crate::core::{Pos, Vec3};

#[derive(Default)]
struct Follow {
    walker: Walker,
    /// The navigation holds the mod's path (or the mod climbs), so the brain must not walk elsewhere.
    own: bool,
    sprint_managed: bool,
    swimming: bool,
    cautious: bool,
    recovery: Option<Pos>,
    iron: IronWork,
}

static FOLLOWS: Mutex<Option<HashMap<EntityRef, Follow>>> = Mutex::new(None);

/// Never held across a host call: a hook fired by one may ask [`following`].
fn follows<T>(f: impl FnOnce(&mut HashMap<EntityRef, Follow>) -> T) -> T {
    f(FOLLOWS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

pub fn reset() {
    follows(HashMap::clear);
}

pub fn following(entity: EntityRef) -> bool {
    follows(|m| m.get(&entity).is_some_and(|f| f.own))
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

pub fn walk_with_caution(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, goal: Pos, speed: f64, now: u64, sprint: Option<bool>, cautious: bool, traversal: Traversal) {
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
    follow.cautious = cautious;
    if entity.is_in_water(&*host) == Some(true) {
        let water = |p| super::fire::is_water(&*host, level, p);
        let feet = at.map(|n| n.floor() as i32);
        let head = [feet[0], (at[1] + 1.6).floor() as i32, feet[2]];
        let low_air = needs_air(entity.air_supply(&*host));
        if water(head) {
            if let Some(next) = surface_step(feet, &water, &|p| cell(&*host, level, p)) {
                let velocity = swim_velocity(at, next);
                mob.stop(host);
                follow.own = true;
                follow.swimming = true;
                follows(|m| m.insert(entity, follow));
                if let Err(e) = entity.set_delta_movement(host, velocity) {
                    log::debug!("foundry: swimming velocity refused: {e:?}");
                }
                return;
            }
            mob.stop(host);
            follow.own = true;
            follow.swimming = true;
            follows(|m| m.insert(entity, follow));
            let _ = entity.set_delta_movement(host, [0.0; 3]);
            return;
        }
        if low_air {
            mob.stop(host);
            follow.own = true;
            follow.swimming = true;
            follows(|m| m.insert(entity, follow));
            let _ = entity.set_delta_movement(host, [0.0; 3]);
            return;
        }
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
    } else if follow.recovery.take().is_some() {
        follow.walker.repath();
    }
    follow.swimming = follow.recovery.is_some();
    let recovering = follow.swimming;
    let target = follow.recovery.unwrap_or(goal);
    NOW.store(now, Ordering::Relaxed);
    *AT.lock().unwrap_or_else(|e| e.into_inner()) = at;
    let (order, doors) = follow.walker.drive_with_traversal(&|p| cell(&*host, level, p), at, target, now, recovery_traversal(traversal, recovering));
    follow.own = follow.swimming || cautious || order != Order::Vanilla;
    let knocks = follow.walker.take_knocks();
    let mut iron = std::mem::take(&mut follow.iron);
    iron.held = iron.restore.iter().map(|r| r.1).filter(|d| follow.walker.ahead_of(*d)).collect();
    follows(|m| m.insert(entity, follow));
    let stand = iron.work(host, level, at, &knocks, now);
    follows(|m| m.get_mut(&entity).map(|f| f.iron = iron));
    for (p, open) in doors {
        set_open(host, level, p, open);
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
            if cautious {
                let velocity = entity.delta_movement(&*host).unwrap_or([0.0; 3]);
                let next = nodes.first().copied().unwrap_or(goal);
                let safe = safe_motion(&|p| cell(&*host, level, p), at, velocity, next);
                mob.stop(host);
                let _ = entity.set_delta_movement(host, safe);
                return;
            }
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
        Order::Vanilla if !cautious && !recovering => {}
        Order::Blocked | Order::Vanilla => {
            mob.stop(host);
            let velocity = entity.delta_movement(&*host).unwrap_or([0.0; 3]);
            let _ = entity.set_delta_movement(host, [0.0, velocity[1], 0.0]);
        }
    }
}

fn recovery_traversal(mut traversal: Traversal, recovering: bool) -> Traversal {
    traversal.swim |= recovering;
    traversal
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
        follow.iron.held.clear();
        let _ = follow.iron.work(host, level, at, &[], u64::MAX);
    }
}

fn safe_motion(read: &dyn Fn(Pos) -> Cell, at: Vec3, velocity: Vec3, next: Pos) -> Vec3 {
    let y = (at[1] - 0.05).floor() as i32;
    let supported = |x: f64, z: f64| {
        let c = read([x.floor() as i32, y, z.floor() as i32]);
        c.kind != Kind::Danger && c.solid.is_some_and(|(_, hi)| (f64::from(y) + hi - at[1]).abs() < 0.1)
    };
    let wanted = [(f64::from(next[0]) + 0.5 - at[0]).clamp(-0.06, 0.06), (f64::from(next[2]) + 0.5 - at[2]).clamp(-0.06, 0.06)];
    let safe = |dx: f64, dz: f64| [-0.29, 0.29].into_iter().all(|x| [-0.29, 0.29].into_iter().all(|z| supported(at[0] + dx + x, at[2] + dz + z)));
    let dx = if safe(wanted[0], 0.0) { wanted[0] } else { 0.0 };
    let dz = if safe(dx, wanted[1]) { wanted[1] } else { 0.0 };
    [dx, velocity[1], dz]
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

    #[test]
    fn cautious_motion_stops_lateral_drift_at_edge_and_unloaded_support() {
        let read = |p: Pos| if p[1] == -1 && p[2] == 0 { FLOOR } else { Cell::AIR };
        let v = safe_motion(&read, [0.5, 0.0, 0.7], [0.0, 0.0, 0.4], [1, 0, 1]);
        assert_eq!(v[2], 0.0);
        assert_eq!(safe_motion(&|_| Cell::UNKNOWN, [0.5, 0.0, 0.5], [0.0; 3], [1, 0, 0])[0], 0.0);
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
    let controlled = (iron_door || id == "minecraft:iron_trapdoor") && !open && opener_for(host, level, p).is_some();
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
    if controlled { Cell { kind: Kind::Iron, shut: true, ..cell } } else { cell }
}

const IRON_SCAN: (i32, i32) = (2, 2);
const CACHE_TICKS: u64 = 200;
const BUTTON_TICKS: u64 = 40;
const GIVE_UP_USES: u8 = 4;
const REACH: f64 = 4.4;

static NOW: AtomicU64 = AtomicU64::new(0);
static AT: Mutex<Vec3> = Mutex::new([0.0; 3]);
type ControlCache = HashMap<Pos, (u64, Controls)>;
static CONTROLS: Mutex<Option<ControlCache>> = Mutex::new(None);

/// What is near a door: the closest lever or button, and the pressure plates.
#[derive(Clone, Default)]
struct Controls {
    handle: Option<Pos>,
    plates: Vec<Pos>,
    forgotten: bool,
}

/// How a colonist opens a door: by using a control, or by standing on a plate.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Opener {
    Use(Pos),
    Stand(Pos),
}

fn controls_of(host: &dyn Host, level: LevelRef, door: Pos) -> Controls {
    let now = NOW.load(Ordering::Relaxed);
    let hit = CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&door).cloned();
    if let Some((_, found)) = hit.filter(|(at, _)| now.saturating_sub(*at) < CACHE_TICKS || *at > now) {
        return found;
    }
    let found = scan_controls(&|p| control_kind(host, level, p), door);
    let mut cache = CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() > 512 {
        cache.clear();
    }
    cache.insert(door, (now, found.clone()));
    found
}

/// The way a colonist at the last walked position opens `door`, if any.
fn opener_for(host: &dyn Host, level: LevelRef, door: Pos) -> Option<Opener> {
    let controls = controls_of(host, level, door);
    if controls.forgotten {
        return None;
    }
    let at = *AT.lock().unwrap_or_else(|e| e.into_inner());
    controls.handle.map(Opener::Use).or_else(|| controls.plates.iter().copied().find(|&p| plate_on_side(door, p, at)).map(Opener::Stand))
}

/// Whether `plate` lies on the side of `door` that a colonist at `at` comes from.
fn plate_on_side(door: Pos, plate: Pos, at: Vec3) -> bool {
    let (dx, dz) = (at[0] - f64::from(door[0]) - 0.5, at[2] - f64::from(door[2]) - 0.5);
    let axis = if dx.abs() >= dz.abs() { 0 } else { 2 };
    let side = if axis == 0 { dx } else { dz };
    f64::from(plate[axis] - door[axis]) * side > 0.0
}

/// The closest lever or button and the pressure plates within the scan box.
fn scan_controls(kind: &dyn Fn(Pos) -> Option<Control>, door: Pos) -> Controls {
    let mut best: Option<(i32, Pos)> = None;
    let mut plates = Vec::new();
    for dx in -IRON_SCAN.0..=IRON_SCAN.0 {
        for dz in -IRON_SCAN.0..=IRON_SCAN.0 {
            for dy in -1..=IRON_SCAN.1 {
                let p = [door[0] + dx, door[1] + dy, door[2] + dz];
                let d = dx * dx + dz * dz + dy * dy;
                match kind(p) {
                    Some(Control::Plate) => plates.push(p),
                    Some(_) if best.is_none_or(|(b, _)| d < b) => best = Some((d, p)),
                    _ => {}
                }
            }
        }
    }
    Controls { handle: best.map(|(_, p)| p), plates, forgotten: false }
}

/// Drops the remembered controls of `door`: they did not open it.
fn forget_control(door: Pos) {
    let now = NOW.load(Ordering::Relaxed);
    let gone = Controls { forgotten: true, ..Controls::default() };
    CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(door, (now + 3 * CACHE_TICKS, gone));
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Control {
    Lever { powered: bool },
    Button,
    Plate,
}

fn control_kind(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Control> {
    let state = level.block_state(host, p)?;
    let id = state.block().id(host)?;
    let name = id.split_once(':').map_or(id, |(_, n)| n);
    if name.ends_with("_pressure_plate") {
        return Some(Control::Plate);
    }
    let lever = name == "lever";
    if !lever && !name.ends_with("_button") {
        return None;
    }
    let meta = host.block_states().metadata()?;
    let powered = matches!(state.property(&*meta, "powered"), Ok(Some("true")));
    Some(if lever { Control::Lever { powered } } else { Control::Button })
}

/// One colonist's lever work at iron doors: what it used, and the levers it must flip back.
#[derive(Default)]
struct IronWork {
    tries: HashMap<Pos, (u64, u8)>,
    /// Levers it switched on, with the door each opened.
    restore: Vec<(Pos, Pos)>,
    /// Doors its walker still has ahead.
    held: Vec<Pos>,
}

impl IronWork {
    fn work(&mut self, host: &mut dyn ServerHost, level: LevelRef, at: Vec3, knocks: &[Pos], now: u64) -> Option<Pos> {
        let mut stand = None;
        let eye = [at[0], at[1] + 1.62, at[2]];
        let near = |c: Pos| (0..3).map(|i| (f64::from(c[i]) + 0.5 - eye[i]).powi(2)).sum::<f64>() <= REACH * REACH;
        let held = std::mem::take(&mut self.held);
        self.restore.retain(|&(lever, door)| {
            let beside = (0..3).map(|i| (f64::from(door[i]) + 0.5 - at[i]).powi(2)).sum::<f64>() < 4.0;
            if now != u64::MAX && (held.contains(&door) || beside || knocks.contains(&door)) {
                return true;
            }
            let far = (0..3).map(|i| (f64::from(lever[i]) + 0.5 - eye[i]).powi(2)).sum::<f64>() > 144.0;
            match control_kind(&*host, level, lever) {
                Some(Control::Lever { powered: true }) if near(lever) => {
                    let _ = super::world::use_block(host, level, eye, lever);
                    false
                }
                Some(Control::Lever { powered: true }) => !far && now != u64::MAX,
                _ => false,
            }
        });
        for &door in knocks {
            let (last, uses) = self.tries.get(&door).copied().unwrap_or((now, 0));
            if uses >= GIVE_UP_USES {
                forget_control(door);
                self.tries.remove(&door);
                continue;
            }
            match opener_for(&*host, level, door) {
                Some(Opener::Stand(plate)) => {
                    let on = (at[0] - f64::from(plate[0]) - 0.5).abs() < 0.4 && (at[2] - f64::from(plate[2]) - 0.5).abs() < 0.4 && (at[1] - f64::from(plate[1])).abs() < 1.0;
                    stand = Some(plate);
                    let due = on && now.saturating_sub(last) >= BUTTON_TICKS;
                    self.tries.insert(door, if due { (now, uses + 1) } else { (last, uses) });
                }
                Some(Opener::Use(control)) => {
                    let Some(kind) = control_kind(&*host, level, control) else { continue };
                    let due = !self.tries.contains_key(&door) || (kind == Control::Button && now.saturating_sub(last) >= BUTTON_TICKS);
                    if !due || !near(control) {
                        continue;
                    }
                    if super::world::use_block(host, level, eye, control).is_ok() {
                        if matches!(kind, Control::Lever { powered: false }) && !self.restore.iter().any(|r| r.0 == control) {
                            self.restore.push((control, door));
                        }
                        self.tries.insert(door, (now, uses + 1));
                    }
                }
                None => {}
            }
        }
        self.tries.retain(|d, _| knocks.contains(d));
        stand
    }
}

pub(super) fn reachable(host: &dyn Host, level: LevelRef, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    reachable_with(&|p| cell(host, level, p), at, goal, traversal)
}

fn reachable_with(read: &dyn Fn(Pos) -> Cell, at: Vec3, goal: Pos, traversal: Traversal) -> bool {
    crate::core::pathing::find_with_traversal(read, at, goal, traversal)
        .is_some_and(|path| path.complete && path.nodes.last() == Some(&goal))
}

/// Opens or shuts the door, gate or trapdoor at `p`, both halves of a door.
fn set_open(host: &mut dyn ServerHost, level: LevelRef, p: Pos, open: bool) {
    let want = if open { "true" } else { "false" };
    let half = |host: &dyn Host, p: Pos| {
        let state = level.block_state(host, p)?;
        let meta = host.block_states().metadata()?;
        if state.property(&*meta, "open").ok().flatten()? == want {
            return None;
        }
        Some((state.block(), meta.with(state, "open", want).ok()?))
    };
    let Some((block, state)) = half(&*host, p) else { return };
    let above = [p[0], p[1] + 1, p[2]];
    let upper = half(&*host, above).filter(|(b, _)| *b == block);
    for (p, state) in [(p, Some(state)), (above, upper.map(|u| u.1))] {
        let Some(state) = state else { continue };
        super::world::intend_state(&*host, p, state);
        let _ = level.set_block(host, p, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
    }
}

#[cfg(test)]
mod iron_tests {
    use super::*;

    #[test]
    fn the_closest_lever_and_every_plate_in_the_box_are_found_and_far_ones_are_not() {
        let door = [10, 5, 10];
        let kind = |p: Pos| match p {
            [12, 5, 11] => Some(Control::Button),
            [11, 6, 10] => Some(Control::Lever { powered: false }),
            [9, 5, 10] | [13, 5, 10] => Some(Control::Plate),
            _ => None,
        };
        let found = scan_controls(&kind, door);
        assert_eq!(found.handle, Some([11, 6, 10]));
        assert_eq!(found.plates, vec![[9, 5, 10]]);
        assert!(scan_controls(&|_| None, door).handle.is_none());
    }

    #[test]
    fn only_a_plate_on_the_approach_side_opens_the_way() {
        let door = [10, 5, 10];
        let coming_from_west = [7.5, 5.0, 10.5];
        assert!(plate_on_side(door, [9, 5, 10], coming_from_west));
        assert!(plate_on_side(door, [8, 5, 11], coming_from_west));
        assert!(!plate_on_side(door, [11, 5, 10], coming_from_west));
        assert!(!plate_on_side(door, [10, 5, 11], coming_from_west));
        assert!(plate_on_side(door, [11, 5, 10], [13.5, 5.0, 10.5]));
    }
}
