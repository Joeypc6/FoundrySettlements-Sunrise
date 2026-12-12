use std::cell::RefCell;
use std::ops::ControlFlow;

use mod_api::*;

use super::animals::horse::safe_cell;
use super::horse_nav::RouteRequest;
use crate::core::Pos;
use crate::core::animals::horse::{find_exit, rider_eligible};
use crate::core::vehicle::{self as v, Column, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Approach,
    Ride,
    Landing,
}

struct Trip {
    level: LevelRef,
    rider: u128,
    vehicle: u128,
    kind: Kind,
    goal: Pos,
    entry: Pos,
    exit: Pos,
    path: Vec<Pos>,
    cursor: usize,
    phase: Phase,
    failed: bool,
    started: u64,
    refreshed: u64,
    watch: v::Watch,
    detours: u8,
    detour_until: u64,
    off_rail: u32,
}

#[derive(Default)]
struct Nav {
    trips: Vec<Trip>,
    cooldowns: Vec<(LevelRef, u128, u64)>,
}

thread_local! {
    static NAV: RefCell<Nav> = RefCell::new(Nav::default());
}

/// True while the rider sits in a vehicle this module drives, so the walker leaves it alone.
pub fn block_walk(level: LevelRef, rider: u128) -> bool {
    NAV.with(|nav| {
        nav.borrow()
            .trips
            .iter()
            .any(|t| t.level == level && t.rider == rider && t.phase != Phase::Approach)
    })
}

/// Where the rider walks first: the shore cell beside the boat, or the rail cell of the cart.
pub fn approach_target(level: LevelRef, rider: u128, goal: Pos, now: u64) -> Option<Pos> {
    NAV.with(|nav| {
        nav.borrow()
            .trips
            .iter()
            .find(|t| {
                t.level == level
                    && t.rider == rider
                    && t.phase == Phase::Approach
                    && t.goal == goal
                    && now.saturating_sub(t.refreshed) <= 1
            })
            .map(|t| t.entry)
    })
}

fn cooling(nav: &Nav, level: LevelRef, rider: u128, now: u64) -> bool {
    let until = nav
        .cooldowns
        .iter()
        .find(|(l, r, _)| *l == level && *r == rider)
        .map(|c| c.2);
    v::cooling_down(until, now)
}

fn start_cooldown(nav: &mut Nav, level: LevelRef, rider: u128, now: u64, ticks: u64) {
    nav.cooldowns
        .retain(|(l, r, until)| *until > now && (*l != level || *r != rider));
    nav.cooldowns.push((level, rider, now + ticks));
}

fn block_id(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let state = level.block_state(host, p)?;
    state.block().id(host).map(str::to_owned)
}

fn rail_shape(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let state = level.block_state(host, p)?;
    if !v::is_rail(state.block().id(host)?) {
        return None;
    }
    let meta = host.block_states().metadata()?;
    state
        .property(&*meta, "shape")
        .ok()
        .flatten()
        .map(str::to_owned)
}

fn column(host: &dyn Host, level: LevelRef, x: i32, z: i32, hint: i32) -> Column {
    for y in (hint - 6..=hint + 3).rev() {
        let p = [x, y, z];
        if !level.is_loaded(host, p) {
            return Column::Unknown;
        }
        let Some(state) = level.block_state(host, p) else {
            return Column::Unknown;
        };
        let Some(id) = state.block().id(host) else {
            return Column::Unknown;
        };
        if id == "minecraft:water" {
            return Column::Water;
        }
        if host.block_states().collision_is_full_block(state) == Some(true) {
            return Column::Land(y + 1);
        }
    }
    Column::Unknown
}

fn nearby(
    host: &mut dyn ServerHost,
    level: LevelRef,
    around: [f64; 3],
    reach: [f64; 3],
    mut keep: impl FnMut(&mut dyn ServerHost, EntityRef) -> bool,
) -> Vec<EntityRef> {
    let min = [
        around[0] - reach[0],
        around[1] - reach[1],
        around[2] - reach[2],
    ];
    let max = [
        around[0] + reach[0],
        around[1] + reach[1],
        around[2] + reach[2],
    ];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        found.push(e);
        if found.len() >= 64 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    found.retain(|e| keep(host, *e));
    found
}

