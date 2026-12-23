use std::cell::RefCell;
use std::ops::ControlFlow;

use mod_api::*;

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
    exit_requested: bool,
    landing_since: Option<u64>,
    started: u64,
    refreshed: u64,
    watch: v::Watch,
    detours: u8,
    detour_until: u64,
    off_rail: u32,
    /// The stock item still to be set down at `entry`; `vehicle` is 0 until then.
    supply: Option<String>,
    /// The item of a vehicle this trip set down, returned when the trip ends.
    placed: Option<ItemStack>,
    /// A boat found on open water after a reload, sailing to shore whatever the colonist's job wants.
    adrift: bool,
}

#[derive(Default)]
struct Nav {
    trips: Vec<Trip>,
    cooldowns: Vec<(LevelRef, u128, u64)>,
}

thread_local! {
    static NAV: RefCell<Nav> = RefCell::new(Nav::default());
}

/// True while the rider sits in a vehicle this module drives; a far new target requests dismount.
pub fn block_walk(level: LevelRef, rider: u128, target: Pos) -> bool {
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        let Some(trip) = nav
            .trips
            .iter_mut()
            .find(|t| t.level == level && t.rider == rider && t.phase != Phase::Approach)
        else {
            return false;
        };
        if !trip.adrift && !follow_goal(trip, target) {
            trip.exit_requested = true;
        }
        true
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
                    && v::same_goal(t.goal, goal)
                    && now.saturating_sub(t.refreshed) <= 1
            })
            .map(|t| t.entry)
    })
}

fn follow_goal(trip: &mut Trip, goal: Pos) -> bool {
    let near = v::same_goal(trip.goal, goal);
    if near {
        trip.goal = goal;
    }
    near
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

/// Vehicles a colonist is already going for or riding.
fn reserved_vehicles(nav: &Nav) -> Vec<u128> {
    nav.trips.iter().map(|t| t.vehicle).filter(|v| *v != 0).collect()
}

fn free_vehicle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    e: EntityRef,
    want: fn(&str) -> bool,
) -> bool {
    let id = super::kind_of(&*host, e);
    if !want(&id) || e.is_alive(&*host) != Some(true) || e.is_vehicle(&*host) != Some(false) {
        return false;
    }
    e.level(&*host) == Some(level)
}

fn plan(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    taken: &[u128],
    stockpiles: &[Pos],
    now: u64,
) -> Option<Trip> {
    let at = rider.position(&*host)?;
    let start = at.map(|c| c.floor() as i32);
    if v::horizontal(at, v::center(request.goal)) < v::MIN_TRIP_BLOCKS {
        return None;
    }
    plan_boat(host, level, rider, request, start, taken, now)
        .or_else(|| plan_cart(host, level, rider, request, at, taken, now))
        .or_else(|| supply_boat(host, level, rider, request, start, stockpiles, now))
        .or_else(|| supply_cart(host, level, rider, request, at, stockpiles, now))
}

fn supply_boat(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    start: Pos,
    stockpiles: &[Pos],
    now: u64,
) -> Option<Trip> {
    let crossing = v::plan_crossing(start, request.goal, |x, z| {
        column(&*host, level, x, z, start[1])
    })?;
    let rider_uuid = rider.uuid(host)?;
    let at = rider.position(&*host)?;
    let item = super::vehicle_stock::fetch(host, level, rider_uuid, at, stockpiles, v::is_boat)?;
    let mut trip = new_trip(
        level,
        rider_uuid,
        0,
        Kind::Boat,
        request.goal,
        crossing.entry,
        crossing.exit,
        Vec::new(),
        now,
    );
    trip.supply = Some(item);
    Some(trip)
}

fn supply_cart(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    request: &RouteRequest,
    at: [f64; 3],
    stockpiles: &[Pos],
    now: u64,
) -> Option<Trip> {
    let here = at.map(|c| c.floor() as i32);
    let cell = v::nearest_rail(here, |p| rail_shape(&*host, level, p).is_some())?;
    let path = rail_route(&*host, level, cell, request, at)?;
    let rider_uuid = rider.uuid(host)?;
    let item = super::vehicle_stock::fetch(host, level, rider_uuid, at, stockpiles, v::is_cart)?;
    let (entry, exit) = (path[0], *path.last()?);
    let mut trip = new_trip(
        level,
        rider_uuid,
        0,
        Kind::Cart,
        request.goal,
        entry,
        exit,
        path,
        now,
    );
    trip.supply = Some(item);
    Some(trip)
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
        exit_requested: false,
        landing_since: None,
        started: now,
        refreshed: now,
        watch: v::Watch::new(v::center(entry), now),
        detours: 0,
        detour_until: 0,
        off_rail: 0,
        supply: None,
        placed: None,
        adrift: false,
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
        |h, e| free_vehicle(h, level, e, v::is_boat),
    );
    let mut free = Vec::new();
    for boat in boats {
        let (Some(at), Some(uuid)) = (boat.position(&*host), boat.uuid(host)) else {
            continue;
        };
        free.push((uuid, v::horizontal(at, v::center(crossing.entry))));
    }
    let uuid = v::nearest_free(free, taken)?;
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
        free_vehicle(h, level, e, v::is_cart)
            && h.minecart(e)
                .is_some_and(|c| c.is_on_rails(&*h) == Some(true))
    });
    let mut free = carts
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
        .collect::<Vec<_>>();
    let uuid = v::nearest_free(free.iter().map(|c| (c.1, c.2)), taken)?;
    let path = free.swap_remove(free.iter().position(|c| c.1 == uuid)?).0;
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
    if safe_at(host, level, rider, v::center(near)) {
        return Some(near);
    }
    find_exit(near, |p| safe_at(host, level, rider, v::center(p)))
}

fn prune_other_levels(nav: &mut Nav, level: LevelRef) {
    nav.trips.retain(|t| t.level == level);
    nav.cooldowns.retain(|(l, _, _)| *l == level);
}

fn begin_landing(trip: &mut Trip, now: u64, failed: bool) {
    if failed {
        trip.failed = true;
    }
    if trip.phase != Phase::Landing {
        trip.phase = Phase::Landing;
        trip.landing_since = Some(now);
    }
}

pub fn reset() {
    NAV.with(|nav| *nav.borrow_mut() = Nav::default());
}

pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    now: u64,
    requests: &[RouteRequest],
    colonists: &[u128],
    stockpiles: &[(u32, Vec<Pos>)],
) {
    NAV.with(|nav| prune_other_levels(&mut nav.borrow_mut(), level));
    adopt_orphans(host, level, now, colonists);
    let mut plans = 0;
    for request in requests {
        let busy = NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            if let Some(t) = nav
                .trips
                .iter_mut()
                .find(|t| t.level == level && t.rider == request.rider)
            {
                if t.adrift {
                    return true;
                }
                if rider_eligible(request.legs, request.hands) && follow_goal(t, request.goal) {
                    t.refreshed = now;
                } else if t.phase == Phase::Ride {
                    t.exit_requested = true;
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
        let taken = NAV.with(|nav| reserved_vehicles(&nav.borrow()));
        let own = stockpiles
            .iter()
            .find(|(colony, _)| *colony == request.colony)
            .map_or(&[][..], |(_, piles)| piles.as_slice());
        let trip = plan(host, level, rider, request, &taken, own, now);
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
        if trip.phase == Phase::Ride && !trip.adrift && now.saturating_sub(trip.refreshed) > 2 {
            trip.exit_requested = true;
        }
        let keep = step(host, trip, now);
        if !keep {
            if let Some(stack) = trip.placed.take() {
                super::vehicle_stock::pick_up(host, trip.level, trip.rider, trip.vehicle, stack);
            }
        }
        keep
    });
    NAV.with(|nav| nav.borrow_mut().trips = trips);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Orphan {
    Ignore,
    ClearTag,
    Land,
}

fn orphan_action(tagged: bool, passenger: Option<bool>, in_vehicle: bool) -> Orphan {
    match (tagged, passenger) {
        (false, _) | (_, None) => Orphan::Ignore,
        (true, Some(true)) if in_vehicle => Orphan::Land,
        _ => Orphan::ClearTag,
    }
}

struct Seat {
    tagged: bool,
    passenger: Option<bool>,
    vehicle: Option<(u128, Kind)>,
    at: Option<[f64; 3]>,
    /// Vehicles set down for this rider and not yet taken back.
    own: Vec<u128>,
    /// The item of the vehicle sat in, when it is one of `own`.
    stack: Option<ItemStack>,
    shore: Option<Pos>,
}

#[derive(Default)]
struct Recovered {
    /// Riders whose ride tag is stale.
    stale: Vec<u128>,
    /// `(rider, vehicle)` pairs set down but left behind.
    strays: Vec<(u128, u128)>,
}

/// Gives each tagged rider with no trip a trip that gets them out, to the shore first when on open water.
fn recover(
    level: LevelRef,
    colonists: &[u128],
    now: u64,
    mut seat: impl FnMut(u128) -> Option<Seat>,
) -> Recovered {
    let mut out = Recovered::default();
    for &rider in colonists {
        let tracked = NAV.with(|nav| {
            nav.borrow()
                .trips
                .iter()
                .any(|t| t.level == level && t.rider == rider)
        });
        if tracked {
            continue;
        }
        let Some(seat) = seat(rider) else {
            continue;
        };
        let reserved = NAV.with(|nav| reserved_vehicles(&nav.borrow()));
        let sat_in = seat.vehicle.map(|v| v.0);
        out.strays.extend(
            seat.own
                .iter()
                .filter(|v| sat_in != Some(**v) && !reserved.contains(v))
                .map(|v| (rider, *v)),
        );
        match orphan_action(seat.tagged, seat.passenger, seat.vehicle.is_some()) {
            Orphan::Ignore => {}
            Orphan::ClearTag => out.stale.push(rider),
            Orphan::Land => {
                let (Some((vehicle, kind)), Some(at)) = (seat.vehicle, seat.at) else {
                    continue;
                };
                let here = at.map(|c| c.floor() as i32);
                let to = seat.shore.unwrap_or(here);
                let mut trip =
                    new_trip(level, rider, vehicle, kind, to, here, to, Vec::new(), now);
                trip.placed = seat.stack;
                if seat.shore.is_some() {
                    trip.phase = Phase::Ride;
                    trip.adrift = true;
                } else {
                    begin_landing(&mut trip, now, true);
                }
                NAV.with(|nav| nav.borrow_mut().trips.push(trip));
            }
        }
    }
    out
}

fn vehicle_kind(id: &str) -> Option<Kind> {
    if v::is_boat(id) {
        Some(Kind::Boat)
    } else if v::is_cart(id) {
        Some(Kind::Cart)
    } else {
        None
    }
}

/// The item of a vehicle entity: the entity and its item share the id.
fn vehicle_item(host: &dyn ServerHost, id: &str) -> Option<ItemStack> {
    vehicle_kind(id)?;
    host.item_key(&Identifier::parse(id).ok()?).map(ItemStack::of)
}

fn seat_of(host: &mut dyn ServerHost, level: LevelRef, rider: u128) -> Option<Seat> {
    let rider = level.entity_by_uuid(&*host, EntityUuid(rider))?;
    let (tagged, own) = rider.tags(&*host).map_or((false, Vec::new()), |tags| {
        let own = tags
            .iter_utf16()
            .filter_map(|t| v::placed_vehicle(&String::from_utf16_lossy(t)))
            .collect();
        (tags.contains(v::RIDE_TAG), own)
    });
    let passenger = rider.is_passenger(&*host);
    let mut stack = None;
    let vehicle = rider.vehicle(&*host).and_then(|ve| {
        let id = super::kind_of(&*host, ve);
        let kind = vehicle_kind(&id)?;
        let uuid = ve.uuid(host)?;
        if own.contains(&uuid) {
            stack = vehicle_item(&*host, &id);
        }
        Some((uuid, kind))
    });
    let at = rider.position(&*host);
    let shore = match (tagged, vehicle, at) {
        (true, Some((_, Kind::Boat)), Some(at)) => {
            let here = at.map(|c| c.floor() as i32);
            let afloat = column(&*host, level, here[0], here[2], here[1]) == Column::Water;
            afloat
                .then(|| v::nearest_shore(here, |x, z| column(&*host, level, x, z, here[1])))
                .flatten()
        }
        _ => None,
    };
    Some(Seat {
        tagged,
        passenger,
        vehicle,
        at,
        own,
        stack,
        shore,
    })
}

/// Recovery covers every loaded camp colonist, whatever the riding rules say.
fn adopt_orphans(host: &mut dyn ServerHost, level: LevelRef, now: u64, colonists: &[u128]) {
    let found = recover(level, colonists, now, |uuid| seat_of(host, level, uuid));
    for rider in found.stale {
        if let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(rider)) {
            let _ = rider.remove_tag(host, v::RIDE_TAG);
        }
    }
    for (rider, vehicle) in found.strays {
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(vehicle)) else {
            continue;
        };
        // A player who borrowed it may have just stepped out: leave it while one is near.
        if entity.position(&*host).is_some_and(|at| player_near(&*host, level, at)) {
            continue;
        }
        let id = super::kind_of(&*host, entity);
        if let Some(stack) = vehicle_item(&*host, &id) {
            super::vehicle_stock::pick_up(host, level, rider, vehicle, stack);
        }
    }
}