fn free_vehicle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    e: EntityRef,
    want: fn(&str) -> bool,
    taken: &[u128],
) -> bool {
    let id = super::kind_of(&*host, e);
    if !want(&id) || e.is_alive(&*host) != Some(true) || e.is_vehicle(&*host) != Some(false) {
        return false;
    }
    e.level(&*host) == Some(level) && e.uuid(host).is_some_and(|u| !taken.contains(&u))
}

fn plan(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    taken: &[u128],
    now: u64,
) -> Option<Trip> {
    let at = rider.position(&*host)?;
    let start = at.map(|c| c.floor() as i32);
    if v::horizontal(at, v::center(request.goal)) < v::MIN_TRIP_BLOCKS {
        return None;
    }
    plan_boat(host, level, rider, request, start, taken, now)
        .or_else(|| plan_cart(host, level, rider, request, at, taken, now))
}

fn new_trip(
    level: LevelRef,
    rider: u128,
    vehicle: u128,
    kind: Kind,
    goal: Pos,
    entry: Pos,
    exit: Pos,
    path: Vec<Pos>,
    now: u64,
) -> Trip {
    Trip {
        level,
        rider,
        vehicle,
        kind,
        goal,
        entry,
        exit,
        path,
        cursor: 0,
        phase: Phase::Approach,
        failed: false,
        started: now,
        refreshed: now,
        watch: v::Watch::new(v::center(entry), now),
        detours: 0,
        detour_until: 0,
        off_rail: 0,
    }
}

fn plan_boat(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    start: Pos,
    taken: &[u128],
    now: u64,
) -> Option<Trip> {
    let crossing = v::plan_crossing(start, request.goal, |x, z| {
        column(&*host, level, x, z, start[1])
    })?;
    let rider_uuid = rider.uuid(host)?;
    let boats = nearby(
        host,
        level,
        v::center(crossing.entry),
        [3.0, 3.0, 3.0],
        |h, e| free_vehicle(h, level, e, v::is_boat, taken),
    );
    let free = boats
        .into_iter()
        .filter_map(|e| Some((e, e.position(&*host)?)))
        .min_by(|a, b| {
            v::horizontal(a.1, v::center(crossing.entry))
                .total_cmp(&v::horizontal(b.1, v::center(crossing.entry)))
        })
        .and_then(|boat| boat.0.uuid(host));
    let uuid = free?;
    Some(new_trip(
        level,
        rider_uuid,
        uuid,
        Kind::Boat,
        request.goal,
        crossing.entry,
        crossing.exit,
        Vec::new(),
        now,
    ))
}

fn rail_route(
    host: &dyn ServerHost,
    level: LevelRef,
    cell: Pos,
    request: &RouteRequest,
    from: [f64; 3],
) -> Option<Vec<Pos>> {
    let path = v::trace_rails(cell, request.goal, |p| rail_shape(host, level, p))?;
    v::rail_route_worth(&path, from, request.goal).then_some(path)
}

fn plan_cart(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    at: [f64; 3],
    taken: &[u128],
    now: u64,
) -> Option<Trip> {
    let rider_uuid = rider.uuid(host)?;
    let carts = nearby(host, level, at, [6.0, 3.0, 6.0], |h, e| {
        free_vehicle(h, level, e, v::is_cart, taken)
            && h.minecart(e)
                .is_some_and(|c| c.is_on_rails(&*h) == Some(true))
    });
    let free = carts
        .into_iter()
        .filter_map(|e| {
            let position = e.position(&*host)?;
            let path = rail_route(
                &*host,
                level,
                position.map(|c| c.floor() as i32),
                request,
                at,
            )?;
            Some((path, e.uuid(host)?, v::horizontal(position, at)))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(path, uuid, _)| (path, uuid));
    let (path, uuid) = free?;
    let (entry, exit) = (path[0], *path.last()?);
    Some(new_trip(
        level,
        rider_uuid,
        uuid,
        Kind::Cart,
        request.goal,
        entry,
        exit,
        path,
        now,
    ))
}

fn landing_cell(host: &dyn Host, level: LevelRef, rider: EntityRef, near: Pos) -> Option<Pos> {
    if safe_cell(host, level, rider, near) {
        return Some(near);
    }
    find_exit(near, |p| safe_cell(host, level, rider, p))
}

pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    now: u64,
    requests: &[RouteRequest],
) {
    release_orphans(host, level, now, requests);
    let mut plans = 0;
    for request in requests {
        let busy = NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            if let Some(t) = nav
                .trips
                .iter_mut()
                .find(|t| t.level == level && t.rider == request.rider)
            {
                if t.goal == request.goal {
                    t.refreshed = now;
                }
                return true;
            }
            cooling(&nav, level, request.rider, now)
        });
        if busy || plans >= v::PLANS_PER_TICK || !rider_eligible(request.legs, request.hands) {
            continue;
        }
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(request.rider)) else {
            continue;
        };
        if rider.is_alive(&*host) != Some(true)
            || rider.is_passenger(&*host) != Some(false)
            || rider.level(&*host) != Some(level)
        {
            continue;
        }
        plans += 1;
        let taken = NAV.with(|nav| {
            nav.borrow()
                .trips
                .iter()
                .map(|t| t.vehicle)
                .collect::<Vec<_>>()
        });
        let trip = plan(host, level, rider, request, &taken, now);
        NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            match trip {
                Some(trip) => nav.trips.push(trip),
                None => start_cooldown(&mut nav, level, request.rider, now, v::NO_PLAN_TICKS),
            }
        });
    }
    let mut trips = NAV.with(|nav| std::mem::take(&mut nav.borrow_mut().trips));
    trips.retain_mut(|trip| {
        if trip.level != level || step(host, trip, now) {
            return true;
        }
        false
    });
    NAV.with(|nav| nav.borrow_mut().trips = trips);
}

/// A rider left seated in a boat or cart after a reload has no trip: help it out before it stays frozen.
fn release_orphans(
    host: &mut dyn ServerHost,
    level: LevelRef,
    now: u64,
    requests: &[RouteRequest],
) {
    for request in requests {
        let tracked = NAV.with(|nav| {
            nav.borrow()
                .trips
                .iter()
                .any(|t| t.level == level && t.rider == request.rider)
        });
        if tracked {
            continue;
        }
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(request.rider)) else {
            continue;
        };
        if rider.is_passenger(&*host) != Some(true) {
            continue;
        }
        let Some(vehicle) = rider.vehicle(&*host) else {
            continue;
        };
        let id = super::kind_of(&*host, vehicle);
        if !v::is_boat(&id) && !v::is_cart(&id) {
            continue;
        }
        drive(host, vehicle, [0.0; 3], None);
        if !safe_dismount(host, level, rider, vehicle) || !rider.stop_riding(host) {
            continue;
        }
        let near = rider.position(&*host).map(|p| p.map(|c| c.floor() as i32));
        place_rider(host, level, rider, near);
        NAV.with(|nav| {
            start_cooldown(
                &mut nav.borrow_mut(),
                level,
                request.rider,
                now,
                v::COOLDOWN_TICKS,
            )
        });
    }
}