/// Blocks within which a player keeps a colonist's empty vehicle from being picked up.
const BORROW_RANGE: f64 = 8.0;

fn player_near(host: &dyn ServerHost, level: LevelRef, at: [f64; 3]) -> bool {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level))
        .filter_map(|p| p.body(host).and_then(|body| body.entity().position(host)))
        .any(|p| within(p, at, BORROW_RANGE))
}

fn within(a: [f64; 3], b: [f64; 3], range: f64) -> bool {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>() <= range * range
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
    safe_at(host, level, rider, at)
}

fn safe_at(host: &dyn Host, level: LevelRef, rider: EntityRef, target: [f64; 3]) -> bool {
    let (Some(position), Some([min, max])) = (rider.position(host), rider.bounding_box(host))
    else {
        return false;
    };
    let bounds = [
        min[0] - position[0] + target[0],
        min[1] - position[1] + target[1],
        min[2] - position[2] + target[2],
        max[0] - position[0] + target[0],
        max[1] - position[1] + target[1],
        max[2] - position[2] + target[2],
    ];
    if bounds.iter().any(|v| !v.is_finite()) {
        return false;
    }
    let floor = target[1].floor() as i32;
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
            }
            let at_floor = super::pathing::cell(host, level, [x, floor, z]);
            let below = super::pathing::cell(host, level, [x, floor - 1, z]);
            if !v::floor_supports(at_floor, below, target[1]) {
                return false;
            }
        }
    }
    level.has_collisions(host, bounds) == Some(false)
}

fn place_rider(
    host: &mut dyn ServerHost,
    level: LevelRef,
    rider: EntityRef,
    near: Pos,
    fallback: Pos,
) {
    let in_water = rider.is_in_water(&*host) == Some(true);
    let safe_here = rider
        .position(&*host)
        .is_some_and(|p| safe_at(&*host, level, rider, p));
    if safe_here && !in_water {
        return;
    }
    let cell = landing_cell(&*host, level, rider, near)
        .or_else(|| landing_cell(&*host, level, rider, fallback))
        .or_else(|| {
            rider
                .position(&*host)
                .and_then(|p| landing_cell(&*host, level, rider, p.map(|c| c.floor() as i32)))
        });
    if let Some(cell) = cell {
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
    end_ride(trip, seated, now);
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

fn end_ride(trip: &mut Trip, seated: bool, now: u64) {
    if trip.phase != Phase::Ride {
        return;
    }
    if trip.exit_requested {
        begin_landing(trip, now, false);
    } else if !seated || now.saturating_sub(trip.started) > v::SAIL_TICKS + v::APPROACH_TICKS {
        begin_landing(trip, now, true);
    }
}

fn approach(
    host: &mut dyn ServerHost,
    trip: &mut Trip,
    rider: EntityRef,
    vehicle: Option<EntityRef>,
    now: u64,
) -> bool {
    let level = trip.level;
    if trip.supply.is_some() {
        return set_down(host, trip, rider, now);
    }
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
    let _ = rider.add_tag(host, v::RIDE_TAG);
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
            begin_landing(trip, now, true);
            return true;
        }
        let _ = rider.remove_tag(host, v::RIDE_TAG);
        return false;
    }
    trip.phase = Phase::Ride;
    trip.started = now;
    trip.refreshed = now;
    trip.watch = v::Watch::new(b, now);
    true
}