fn safe_dismount(
    host: &dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    vehicle: EntityRef,
) -> bool {
    let Some(living) = host.living(rider) else {
        return false;
    };
    let Some(at) = vehicle.dismount_location(host, living) else {
        return false;
    };
    let (Some(position), Some([min, max])) = (rider.position(host), rider.bounding_box(host))
    else {
        return false;
    };
    let bounds = [
        min[0] - position[0] + at[0],
        min[1] - position[1] + at[1],
        min[2] - position[2] + at[2],
        max[0] - position[0] + at[0],
        max[1] - position[1] + at[1],
        max[2] - position[2] + at[2],
    ];
    if bounds.iter().any(|v| !v.is_finite()) {
        return false;
    }
    let floor = at[1].floor() as i32;
    for x in (bounds[0].floor() as i32)..=(bounds[3].floor() as i32) {
        for z in (bounds[2].floor() as i32)..=(bounds[5].floor() as i32) {
            for y in (bounds[1].floor() as i32 - 1)..=(bounds[4].floor() as i32) {
                let p = [x, y, z];
                if !level.is_loaded(host, p)
                    || !level.fluid_state(host, p).is_some_and(|f| f.is_empty())
                {
                    return false;
                }
                let Some(state) = level.block_state(host, p) else {
                    return false;
                };
                let Some(id) = state.block().id(host) else {
                    return false;
                };
                if matches!(
                    id,
                    "minecraft:lava"
                        | "minecraft:fire"
                        | "minecraft:soul_fire"
                        | "minecraft:water"
                        | "minecraft:bubble_column"
                        | "minecraft:campfire"
                        | "minecraft:soul_campfire"
                ) {
                    return false;
                }
                if y == floor - 1
                    && host.block_states().collision_is_full_block(state) != Some(true)
                {
                    return false;
                }
            }
        }
    }
    level.has_collisions(host, bounds) == Some(false)
}

fn place_rider(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, near: Option<Pos>) {
    let Some(near) = near else { return };
    let in_water = rider.is_in_water(&*host) == Some(true);
    let safe_here = rider
        .position(&*host)
        .is_some_and(|p| safe_cell(&*host, level, rider, p.map(|c| c.floor() as i32)));
    if safe_here && !in_water {
        return;
    }
    if let Some(cell) = landing_cell(&*host, level, rider, near) {
        let _ = rider.teleport_to(host, v::center(cell), None);
    }
}

/// One tick of a trip; false once it is over and can be dropped.
fn step(host: &mut dyn ServerHost, trip: &mut Trip, now: u64) -> bool {
    let level = trip.level;
    let rider = level
        .entity_by_uuid(&*host, EntityUuid(trip.rider))
        .filter(|r| r.is_alive(&*host) == Some(true));
    let vehicle = level
        .entity_by_uuid(&*host, EntityUuid(trip.vehicle))
        .filter(|e| e.is_alive(&*host) == Some(true));
    let Some(rider) = rider else {
        if let Some(vehicle) = vehicle {
            drive(host, vehicle, [0.0; 3], None);
        }
        return false;
    };
    if trip.phase == Phase::Approach {
        return approach(host, trip, rider, vehicle, now);
    }
    let seated = vehicle.is_some_and(|ve| rider.vehicle(&*host) == Some(ve));
    if trip.phase == Phase::Ride
        && (!seated || now.saturating_sub(trip.started) > v::SAIL_TICKS + v::APPROACH_TICKS)
    {
        trip.failed = true;
        trip.phase = Phase::Landing;
    }
    if trip.phase == Phase::Ride {
        if let Some(vehicle) = vehicle {
            ride(host, trip, rider, vehicle, now);
        }
    }
    if trip.phase == Phase::Landing {
        return land(host, trip, rider, vehicle, now);
    }
    true
}

fn approach(
    host: &mut dyn ServerHost,
    trip: &mut Trip,
    rider: EntityRef,
    vehicle: Option<EntityRef>,
    now: u64,
) -> bool {
    let level = trip.level;
    let Some(vehicle) = vehicle else {
        return false;
    };
    let waited = now.saturating_sub(trip.started) > v::APPROACH_TICKS;
    let kept = now.saturating_sub(trip.refreshed) <= 1
        && vehicle.is_vehicle(&*host) == Some(false)
        && rider.is_passenger(&*host) == Some(false);
    if waited || !kept {
        NAV.with(|nav| {
            start_cooldown(
                &mut nav.borrow_mut(),
                level,
                trip.rider,
                now,
                if waited {
                    v::COOLDOWN_TICKS
                } else {
                    v::NO_PLAN_TICKS
                },
            )
        });
        return false;
    }
    let (Some(a), Some(b)) = (rider.position(&*host), vehicle.position(&*host)) else {
        return false;
    };
    let close = (a[1] - b[1]).abs() <= 3.0 && v::horizontal(a, b).powi(2) <= v::BOARD_BLOCKS_SQ;
    if !close {
        return true;
    }
    let boarded =
        rider.start_riding(host, vehicle, false).is_ok() && rider.vehicle(&*host) == Some(vehicle);
    if !boarded {
        NAV.with(|nav| {
            start_cooldown(
                &mut nav.borrow_mut(),
                level,
                trip.rider,
                now,
                v::COOLDOWN_TICKS,
            )
        });
        if rider.is_passenger(&*host) == Some(true) {
            trip.failed = true;
            trip.phase = Phase::Landing;
            return true;
        }
        return false;
    }
    trip.phase = Phase::Ride;
    trip.started = now;
    trip.watch = v::Watch::new(b, now);
    true
}

fn ride(
    host: &mut dyn ServerHost,
    trip: &mut Trip,
    rider: EntityRef,
    vehicle: EntityRef,
    now: u64,
) {
    if let Some(mob) = host.mob(rider) {
        mob.stop(host);
    }
    let Some(at) = vehicle.position(&*host) else {
        trip.failed = true;
        trip.phase = Phase::Landing;
        return;
    };
    let (target, cap) = match trip.kind {
        Kind::Boat => (v::center(trip.exit), v::BOAT_SPEED),
        Kind::Cart => {
            let cart = host.minecart(vehicle);
            if cart.and_then(|c| c.is_on_rails(&*host)) == Some(true) {
                trip.off_rail = 0;
            } else {
                trip.off_rail += 1;
            }
            if trip.off_rail >= v::OFF_RAIL_TICKS {
                trip.failed = true;
                trip.phase = Phase::Landing;
                return;
            }
            trip.cursor = v::path_cursor(&trip.path, trip.cursor, at);
            let ahead = (trip.cursor + 3).min(trip.path.len() - 1);
            let speed = v::cart_cap(
                cart.and_then(|c| c.max_speed(&*host)),
                vehicle.is_in_water(&*host) == Some(true),
            );
            (v::center(trip.path[ahead]), speed)
        }
    };
    let arrived = match trip.kind {
        Kind::Boat => v::horizontal(at, v::center(trip.exit)) <= v::ARRIVE_BLOCKS,
        Kind::Cart => {
            trip.cursor + 1 >= trip.path.len()
                || v::horizontal(at, v::center(trip.exit)) <= v::ARRIVE_BLOCKS
        }
    };
    if arrived {
        trip.phase = Phase::Landing;
        return;
    }
    if trip.watch.stuck(at, now) {
        if trip.kind == Kind::Boat && trip.detours < 2 {
            trip.detours += 1;
            trip.detour_until = now + v::DETOUR_TICKS;
            trip.watch.reset(now);
        } else {
            trip.failed = true;
            trip.phase = Phase::Landing;
            return;
        }
    }
    let target = if now < trip.detour_until {
        v::detour_point(at, target, if trip.detours % 2 == 1 { 1.0 } else { -1.0 })
    } else {
        target
    };
    let (wish, yaw) = v::steer(at, target, 0.0, cap);
    let now_velocity = vehicle.delta_movement(&*host).unwrap_or([0.0; 3]);
    match trip.kind {
        Kind::Boat => {
            let ahead = [at[0] + wish[0] * 5.0, at[2] + wish[2] * 5.0];
            let open = column(
                &*host,
                trip.level,
                ahead[0].floor() as i32,
                ahead[1].floor() as i32,
                at[1].floor() as i32,
            ) == Column::Water;
            let wish = if open { wish } else { [0.0; 3] };
            let velocity = v::accelerate(now_velocity, wish, v::BOAT_ACCEL);
            drive(host, vehicle, velocity, Some(yaw));
        }
        Kind::Cart => {
            let ahead = trip.path[(trip.cursor + 3).min(trip.path.len() - 1)];
            let offset = at[1] - f64::from(trip.path[trip.cursor][1]);
            let rise = (f64::from(ahead[1]) + offset - at[1]).clamp(-cap, cap);
            let (wish, _) = v::steer(at, target, rise, cap);
            drive(host, vehicle, wish, None);
        }
    }
}