/// Walks a rider with a stock vehicle to the entry, then sets the vehicle down there.
fn set_down(host: &mut dyn ServerHost, trip: &mut Trip, rider: EntityRef, now: u64) -> bool {
    let level = trip.level;
    let kept = now.saturating_sub(trip.refreshed) <= 1
        && now.saturating_sub(trip.started) <= v::APPROACH_TICKS
        && rider.is_passenger(&*host) == Some(false);
    let Some(at) = rider.position(&*host) else {
        return false;
    };
    if kept
        && ((at[1] - f64::from(trip.entry[1])).abs() > 3.0
            || v::horizontal(at, v::center(trip.entry)).powi(2) > v::BOARD_BLOCKS_SQ)
    {
        return true;
    }
    let spot = match trip.kind {
        Kind::Boat => v::launch_cell(trip.entry, trip.exit, |p| {
            block_id(&*host, level, p).as_deref() == Some("minecraft:water")
        })
        .map(|p| [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.9, f64::from(p[2]) + 0.5]),
        Kind::Cart => rail_shape(&*host, level, trip.entry).map(|_| {
            let c = v::center(trip.entry);
            [c[0], c[1] + 0.0625, c[2]]
        }),
    };
    let item = trip.supply.take();
    let placed = match (kept, spot, item) {
        (true, Some(spot), Some(item)) => {
            super::vehicle_stock::place(host, level, trip.rider, &item, spot)
        }
        _ => None,
    };
    let Some((vehicle, stack)) = placed else {
        NAV.with(|nav| {
            start_cooldown(
                &mut nav.borrow_mut(),
                level,
                trip.rider,
                now,
                v::COOLDOWN_TICKS,
            )
        });
        return false;
    };
    let _ = rider.add_tag(host, &v::placed_tag(vehicle));
    trip.vehicle = vehicle;
    trip.placed = Some(stack);
    trip.started = now;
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
        begin_landing(trip, now, true);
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
                begin_landing(trip, now, true);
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
        begin_landing(trip, now, false);
        return;
    }
    if trip.watch.stuck(at, now) {
        if trip.kind == Kind::Boat && trip.detours < 2 {
            trip.detours += 1;
            trip.detour_until = now + v::DETOUR_TICKS;
            trip.watch.reset(now);
        } else {
            begin_landing(trip, now, true);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LandingOutcome {
    Wait,
    Landed { spot: Pos },
    Aborted,
}

fn landing_spot(trip: &Trip, rider_at: Option<[f64; 3]>) -> Pos {
    let at = rider_at.unwrap_or(v::center(trip.exit));
    if (trip.failed || trip.exit_requested)
        && v::horizontal(at, v::center(trip.entry)) < v::horizontal(at, v::center(trip.exit))
    {
        trip.entry
    } else {
        trip.exit
    }
}

/// An interrupted or failed ride must not be planned again on the next tick.
fn cool_after_landing(nav: &mut Nav, trip: &Trip, now: u64) {
    if trip.failed || trip.exit_requested {
        start_cooldown(nav, trip.level, trip.rider, now, v::COOLDOWN_TICKS);
    }
}

fn rides_elsewhere(trip: &Trip, passenger: Option<bool>, mounted: Option<u128>) -> bool {
    passenger == Some(true) && mounted.is_some_and(|mounted| mounted != trip.vehicle)
}

fn step_landing(
    trip: &mut Trip,
    now: u64,
    passenger: Option<bool>,
    rider_at: Option<[f64; 3]>,
    safe: bool,
    stop_riding: impl FnOnce() -> Option<bool>,
) -> LandingOutcome {
    let since = *trip.landing_since.get_or_insert(now);
    let timed_out = now.saturating_sub(since) >= v::LANDING_TICKS;
    let spot = landing_spot(trip, rider_at);
    match passenger {
        Some(false) => LandingOutcome::Landed { spot },
        Some(true) => {
            if !timed_out && !safe {
                return LandingOutcome::Wait;
            }
            match stop_riding() {
                Some(false) => LandingOutcome::Landed { spot },
                _ if timed_out => {
                    trip.failed = true;
                    LandingOutcome::Aborted
                }
                _ => LandingOutcome::Wait,
            }
        }
        None => {
            if timed_out {
                trip.failed = true;
                LandingOutcome::Aborted
            } else {
                LandingOutcome::Wait
            }
        }
    }
}

fn land(
    host: &mut dyn ServerHost,
    trip: &mut Trip,
    rider: EntityRef,
    vehicle: Option<EntityRef>,
    now: u64,
) -> bool {
    let level = trip.level;
    let passenger = rider.is_passenger(&*host);
    let actual_vehicle = if passenger == Some(true) {
        rider.vehicle(&*host)
    } else {
        None
    };
    let mounted = actual_vehicle.and_then(|ve| ve.uuid(host));
    if rides_elsewhere(trip, passenger, mounted) {
        let _ = rider.remove_tag(host, v::RIDE_TAG);
        NAV.with(|nav| start_cooldown(&mut nav.borrow_mut(), level, trip.rider, now, v::COOLDOWN_TICKS));
        return false;
    }
    if let Some(vehicle) = vehicle {
        drive(host, vehicle, [0.0; 3], None);
    }
    let rider_at = rider.position(&*host);
    let safe = actual_vehicle.is_some_and(|ve| safe_dismount(&*host, level, rider, ve));
    let outcome = step_landing(
        trip,
        now,
        passenger,
        rider_at,
        safe,
        || {
            if rider.stop_riding(host) {
                rider.is_passenger(&*host)
            } else {
                None
            }
        },
    );
    match outcome {
        LandingOutcome::Wait => true,
        LandingOutcome::Landed { spot } => {
            let _ = rider.remove_tag(host, v::RIDE_TAG);
            let other = if spot == trip.entry {
                trip.exit
            } else {
                trip.entry
            };
            place_rider(host, level, rider, spot, other);
            NAV.with(|nav| cool_after_landing(&mut nav.borrow_mut(), trip, now));
            false
        }
        LandingOutcome::Aborted => {
            NAV.with(|nav| {
                start_cooldown(
                    &mut nav.borrow_mut(),
                    level,
                    trip.rider,
                    now,
                    v::COOLDOWN_TICKS,
                )
            });
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_keeps_a_borrowed_vehicle_only_from_close_by() {
        assert!(within([0.0, 64.0, 0.0], [5.0, 64.0, 5.0], BORROW_RANGE));
        assert!(!within([0.0, 64.0, 0.0], [6.0, 64.0, 6.0], BORROW_RANGE));
    }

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
        assert!(!block_walk(level, 1, [40, 64, 0]));
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Approach)));
        assert!(!block_walk(level, 1, [40, 64, 0]));
        NAV.with(|nav| nav.borrow_mut().trips[0].phase = Phase::Ride);
        assert!(block_walk(level, 1, [40, 64, 0]));
        assert!(!block_walk(level, 2, [40, 64, 0]));
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
    }

    #[test]
    fn approach_redirects_only_for_the_same_goal_and_a_fresh_request() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        NAV.with(|nav| *nav.borrow_mut() = Nav::default());
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Approach)));
        assert_eq!(approach_target(level, 1, [40, 64, 0], 1), Some([9, 64, 0]));
        assert_eq!(approach_target(level, 1, [41, 64, 0], 1), Some([9, 64, 0]));
        assert_eq!(approach_target(level, 1, [60, 64, 0], 1), None);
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

    #[test]
    fn stuck_landing_times_out_and_lands() {
        let mut t = trip(Phase::Ride);
        begin_landing(&mut t, 100, true);
        let water = Some([12.5, 63.0, 0.5]);
        let early = step_landing(&mut t, 100 + v::LANDING_TICKS - 1, Some(true), water, false, || {
            panic!("dismounted before the deadline")
        });
        assert_eq!(early, LandingOutcome::Wait);
        let due = step_landing(&mut t, 100 + v::LANDING_TICKS, Some(true), water, false, || Some(false));
        assert_eq!(due, LandingOutcome::Landed { spot: [9, 64, 0] });
    }

    #[test]
    fn landing_that_cannot_dismount_still_ends() {
        let mut t = trip(Phase::Ride);
        begin_landing(&mut t, 0, false);
        let out = step_landing(&mut t, v::LANDING_TICKS, Some(true), None, false, || None);
        assert_eq!(out, LandingOutcome::Aborted);
        assert!(t.failed);
    }

    #[test]
    fn only_a_tagged_rider_is_taken_over_after_a_reload() {
        assert_eq!(orphan_action(false, Some(true), true), Orphan::Ignore);
        assert_eq!(orphan_action(true, Some(true), true), Orphan::Land);
        assert_eq!(orphan_action(true, Some(false), false), Orphan::ClearTag);
        assert_eq!(orphan_action(true, Some(true), false), Orphan::ClearTag);
        assert_eq!(orphan_action(true, None, false), Orphan::Ignore);
    }

    fn seated(tagged: bool) -> Seat {
        Seat {
            tagged,
            passenger: Some(true),
            vehicle: Some((2, Kind::Boat)),
            at: Some([12.5, 63.0, 0.5]),
            own: Vec::new(),
            stack: None,
            shore: None,
        }
    }

    #[test]
    fn a_tagged_rider_is_landed_and_walks_again_with_the_rule_off() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        assert!(recover(level, &[1], 100, |_| Some(seated(true))).stale.is_empty());
        assert!(block_walk(level, 1, [40, 64, 0]));
        let mut trip = NAV.with(|nav| nav.borrow_mut().trips.remove(0));
        assert_eq!(trip.phase, Phase::Landing);
        let out = step_landing(&mut trip, 101, Some(true), None, true, || Some(false));
        assert!(matches!(out, LandingOutcome::Landed { .. }));
        assert!(!block_walk(level, 1, [40, 64, 0]));
        reset();
    }

    #[test]
    fn an_untagged_rider_is_left_in_the_vehicle() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        assert!(recover(level, &[1], 100, |_| Some(seated(false))).stale.is_empty());
        assert!(NAV.with(|nav| nav.borrow().trips.is_empty()));
        assert!(!block_walk(level, 1, [40, 64, 0]));
        reset();
    }

    #[test]
    fn a_rider_is_adopted_once_and_a_stale_tag_is_reported() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        recover(level, &[1], 100, |_| Some(seated(true)));
        recover(level, &[1], 101, |_| panic!("a tracked rider is not inspected"));
        assert_eq!(NAV.with(|nav| nav.borrow().trips.len()), 1);
        let stale = recover(level, &[3], 102, |_| {
            Some(Seat {
                passenger: Some(false),
                vehicle: None,
                ..seated(true)
            })
        });
        assert_eq!(stale.stale, vec![3]);
        reset();
    }

    #[test]
    fn a_rider_moved_to_another_vehicle_is_not_ours_to_dismount() {
        let t = trip(Phase::Landing);
        assert!(rides_elsewhere(&t, Some(true), Some(t.vehicle + 1)));
        assert!(!rides_elsewhere(&t, Some(true), Some(t.vehicle)));
        assert!(!rides_elsewhere(&t, Some(false), None));
        assert!(!rides_elsewhere(&t, Some(true), None));
    }

    #[test]
    fn a_vehicle_a_colonist_goes_for_is_reserved_until_the_trip_ends() {
        let mut nav = Nav::default();
        nav.trips.push(trip(Phase::Approach));
        let boats = [(2, 0.5), (9, 4.0)];
        assert_eq!(v::nearest_free(boats, &reserved_vehicles(&nav)), Some(9));
        assert_eq!(v::nearest_free([(2, 0.5)], &reserved_vehicles(&nav)), None);
        nav.trips[0].vehicle = 0;
        assert!(reserved_vehicles(&nav).is_empty());
        nav.trips.clear();
        assert_eq!(v::nearest_free(boats, &reserved_vehicles(&nav)), Some(2));
    }

    fn stack() -> ItemStack {
        use mod_api::prelude::ItemsHost;
        let mut host = mod_api::testing::FakeHost::new();
        let id = Identifier::parse("minecraft:oak_boat").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        ItemStack::of(host.item_key(&id).unwrap())
    }

    #[test]
    fn a_rider_found_on_open_water_sails_to_shore_whatever_its_job_wants() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        let item = stack();
        recover(level, &[1], 100, |_| {
            Some(Seat { own: vec![2], stack: Some(item.clone()), shore: Some([21, 64, 0]), ..seated(true) })
        });
        assert!(block_walk(level, 1, [-200, 64, 0]));
        NAV.with(|nav| {
            let t = &mut nav.borrow_mut().trips[0];
            assert_eq!((t.phase, t.exit, t.adrift), (Phase::Ride, [21, 64, 0], true));
            assert!(!t.exit_requested);
            assert!(t.placed.is_some(), "the boat is still the colony's to take back");
            end_ride(t, true, 101);
            assert_eq!(t.phase, Phase::Ride);
        });
        reset();
    }

    #[test]
    fn a_placed_vehicle_left_empty_is_reported_unless_a_trip_has_it() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        let walking = |own: u128| Some(Seat { tagged: false, passenger: Some(false), vehicle: None, own: vec![own], ..seated(false) });
        assert_eq!(recover(level, &[5], 100, |_| walking(7)).strays, vec![(5, 7)]);
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Approach)));
        assert!(recover(level, &[5], 101, |_| walking(2)).strays.is_empty());
        let sitting = Seat { own: vec![2], ..seated(true) };
        reset();
        let mut sitting = Some(sitting);
        assert!(recover(level, &[5], 102, |_| sitting.take()).strays.is_empty());
        reset();
    }

    #[test]
    fn a_new_goal_ends_the_ride() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Ride)));
        assert!(block_walk(level, 1, [40, 64, 0]));
        NAV.with(|nav| {
            let t = &mut nav.borrow_mut().trips[0];
            end_ride(t, true, 5);
            assert_eq!(t.phase, Phase::Ride);
        });
        assert!(block_walk(level, 1, [-20, 64, 0]));
        NAV.with(|nav| {
            let t = &mut nav.borrow_mut().trips[0];
            end_ride(t, true, 6);
            assert_eq!(t.phase, Phase::Landing);
            assert!(!t.failed);
        });
        reset();
    }

    #[test]
    fn a_chased_goal_keeps_the_ride_and_a_real_exit_blocks_reboarding() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        reset();
        NAV.with(|nav| nav.borrow_mut().trips.push(trip(Phase::Ride)));
        for step in 1..=40 {
            assert!(block_walk(level, 1, [40 + step, 64, 0]));
            NAV.with(|nav| {
                let t = &mut nav.borrow_mut().trips[0];
                end_ride(t, true, step as u64);
                assert_eq!(t.phase, Phase::Ride);
            });
        }
        assert!(block_walk(level, 1, [-20, 64, 0]));
        NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            end_ride(&mut nav.trips[0], true, 41);
            assert_eq!(nav.trips[0].phase, Phase::Landing);
            let done = nav.trips.remove(0);
            cool_after_landing(&mut nav, &done, 50);
            assert!(cooling(&nav, level, 1, 51));
            assert!(!cooling(&nav, level, 1, 50 + v::COOLDOWN_TICKS));
        });
        reset();
    }

    #[test]
    fn trips_and_cooldowns_of_another_level_are_dropped() {
        let old = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let new = LevelRef::new(WorldEpoch::new(2), DimensionKey::OVERWORLD);
        let mut nav = Nav::default();
        nav.trips.push(trip(Phase::Ride));
        start_cooldown(&mut nav, old, 1, 0, 100);
        prune_other_levels(&mut nav, new);
        assert!(nav.trips.is_empty() && nav.cooldowns.is_empty());
    }
}