/// Sets the vehicle's velocity (and facing) and tells the clients that track it.
fn drive(host: &mut dyn ServerHost, vehicle: EntityRef, velocity: [f64; 3], yaw: Option<f32>) {
    if vehicle.set_delta_movement(host, velocity).is_err() {
        return;
    }
    if let Some(yaw) = yaw {
        let _ = vehicle.set_rotation(host, yaw, 0.0);
    }
    let _ = vehicle.sync_velocity(host);
}

fn land(
    host: &mut dyn ServerHost,
    trip: &mut Trip,
    rider: EntityRef,
    vehicle: Option<EntityRef>,
    now: u64,
) -> bool {
    let level = trip.level;
    if let Some(vehicle) = vehicle {
        drive(host, vehicle, [0.0; 3], None);
    }
    if rider.is_passenger(&*host) == Some(true) {
        let Some(actual_vehicle) = rider.vehicle(&*host) else {
            return true;
        };
        if !safe_dismount(host, level, rider, actual_vehicle) || !rider.stop_riding(host) {
            return true;
        }
        if rider.is_passenger(&*host) != Some(false) {
            return true;
        }
    }
    if rider.is_passenger(&*host) != Some(false) {
        return true;
    }
    let at = rider.position(&*host).unwrap_or(v::center(trip.exit));
    let spot = if trip.failed
        && v::horizontal(at, v::center(trip.entry)) < v::horizontal(at, v::center(trip.exit))
    {
        trip.entry
    } else {
        trip.exit
    };
    place_rider(host, level, rider, Some(spot));
    if trip.failed {
        NAV.with(|nav| {
            start_cooldown(
                &mut nav.borrow_mut(),
                level,
                trip.rider,
                now,
                v::COOLDOWN_TICKS,
            )
        });
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip(phase: Phase) -> Trip {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let mut t = new_trip(
            level,
            1,
            2,
            Kind::Boat,
            [40, 64, 0],
            [9, 64, 0],
            [21, 64, 0],
            Vec::new(),
            0,
        );
        t.phase = phase;
        t
    }

    #[test]
    fn only_a_riding_or_landing_rider_blocks_walking() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
        assert!(!block_walk(level, 1));
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Approach)));
        assert!(!block_walk(level, 1));
        NAV.with(|nav| nav.borrow_mut().trips[0].phase = Phase::Ride);
        assert!(block_walk(level, 1));
        assert!(!block_walk(level, 2));
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
    }

    #[test]
    fn approach_redirects_only_for_the_same_goal_and_a_fresh_request() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Approach)));
        assert_eq!(approach_target(level, 1, [40, 64, 0], 1), Some([9, 64, 0]));
        assert_eq!(approach_target(level, 1, [41, 64, 0], 1), None);
        assert_eq!(approach_target(level, 1, [40, 64, 0], 5), None);
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
    }

    #[test]
    fn cooldowns_apply_to_one_rider_and_expire() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let mut nav = Nav::default();
        start_cooldown(&mut nav, level, 1, 10, 100);
        assert!(cooling(&nav, level, 1, 109));
        assert!(!cooling(&nav, level, 1, 110));
        assert!(!cooling(&nav, level, 2, 20));
    }
}
