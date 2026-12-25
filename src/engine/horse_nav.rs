use std::cell::RefCell;

use mod_api::*;

use crate::core::Pos;
use super::animals::horse::{ExitOutcome, HorseTrips, MountOutcome, OwnedStop, Progress, ProgressStatus, Steering};
use super::animals::horse_recovery::{self, Observation, RecoveryRecord};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RouteRequest {
    pub(super) rider: u128,
    pub(super) colony: u32,
    pub(super) goal: Pos,
    pub(super) legs: u8,
    pub(super) hands: u8,
    pub(super) traversal: crate::core::pathing::Traversal,
}

#[derive(Default)]
struct CampRequests {
    enabled: bool,
    horse: bool,
    vehicles: bool,
    ready_horse: bool,
    ready_vehicles: bool,
    goals: Vec<(u128, Pos)>,
    ready: Vec<RouteRequest>,
    colonists: Vec<u128>,
    stockpiles: Vec<(u32, Vec<Pos>)>,
}

thread_local! {
    static REQUESTS: RefCell<CampRequests> = RefCell::new(CampRequests::default());
}

pub fn begin_camp(horse: bool, vehicles: bool) {
    REQUESTS.with(|requests| {
        let mut requests = requests.borrow_mut();
        requests.enabled = horse || vehicles;
        requests.horse = horse;
        requests.vehicles = vehicles;
        requests.goals.clear();
    });
}

pub fn request_route(rider: u128, goal: Pos) {
    REQUESTS.with(|requests| {
        let mut requests = requests.borrow_mut();
        if !requests.enabled { return; }
        if let Some((_, existing)) = requests.goals.iter_mut().find(|(id, _)| *id == rider) { *existing = goal; }
        else { requests.goals.push((rider, goal)); }
    });
}

pub fn finish_camp(camp: &crate::core::camp::Camp) {
    REQUESTS.with(|requests| {
        let mut requests = requests.borrow_mut();
        let goals = std::mem::take(&mut requests.goals);
        requests.enabled = false;
        requests.ready_horse = requests.horse;
        requests.ready_vehicles = requests.vehicles;
        requests.colonists.extend(camp.colonists.iter().map(|c| c.uuid));
        if requests.vehicles { requests.stockpiles.push((camp.colony_id, camp.rt.stockpiles.clone())); }
        for (rider, goal) in goals {
            let Some(c) = camp.colonists.iter().find(|c| c.uuid == rider) else { continue };
            let legs = u8::from(c.body.has_working_leg());
            let hands = crate::core::hand_use::working_hands(&c.body, crate::core::hand_use::MIN_HAND_EFFICIENCY);
            requests.ready.push(RouteRequest { rider, colony: camp.colony_id, goal, legs, hands: u8::from(hands.left) + u8::from(hands.right), traversal: c.body.traversal() });
        }
    });
}

fn drain_routes() -> (Vec<RouteRequest>, bool, bool) {
    REQUESTS.with(|requests| {
        let mut requests = requests.borrow_mut();
        (std::mem::take(&mut requests.ready), requests.ready_horse, requests.ready_vehicles)
    })
}

fn drain_stockpiles() -> Vec<(u32, Vec<Pos>)> {
    REQUESTS.with(|requests| std::mem::take(&mut requests.borrow_mut().stockpiles))
}

fn drain_colonists() -> Vec<u128> {
    REQUESTS.with(|requests| std::mem::take(&mut requests.borrow_mut().colonists))
}

struct GoalProgress {
    motion: Progress,
    best_distance: f64,
    advanced_at: u64,
    goal: Pos,
}

impl GoalProgress {
    fn new(position: [f64; 3], goal: Pos, now: u64) -> Self {
        Self { motion: Progress::new(position, now), best_distance: goal_distance(position, goal), advanced_at: now, goal }
    }

    fn observe(&mut self, steering: Steering, now: u64) -> ProgressStatus {
        if !steering.accepted { return ProgressStatus::Stuck; }
        let movement = self.motion.observe(steering, now);
        if matches!(movement, ProgressStatus::Airborne | ProgressStatus::Stuck) { return movement; }
        let distance = goal_distance(steering.position, self.goal);
        if !distance.is_finite() { return ProgressStatus::Stuck; }
        if distance + 0.5 <= self.best_distance {
            self.best_distance = distance;
            self.advanced_at = now;
            return ProgressStatus::Moving;
        }
        if now.saturating_sub(self.advanced_at) >= 200 { ProgressStatus::Stuck } else { ProgressStatus::Waiting }
    }
}

fn goal_distance(position: [f64; 3], goal: Pos) -> f64 {
    position.into_iter().zip(goal).map(|(a, b)| (a - f64::from(b)).powi(2)).sum::<f64>().sqrt()
}

const APPROACH_PROGRESS_TICKS: u64 = 20;

#[derive(Clone, Copy)]
struct Trip {
    level: LevelRef,
    rider: u128,
    horse: u128,
    last_good: Pos,
    rescue: bool,
    exit_requested: bool,
    cancel_stop: CancelStop,
    persisted: bool,
    missing_since: Option<u64>,
    goal: Option<Pos>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CancelStop { None, Pending }

#[derive(Debug, PartialEq, Eq)]
enum CancelExit { Wait, SafeExit, ReleaseStale }

fn cancel_exit_gate(state: &mut CancelStop, stop: impl FnOnce() -> OwnedStop) -> CancelExit {
    if *state == CancelStop::None { return CancelExit::SafeExit; }
    match stop() {
        OwnedStop::Retry => CancelExit::Wait,
        OwnedStop::Cleared => {
            *state = CancelStop::None;
            CancelExit::SafeExit
        }
        OwnedStop::ForeignVehicle => CancelExit::ReleaseStale,
    }
}

fn stop_cancelled_waypoint(host: &mut dyn ServerHost, trip: Trip, expected: bool) -> OwnedStop {
    if !expected { return OwnedStop::ForeignVehicle; }
    let Some(rider) = trip.level.entity_by_uuid(&*host, EntityUuid(trip.rider)) else { return OwnedStop::Retry; };
    super::animals::horse::stop_owned_waypoint(host, trip.level, rider, trip.horse)
}

struct Ride {
    level: LevelRef,
    rider: u128,
    horse: u128,
    colony: u32,
    goal: Pos,
    legs: u8,
    hands: u8,
    progress: GoalProgress,
    saved_at: u64,
}

#[derive(Default)]
struct Navigation {
    rides: Vec<Ride>,
    cooldowns: Vec<(LevelRef, u128, u64)>,
    trips: Vec<Trip>,
    horses: HorseTrips,
    dispatching: bool,
    raw_missing: RawMissing,
    approaches: Vec<Approach>,
}

#[derive(Clone, Copy)]
struct Approach {
    level: LevelRef,
    request: RouteRequest,
    horse: u128,
    target: Pos,
    started: u64,
    refreshed: u64,
    best_distance: f64,
    last_progress: Option<u64>,
    observed_at: [f64; 3],
}

impl Approach {
    fn accepts(&self, request: &RouteRequest, now: u64) -> bool {
        request.rider == self.request.rider && request.colony == self.request.colony
            && request.goal == self.request.goal && now >= self.started && now - self.started < 200
            && crate::core::animals::horse::rider_eligible(request.legs, request.hands)
    }

    fn matches(&self, level: LevelRef, rider: u128, goal: Pos, now: u64) -> bool {
        self.level == level && self.request.rider == rider && self.request.goal == goal
            && now >= self.refreshed && now - self.refreshed <= 1
            && now >= self.started && now - self.started < 200
    }

    fn refresh(&mut self, request: RouteRequest, at: [f64; 3], now: u64, complete_path: bool) -> bool {
        if !complete_path {
            self.last_progress = None;
            return false;
        }
        let distance = goal_distance(at, self.target);
        if distance + 0.5 <= self.best_distance {
            self.best_distance = distance;
            self.last_progress = Some(now);
        }
        self.request = request;
        self.refreshed = now;
        self.observed_at = at;
        true
    }

    fn protects_escape(&self, level: LevelRef, rider: u128, goal: Pos, at: [f64; 3], now: u64) -> bool {
        self.matches(level, rider, goal, now)
            && self.last_progress.is_some_and(|progress| now >= progress && now - progress < APPROACH_PROGRESS_TICKS)
            && self.observed_at.into_iter().zip(at).map(|(a, b)| (a - b).powi(2)).sum::<f64>() <= 4.0
    }
}

pub(super) fn progressing_horse_approach(host: &dyn ServerHost, level: LevelRef, rider: EntityRef,
    uuid: u128, goal: Pos, now: u64) -> bool {
    if !REQUESTS.with(|requests| { let requests = requests.borrow(); requests.enabled && requests.horse })
        || rider.is_alive(host) != Some(true) || rider.is_passenger(host) != Some(false)
        || rider.on_ground(host) != Some(true) { return false; }
    let Some(at) = rider.position(host) else { return false; };
    let approach = NAV.with(|nav| reserved_progressing_approach(&nav.borrow(), level, uuid, goal, at, now));
    let Some(approach) = approach else { return false; };
    if !following_approach(approach.target, super::state::steering(rider).map(|(goal, _)| goal), super::pathing::end(rider)) {
        return false;
    }
    let Some(horse) = level.entity_by_uuid(host, EntityUuid(approach.horse)) else { return false; };
    horse.is_alive(host) == Some(true) && horse.is_vehicle(host) == Some(false)
        && horse.position(host).is_some_and(|at| goal_distance(at, approach.target) <= 2.5)
        && host.mob(horse).and_then(|mob| mob.is_done(host)) == Some(true)
}

fn following_approach(target: Pos, steering: Option<Pos>, complete_end: Option<[f64; 3]>) -> bool {
    steering == Some(target)
        && complete_end.is_some_and(|end| end.map(|coordinate| coordinate.floor() as i32) == target)
}

fn reserved_progressing_approach(nav: &Navigation, level: LevelRef, rider: u128, goal: Pos, at: [f64; 3], now: u64) -> Option<Approach> {
    let horse = nav.horses.tracked_horse(level, rider)?;
    nav.approaches.iter().copied().find(|a| a.horse == horse && a.protects_escape(level, rider, goal, at, now))
}

/// Drives the production reservation and approach evidence in camp tests. The
/// mock supplies observations that would otherwise require the SDK host.
#[cfg(test)]
pub(crate) struct EscapeApproachFixture {
    nav: Navigation,
    level: LevelRef,
    request: RouteRequest,
    steering: Option<Pos>,
    complete_end: Option<[f64; 3]>,
}

#[cfg(test)]
impl EscapeApproachFixture {
    pub(crate) fn new(goal: Pos, target: Pos, start: [f64; 3], now: u64) -> Self {
        let request = RouteRequest { rider: 16, colony: 1, goal, legs: 1, hands: 2, traversal: Default::default() };
        let mut fixture = Self {
            nav: Navigation::default(), level: LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD),
            request, steering: None, complete_end: None,
        };
        fixture.replace(50, target, start, now);
        fixture
    }

    pub(crate) fn replace(&mut self, horse: u128, target: Pos, start: [f64; 3], now: u64) {
        self.cancel();
        assert!(self.nav.horses.reserve_approach(self.level, self.request.rider, horse));
        self.nav.approaches.push(Approach {
            level: self.level, request: self.request, horse, target, started: now, refreshed: now,
            best_distance: goal_distance(start, target), last_progress: None, observed_at: start,
        });
    }

    pub(crate) fn cancel(&mut self) {
        for approach in self.nav.approaches.drain(..) {
            self.nav.horses.abandon_expected(self.level, self.request.rider, approach.horse);
        }
        self.steering = None;
        self.complete_end = None;
    }

    pub(crate) fn observe(&mut self, at: [f64; 3], now: u64, complete_path: bool) {
        let Some(approach) = self.nav.approaches.first_mut() else { return; };
        if !approach.accepts(&self.request, now) || !approach.refresh(self.request, at, now, complete_path) {
            self.cancel();
            return;
        }
        self.steering = Some(approach.target);
        let [x, y, z] = approach.target.map(f64::from);
        self.complete_end = Some([x + 0.5, y, z + 0.5]);
    }

    pub(crate) fn progressing(&self, goal: Pos, at: [f64; 3], now: u64) -> bool {
        reserved_progressing_approach(&self.nav, self.level, self.request.rider, goal, at, now)
            .is_some_and(|approach| following_approach(approach.target, self.steering, self.complete_end))
    }
}

pub fn approach_target(level: LevelRef, rider: u128, goal: Pos, now: u64) -> Option<Pos> {
    let enabled = REQUESTS.with(|requests| requests.borrow().enabled);
    if !enabled { return None; }
    NAV.with(|nav| nav.borrow().approaches.iter().find(|a| a.matches(level, rider, goal, now)).map(|a| a.target))
        .or_else(|| super::vehicle_nav::approach_target(level, rider, goal, now))
}

#[derive(Default)]
struct RawMissing(Vec<(LevelRef, u128, u128, u64, u64)>);

impl RawMissing {
    fn observe(&mut self, level: LevelRef, pairs: &[(u128, u128, bool)], now: u64) -> Vec<(u128, u128)> {
        self.0.retain(|(entry_level, rider, horse, _, _)| {
            *entry_level != level || pairs.iter().any(|(r, h, missing)| r == rider && h == horse && *missing)
        });
        let mut expired = Vec::new();
        for &(rider, horse, missing) in pairs {
            if !missing { continue; }
            let entry = if let Some(index) = self.0.iter().position(|(l, r, h, _, _)| *l == level && *r == rider && *h == horse) {
                &mut self.0[index]
            } else {
                self.0.push((level, rider, horse, now, now));
                self.0.last_mut().unwrap()
            };
            if now < entry.4 { entry.3 = now; }
            entry.4 = now;
            if now - entry.3 >= 200 && !expired.contains(&(rider, horse)) { expired.push((rider, horse)); }
        }
        expired
    }
}

thread_local! {
    static NAV: RefCell<Navigation> = RefCell::new(Navigation::default());
}

pub fn track_mounted(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse: EntityRef, last_good: Pos) -> bool {
    let (Some(rider_uuid), Some(horse_uuid)) = (rider.uuid(&mut *host), horse.uuid(&mut *host)) else { return false };
    let Some(mut horses) = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching || nav.trips.iter().any(|t| t.level == level && (t.rider == rider_uuid || t.horse == horse_uuid)) { return None; }
        nav.dispatching = true;
        Some(std::mem::take(&mut nav.horses))
    }) else { return false };
    let tracked = horses.track_mounted(host, level, rider, horse);
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.horses = horses;
        nav.dispatching = false;
        if tracked {
            nav.trips.push(Trip { level, rider: rider_uuid, horse: horse_uuid, last_good, rescue: false, exit_requested: false, cancel_stop: CancelStop::None, persisted: false, missing_since: None, goal: None });
        }
    });
    tracked
}

pub fn restore_expected(level: LevelRef, rider: u128, horse: u128, last_good: Pos) -> bool {
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching || nav.trips.iter().any(|t| t.level == level && (t.rider == rider || t.horse == horse)) || !nav.horses.restore_expected(level, rider, horse) {
            return false;
        }
        nav.trips.push(Trip { level, rider, horse, last_good, rescue: false, exit_requested: true, cancel_stop: CancelStop::None, persisted: true, missing_since: None, goal: None });
        true
    })
}

pub fn load_recovery(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(records) = horse_recovery::read_for_arbitration(host, level) else { return };
    let observations: Vec<_> = records.iter().map(|record| {
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(record.rider_uuid)) else { return Observation::Unknown };
        if rider.is_alive(&*host) != Some(true) { return Observation::Unknown; }
        let passenger = rider.is_passenger(&*host);
        let vehicle = if passenger == Some(true) {
            rider.vehicle(&*host).and_then(|vehicle| {
                if vehicle.is_alive(&*host) == Some(true) { vehicle.uuid(&mut *host) } else { None }
            })
        } else { None };
        recovery_observation(passenger, vehicle, record.horse_uuid)
    }).collect();
    let repaired = horse_recovery::reconcile(host, level, &records, &observations);
    replay_recovery(&records, &observations, repaired, |record| {
        let _ = restore_expected(level, record.rider_uuid, record.horse_uuid, record.last_good);
    });
}

fn recovery_observation(passenger: Option<bool>, vehicle: Option<u128>, horse: u128) -> Observation {
    match (passenger, vehicle) {
        (Some(false), _) => Observation::Stale,
        (Some(true), Some(actual)) if actual == horse => Observation::Mounted,
        (Some(true), Some(_)) => Observation::Stale,
        _ => Observation::Unknown,
    }
}

fn replay_recovery(records: &[RecoveryRecord], observations: &[Observation], repaired: bool, mut replay: impl FnMut(&RecoveryRecord)) {
    if !repaired { return; }
    if let Some(retained) = horse_recovery::arbitrate(records, observations) {
        for record in &retained { replay(record); }
    }
}

fn finish_exit(outcome: ExitOutcome, off: bool, persisted: bool, finish: impl FnOnce() -> bool) -> ExitOutcome {
    if outcome != ExitOutcome::Finished { return outcome; }
    if !off || (persisted && !finish()) { ExitOutcome::Retry } else { ExitOutcome::Finished }
}

fn blocks_walk(tracked: bool, passenger: Option<bool>) -> bool {
    tracked || passenger != Some(false)
}

pub fn block_walk(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, target: Pos) -> bool {
    let Some(uuid) = rider.uuid(host) else { return true };
    let vehicle = super::vehicle_nav::block_walk(level, uuid, target);
    let horse = request_walk(level, uuid, target, rider.is_passenger(host));
    vehicle || horse
}

fn request_walk(level: LevelRef, uuid: u128, target: Pos, passenger: Option<bool>) -> bool {
    let tracked = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if let Some(trip) = nav.trips.iter_mut().find(|t| t.level == level && t.rider == uuid) {
            if trip.goal != Some(target) && !trip.exit_requested {
                log::info!(target: "foundry_settlements::horse_travel",
                    "rider {uuid}: goal changed from {:?} to {target:?}, horse {}", trip.goal, trip.horse);
                trip.exit_requested = true;
                if trip.goal.is_some() { trip.cancel_stop = CancelStop::Pending; }
            }
            true
        } else { false }
    });
    blocks_walk(tracked, passenger)
}

pub fn take_recovery(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef) -> bool {
    let Some(uuid) = rider.uuid(host) else { return false };
    if rider.is_passenger(host) != Some(false) { return false; }
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.trips.iter_mut().find(|t| t.level == level && t.rider == uuid).is_some_and(|t| std::mem::take(&mut t.rescue))
    })
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let (all, horse_on, vehicles_on) = drain_routes();
    let requests: &[RouteRequest] = if horse_on { &all } else { &[] };
    update_approaches(host, level, now, requests);
    tick_rides(host, level, now, requests);
    let stockpiles = drain_stockpiles();
    super::vehicle_nav::tick(host, level, now, if vehicles_on { &all } else { &[] }, &drain_colonists(), &stockpiles);
    abandon_raw_missing(host, level, now);
    abandon_missing(host, level, now);
    dispatch(level, |horses, trip| dispatch_trip_exit(
        &mut (&mut *host, horses), trip,
        |(host, horses)| stop_cancelled_waypoint(*host, trip, horses.tracked_horse(level, trip.rider) == Some(trip.horse)),
        |(host, horses)| release_stale_pair(*host, horses, trip),
        |(host, horses)| run_safe_exit(*host, horses, trip, now),
    ));
}

/// Drops the saved ride; one the tick's reconcile has already dropped is done too.
fn finish_record(host: &mut dyn ServerHost, level: LevelRef, rider: u128, horse: u128) -> bool {
    horse_recovery::finish(host, level, rider, horse)
        || record_absent(horse_recovery::read_for_arbitration(host, level).as_deref(), rider, horse)
}

fn record_absent(records: Option<&[RecoveryRecord]>, rider: u128, horse: u128) -> bool {
    records.is_some_and(|records| records.iter().all(|r| r.rider_uuid != rider || r.horse_uuid != horse))
}

fn release_stale_pair(host: &mut dyn ServerHost, horses: &mut HorseTrips, trip: Trip) -> (ExitOutcome, bool) {
    let level = trip.level;
    if trip.persisted && !finish_record(host, level, trip.rider, trip.horse) { return (ExitOutcome::Retry, false); }
    horses.abandon_expected(level, trip.rider, trip.horse);
    (ExitOutcome::Finished, false)
}

fn run_safe_exit(host: &mut dyn ServerHost, horses: &mut HorseTrips, trip: Trip, now: u64) -> (ExitOutcome, bool) {
    let level = trip.level;
    let rider = level.entity_by_uuid(&*host, EntityUuid(trip.rider));
    let actual = rider.and_then(|rider| rider.vehicle(&*host)).and_then(|vehicle| vehicle.uuid(host));
    if let Some(rider) = rider.filter(|_| actual.is_some_and(|uuid| uuid != trip.horse)) {
        if !horses.finish_foreign_navigation(host, level, rider, trip.rider, trip.horse) { return (ExitOutcome::Retry, false); }
        return release_stale_pair(host, horses, trip);
    }
    let mut outcome = horses.safe_exit(host, level, trip.rider, trip.horse, trip.last_good, now);
    if let ExitOutcome::MoveToward(target) = outcome {
        horses.move_exit_toward(host, level, trip.rider, trip.horse, target);
    }
    let off = level.entity_by_uuid(&*host, EntityUuid(trip.rider)).is_some_and(|r| r.is_passenger(&*host) == Some(false));
    outcome = finish_exit(outcome, off, trip.persisted, || finish_record(host, level, trip.rider, trip.horse));
    (outcome, off)
}

fn dispatch_trip_exit<C>(context: &mut C, trip: Trip,
    stop: impl FnOnce(&mut C) -> OwnedStop,
    release_stale: impl FnOnce(&mut C) -> (ExitOutcome, bool),
    safe_exit: impl FnOnce(&mut C) -> (ExitOutcome, bool)) -> (ExitOutcome, bool) {
    let mut state = trip.cancel_stop;
    let gate = cancel_exit_gate(&mut state, || stop(context));
    if state != trip.cancel_stop {
        NAV.with(|nav| {
            if let Some(live) = nav.borrow_mut().trips.iter_mut()
                .find(|live| live.level == trip.level && live.rider == trip.rider && live.horse == trip.horse) {
                live.cancel_stop = state;
            }
        });
    }
    match gate {
        CancelExit::Wait => (ExitOutcome::Retry, false),
        CancelExit::ReleaseStale => release_stale(context),
        CancelExit::SafeExit => safe_exit(context),
    }
}

fn update_approaches(host: &mut dyn ServerHost, level: LevelRef, now: u64, requests: &[RouteRequest]) {
    let Some((mut horses, mut approaches)) = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching { return None; }
        nav.dispatching = true;
        Some((std::mem::take(&mut nav.horses), std::mem::take(&mut nav.approaches)))
    }) else { return };
    approaches.retain_mut(|approach| {
        if approach.level != level { return true; }
        let request = requests.iter().find(|r| approach.accepts(r, now));
        let valid = request.is_some_and(|r| {
            let rider = level.entity_by_uuid(&*host, EntityUuid(r.rider));
            let horse = level.entity_by_uuid(&*host, EntityUuid(approach.horse));
            let valid = horses.tracked_horse(level, r.rider) == Some(approach.horse)
                && rider.is_some_and(|rider| rider.level(&*host) == Some(level) && rider.is_alive(&*host) == Some(true)
                    && rider.is_passenger(&*host) == Some(false))
                && horse.is_some_and(|horse| horse.level(&*host) == Some(level)
                    && super::animals::horse::eligible_horse(host, horse, r.colony, super::animals::horse::is_busy(horse))
                    && host.mob(horse).and_then(|mob| mob.is_done(&*host)) == Some(true));
            if !valid { return false; }
            let Some(at) = rider.and_then(|rider| rider.position(&*host)) else { return false };
            let Some(horse_at) = horse.and_then(|horse| horse.position(&*host)) else { return false };
            if goal_distance(horse_at, approach.target) > 2.5 { return false; }
            let complete = super::pathing::reachable(&*host, level, at, approach.target, r.traversal);
            approach.refresh(*r, at, now, complete)
        });
        if !valid {
            horses.abandon_expected(level, approach.request.rider, approach.horse);
            start_cooldown(level, approach.request.rider, now);
            return false;
        }
        !try_mount(host, &mut horses, level, approach, now)
    });
    // The mounted controller must consume the reserved pair before enabling starts.
    {
        for request in requests {
            if cooling(level, request.rider, now) || !crate::core::animals::horse::rider_eligible(request.legs, request.hands)
                || approaches.iter().any(|a| a.level == level && a.request.rider == request.rider) { continue; }
            let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(request.rider)) else { continue };
            let Some(candidate) = horses.select(host, level, rider, request.colony, request.goal, super::animals::horse::is_busy) else { continue };
            let Some(at) = rider.position(&*host) else { continue };
            if !super::pathing::reachable(&*host, level, at, candidate.approach, request.traversal) { continue; }
            if horses.reserve_approach(level, request.rider, candidate.horse_uuid) {
                approaches.push(Approach { level, request: *request, horse: candidate.horse_uuid,
                    target: candidate.approach, started: now, refreshed: now,
                    best_distance: goal_distance(at, candidate.approach), last_progress: None, observed_at: at });
            }
        }
    }
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.horses = horses;
        nav.approaches = approaches;
        nav.dispatching = false;
    });
}

fn cooling(level: LevelRef, rider: u128, now: u64) -> bool {
    NAV.with(|nav| {
        let until = nav.borrow().cooldowns.iter().find(|(l, r, _)| *l == level && *r == rider).map(|c| c.2);
        crate::core::animals::horse::cooling_down(until, now)
    })
}

fn start_cooldown(level: LevelRef, rider: u128, now: u64) {
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.cooldowns.retain(|(l, r, until)| *until > now && (*l != level || *r != rider));
        nav.cooldowns.push((level, rider, now + crate::core::animals::horse::COOLDOWN_TICKS));
    });
}

/// Mounts once the rider stands next to the horse; true when the approach is over.
fn try_mount(host: &mut dyn ServerHost, horses: &mut HorseTrips, level: LevelRef, approach: &Approach, now: u64) -> bool {
    let r = approach.request;
    let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(r.rider)) else { return false };
    let Some(horse) = level.entity_by_uuid(&*host, EntityUuid(approach.horse)) else { return false };
    let (Some(a), Some(b)) = (rider.position(&*host), horse.position(&*host)) else { return false };
    if a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>() > 4.0 { return false; }
    let Some(last_good) = super::animals::horse::safe_pre_mount(&*host, level, r.rider) else { return false };
    if !horse_recovery::write(host, level, r.rider, approach.horse, last_good) { return false; }
    let outcome = horses.mount(host, level, r.rider, approach.horse, r.colony, |_| (r.legs, r.hands), super::animals::horse::is_busy);
    let trip = Trip { level, rider: r.rider, horse: approach.horse, last_good, rescue: false, exit_requested: outcome != MountOutcome::Mounted, cancel_stop: CancelStop::None,
        persisted: true, missing_since: None, goal: (outcome == MountOutcome::Mounted).then_some(r.goal) };
    match outcome {
        MountOutcome::Mounted => NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            nav.trips.push(trip);
            let start = horse.position(&*host).unwrap_or(b);
            nav.rides.push(Ride { level, rider: r.rider, horse: approach.horse, colony: r.colony, goal: r.goal, legs: r.legs, hands: r.hands,
                progress: GoalProgress::new(start, r.goal, now), saved_at: now });
        }),
        MountOutcome::Recovery => NAV.with(|nav| nav.borrow_mut().trips.push(trip)),
        MountOutcome::Refused => {
            let _ = horse_recovery::abandon(host, level, r.rider, approach.horse);
            horses.abandon_expected(level, r.rider, approach.horse);
            start_cooldown(level, r.rider, now);
        }
    }
    true
}

fn tick_rides(host: &mut dyn ServerHost, level: LevelRef, now: u64, requests: &[RouteRequest]) {
    let Some((mut horses, mut rides)) = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching || nav.rides.iter().all(|r| r.level != level) { return None; }
        nav.dispatching = true;
        Some((std::mem::take(&mut nav.horses), std::mem::take(&mut nav.rides)))
    }) else { return };
    rides.retain_mut(|ride| {
        if ride.level != level { return true; }
        let active = NAV.with(|nav| nav.borrow().trips.iter().any(|t| t.level == level && t.rider == ride.rider && t.horse == ride.horse && !t.exit_requested));
        if !active { return false; }
        if let Some(r) = requests.iter().find(|r| r.rider == ride.rider) { ride.legs = r.legs; ride.hands = r.hands; }
        let (legs, hands) = (ride.legs, ride.hands);
        let horse = level.entity_by_uuid(&*host, EntityUuid(ride.horse));
        let position = horse.and_then(|h| h.position(&*host));
        let waypoint = position.map(|at| crate::core::animals::horse::waypoint(at, ride.goal, crate::core::animals::horse::WAYPOINT_BLOCKS));
        let steering = waypoint.and_then(|target| {
            horses.steer(host, level, ride.rider, ride.horse, ride.colony, target, |_| (legs, hands), super::animals::horse::is_busy)
        });
        let (exit, penalty) = match steering {
            None => (Some("steering unavailable"), true),
            Some(s) if horses.can_finish_ride(&*host, level, ride.rider, ride.horse, s, ride.goal) => (Some("arrived"), false),
            Some(s) if !s.accepted => (Some("navigation refused waypoint"), true),
            Some(s) => (match ride.progress.observe(s, now) {
                ProgressStatus::Stuck => Some("stalled"),
                ProgressStatus::Airborne => Some("airborne"),
                ProgressStatus::Moving | ProgressStatus::Waiting => None,
            }, true),
        };
        let Some(reason) = exit else {
            if now.saturating_sub(ride.saved_at) >= 100 {
                ride.saved_at = now;
                if let Some(cell) = horses.safe_last_good(&*host, level, ride.rider, ride.horse) {
                    if horse_recovery::write(host, level, ride.rider, ride.horse, cell) {
                        NAV.with(|nav| {
                            if let Some(t) = nav.borrow_mut().trips.iter_mut().find(|t| t.level == level && t.rider == ride.rider) { t.last_good = cell; }
                        });
                    }
                }
            }
            return true;
        };
        if log::log_enabled!(target: "foundry_settlements::horse_travel", log::Level::Info) {
            let rider = level.entity_by_uuid(&*host, EntityUuid(ride.rider));
            let passenger = rider.and_then(|r| r.is_passenger(&*host));
            let expected_vehicle = horse.is_some() && rider.and_then(|r| r.vehicle(&*host)) == horse;
            log::info!(target: "foundry_settlements::horse_travel",
                "tick {now}: rider {} horse {} ending trip: {reason}; at {position:?}, waypoint {waypoint:?}, goal {:?}, steering {steering:?}, passenger {passenger:?}, expected vehicle {expected_vehicle}",
                ride.rider, ride.horse, ride.goal);
        }
        if let Some(mob) = horse.and_then(|h| host.mob(h)) { mob.stop(host); }
        NAV.with(|nav| {
            if let Some(t) = nav.borrow_mut().trips.iter_mut().find(|t| t.level == level && t.rider == ride.rider) { t.exit_requested = true; }
        });
        if penalty { start_cooldown(level, ride.rider, now); }
        false
    });
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.horses = horses;
        nav.rides.append(&mut rides);
        nav.dispatching = false;
    });
}

fn abandon_raw_missing(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let Some(records) = horse_recovery::read_for_arbitration(host, level) else {
        NAV.with(|nav| nav.borrow_mut().raw_missing.0.retain(|(l, _, _, _, _)| *l != level));
        return;
    };
    let pairs: Vec<_> = records.iter().filter_map(|record| {
        let tracked = NAV.with(|nav| nav.borrow().trips.iter().any(|trip| trip.level == level && trip.rider == record.rider_uuid && trip.horse == record.horse_uuid));
        if tracked { return None; }
        let horse = level.entity_by_uuid(&*host, EntityUuid(record.horse_uuid));
        let missing = horse.is_none_or(|horse| horse.is_alive(&*host) == Some(false));
        Some((record.rider_uuid, record.horse_uuid, missing))
    }).collect();
    let expired = NAV.with(|nav| nav.borrow_mut().raw_missing.observe(level, &pairs, now));
    for (rider, horse) in expired {
        if horse_recovery::abandon_from_snapshot(host, level, &records, rider, horse) {
            NAV.with(|nav| nav.borrow_mut().raw_missing.0.retain(|(l, r, h, _, _)| *l != level || *r != rider || *h != horse));
            break;
        }
    }
}

fn missing_too_long(since: &mut Option<u64>, missing: bool, now: u64) -> bool {
    if !missing { *since = None; return false; }
    let start = *since.get_or_insert(now);
    if now < start { *since = Some(now); return false; }
    now - start >= 200
}

fn abandon_missing(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let trips = NAV.with(|nav| nav.borrow().trips.iter().copied().filter(|t| t.level == level && t.persisted).collect::<Vec<_>>());
    for trip in trips {
        let horse = level.entity_by_uuid(&*host, EntityUuid(trip.horse));
        let missing = horse.is_none_or(|horse| horse.is_alive(&*host) == Some(false));
        let expired = NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            nav.trips.iter_mut().find(|t| t.level == level && t.rider == trip.rider && t.horse == trip.horse)
                .is_some_and(|t| missing_too_long(&mut t.missing_since, missing, now))
        });
        if expired && super::animals::horse_recovery::abandon(host, level, trip.rider, trip.horse) {
            NAV.with(|nav| {
                let mut nav = nav.borrow_mut();
                nav.horses.abandon_expected(level, trip.rider, trip.horse);
                nav.trips.retain(|t| t.level != level || t.rider != trip.rider || t.horse != trip.horse);
            });
        }
    }
}

fn dispatch(level: LevelRef, mut run: impl FnMut(&mut HorseTrips, Trip) -> (ExitOutcome, bool)) {
    let Some((mut horses, trips)) = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching { return None; }
        nav.dispatching = true;
        Some((std::mem::take(&mut nav.horses), nav.trips.iter().copied().filter(|t| t.level == level && t.exit_requested).collect::<Vec<_>>()))
    }) else { return };
    for trip in trips {
        if horses.tracked_horse(level, trip.rider).is_none() && !horses.restore_expected(level, trip.rider, trip.horse) { continue; }
        let (outcome, off) = run(&mut horses, trip);
        match outcome {
            ExitOutcome::Rescue => {
                if off { NAV.with(|nav| { if let Some(t) = nav.borrow_mut().trips.iter_mut().find(|t| t.level == level && t.rider == trip.rider) { t.rescue = true; } }); }
            }
            ExitOutcome::Finished => NAV.with(|nav| nav.borrow_mut().trips.retain(|t| t.level != level || t.rider != trip.rider)),
            ExitOutcome::Retry | ExitOutcome::CheckNextTick | ExitOutcome::MoveToward(_) => {}
        }
    }
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.horses = horses;
        nav.dispatching = false;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state;

    #[test]
    fn a_rider_off_its_horse_is_released_though_the_record_is_already_reconciled_away() {
        use super::super::animals::horse_recovery::{arbitrate, Observation, RecoveryRecord};
        let records = [RecoveryRecord { rider_uuid: 1, horse_uuid: 2, last_good: [0, 0, 0] }];
        let kept = arbitrate(&records, &[Observation::Stale]).unwrap();
        assert!(kept.is_empty());
        assert_eq!(finish_exit(ExitOutcome::Finished, true, true, || record_absent(Some(&kept), 1, 2)), ExitOutcome::Finished);
        assert!(!record_absent(Some(&records), 1, 2));
        assert!(!record_absent(None, 1, 2));
    }

    fn escape_approach(rider: u128, horse: u128) -> Approach {
        Approach {
            level: level(),
            request: RouteRequest { rider, colony: 1, goal: [439, 120, -118], legs: 1, hands: 2, traversal: Default::default() },
            horse,
            target: [396, 120, -118],
            started: 100,
            refreshed: 100,
            best_distance: 9.0,
            last_progress: None,
            observed_at: [387.0, 120.0, -118.0],
        }
    }

    #[test]
    fn escape_protection_uses_progress_to_the_reserved_approach_instead_of_the_final_order() {
        let mut nav = Navigation::default();
        let mut approach = escape_approach(5, 50);
        let at = [391.0, 120.0, -118.0];
        let goal = approach.request.goal;
        // Only the path to the actual approach has been checked. The distant
        // order is an identity check, regardless of its reachability.
        assert!(approach.refresh(approach.request, at, 110, true));
        nav.approaches.push(approach);
        assert!(reserved_progressing_approach(&nav, level(), 5, goal, at, 111).is_none());
        assert!(nav.horses.reserve_approach(level(), 5, 50));
        assert_eq!(reserved_progressing_approach(&nav, level(), 5, goal, at, 111).unwrap().target, [396, 120, -118]);
        assert!(reserved_progressing_approach(&nav, level(), 5, [391, 120, -118], at, 111).is_none());
        assert!(reserved_progressing_approach(&nav, level(), 5, goal, [391.0, 98.0, -118.0], 111).is_none());
        assert!(reserved_progressing_approach(&nav, level(), 5, goal, at, 112).is_none());
        nav.horses.abandon_expected(level(), 5, 50);
        assert!(nav.horses.reserve_approach(level(), 5, 51));
        assert!(reserved_progressing_approach(&nav, level(), 5, goal, at, 111).is_none());
        nav.approaches.clear();
        assert!(reserved_progressing_approach(&nav, level(), 5, goal, at, 111).is_none());
    }

    #[test]
    fn a_stationary_or_incomplete_approach_cannot_protect_escape() {
        let mut approach = escape_approach(5, 50);
        let at = [391.0, 120.0, -118.0];
        let goal = approach.request.goal;
        let feet = [396.0, 120.0, -118.0];
        let mut already_there = Approach { best_distance: 0.0, observed_at: feet, ..approach };
        assert!(already_there.refresh(already_there.request, feet, 101, true));
        assert!(!already_there.protects_escape(level(), 5, goal, feet, 101));
        assert!(!approach.refresh(approach.request, at, 101, false));
        assert!(!approach.protects_escape(level(), 5, goal, at, 101));
        assert!(approach.refresh(approach.request, at, 110, true));
        assert!(approach.refresh(approach.request, at, 129, true));
        assert!(approach.protects_escape(level(), 5, goal, at, 129));
        assert!(approach.refresh(approach.request, at, 130, true));
        assert!(!approach.protects_escape(level(), 5, goal, at, 130));
        assert!(approach.refresh(approach.request, feet, 299, true));
        assert!(!approach.protects_escape(level(), 5, goal, feet, 300));
        assert!(following_approach(approach.target, Some(approach.target), Some([396.5, 120.0, -117.5])));
        assert!(!following_approach(approach.target, Some(approach.target), None));
        assert!(!following_approach(approach.target, Some(approach.target), Some([395.5, 120.0, -117.5])));
        assert!(!following_approach(approach.target, Some(goal), Some([396.5, 120.0, -117.5])));
    }

    #[test]
    fn escape_protection_does_not_leak_to_other_colonists() {
        let mut nav = Navigation::default();
        let at = [391.0, 120.0, -118.0];
        for rider in 1..=64 {
            let mut approach = escape_approach(rider, rider + 100);
            assert!(nav.horses.reserve_approach(level(), rider, approach.horse));
            if rider == 16 { assert!(approach.refresh(approach.request, at, 101, true)); }
            nav.approaches.push(approach);
        }
        let goal = nav.approaches[0].request.goal;
        let protected: Vec<_> = (1..=64).filter(|&rider|
            reserved_progressing_approach(&nav, level(), rider, goal, at, 101).is_some()).collect();
        assert_eq!(protected, [16]);
    }

    #[test]
    fn recovery_observation_requires_positive_live_identity() {
        use super::super::animals::horse_recovery::Observation;
        assert_eq!(recovery_observation(Some(false), None, 10), Observation::Stale);
        assert_eq!(recovery_observation(Some(true), Some(10), 10), Observation::Mounted);
        assert_eq!(recovery_observation(Some(true), Some(11), 10), Observation::Stale);
        assert_eq!(recovery_observation(Some(true), None, 10), Observation::Unknown);
        assert_eq!(recovery_observation(None, Some(10), 10), Observation::Unknown);
    }

    #[test]
    fn rejected_repair_does_not_replay_any_record() {
        use super::super::animals::horse_recovery::{Observation, RecoveryRecord};
        let records = vec![RecoveryRecord { rider_uuid: 1, horse_uuid: 10, last_good: [1, 2, 3] }];
        let mut replayed = Vec::new();
        replay_recovery(&records, &[Observation::Mounted], false, |record| replayed.push(record.clone()));
        assert!(replayed.is_empty());
        replay_recovery(&records, &[Observation::Mounted], true, |record| replayed.push(record.clone()));
        assert_eq!(replayed, records);
    }

    fn level() -> LevelRef {
        LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD)
    }

    #[test]
    fn approach_redirect_requires_exact_fresh_request_and_expires() {
        let request = RouteRequest { rider: 1, colony: 2, goal: [40, 0, 0], legs: 1, hands: 0, traversal: Default::default() };
        let approach = Approach { level: level(), request, horse: 10, target: [4, 0, 0], started: 10, refreshed: 20,
            best_distance: 4.0, last_progress: None, observed_at: [0.0; 3] };
        assert!(approach.matches(level(), 1, [40, 0, 0], 21));
        assert!(!approach.matches(level(), 2, [40, 0, 0], 21));
        assert!(!approach.matches(level(), 1, [41, 0, 0], 21));
        assert!(!approach.matches(level(), 1, [40, 0, 0], 22));
        assert!(!approach.matches(level(), 1, [40, 0, 0], 9));
        let expired = Approach { refreshed: 210, ..approach };
        assert!(!expired.matches(level(), 1, [40, 0, 0], 210));
        assert!(approach.accepts(&request, 20));
        assert!(!approach.accepts(&RouteRequest { goal: [41, 0, 0], ..request }, 20));
        assert!(!approach.accepts(&RouteRequest { colony: 3, ..request }, 20));
        assert!(!approach.accepts(&RouteRequest { legs: 0, hands: 1, ..request }, 20));
        assert!(!approach.accepts(&request, 210));
    }

    fn reset() {
        NAV.with(|nav| *nav.borrow_mut() = Navigation::default());
    }

    struct ScriptedRide {
        rider: u128,
        vehicle: Option<u128>,
        refuse: bool,
        verify: bool,
        calls: usize,
    }

    impl ScriptedRide {
        fn exit(&mut self, horses: &mut HorseTrips, trip: Trip) -> (ExitOutcome, bool) {
            self.calls += 1;
            assert!(state::try_with_state(|_| ()).is_some(), "ride callback must be outside the State lock");
            assert!(!restore_expected(trip.level, 999, 998, [0, 0, 0]), "reentrant registration must not replace in-flight reservations");
            assert_eq!(trip.rider, self.rider);
            assert_eq!(horses.tracked_horse(trip.level, trip.rider), Some(trip.horse));
            if let Some(vehicle) = self.vehicle {
                if vehicle != trip.horse || self.refuse { return (ExitOutcome::Retry, false); }
                self.vehicle = None;
                self.verify = true;
                return (ExitOutcome::CheckNextTick, false);
            }
            if self.verify { (ExitOutcome::Finished, true) } else { (ExitOutcome::Retry, true) }
        }
    }

    #[test]
    fn walking_waits_for_verified_exit_and_blocks_unknown_passengers() {
        assert!(blocks_walk(true, Some(true)));
        assert!(blocks_walk(true, Some(false)));
        assert!(blocks_walk(true, None));
        assert!(blocks_walk(false, Some(true)));
        assert!(blocks_walk(false, None));
        assert!(!blocks_walk(false, Some(false)));
    }

    #[test]
    fn sideways_motion_does_not_reset_progress_toward_the_goal() {
        let mut progress = GoalProgress::new([0.0, 0.0, 0.0], [100, 0, 0], 0);
        let state = |position| Steering { accepted: true, position, on_ground: true };
        assert_eq!(progress.observe(state([0.0, 0.0, 1.0]), 100), ProgressStatus::Waiting);
        assert_eq!(progress.observe(state([0.0, 0.0, 2.0]), 200), ProgressStatus::Stuck);
        let mut progress = GoalProgress::new([0.0, 0.0, 0.0], [100, 0, 0], 0);
        assert_eq!(progress.observe(state([1.0, 0.0, 0.0]), 100), ProgressStatus::Moving);
        assert_eq!(progress.observe(state([1.0, 0.0, 1.0]), 250), ProgressStatus::Waiting);
        assert_eq!(progress.observe(Steering { accepted: false, position: [1.0, 0.0, 1.0], on_ground: true }, 251), ProgressStatus::Stuck);
    }

    #[test]
    fn persisted_record_is_removed_only_after_verified_off_and_acknowledged() {
        let mut calls = 0;
        assert_eq!(finish_exit(ExitOutcome::CheckNextTick, true, true, || { calls += 1; true }), ExitOutcome::CheckNextTick);
        assert_eq!(finish_exit(ExitOutcome::Finished, false, true, || { calls += 1; true }), ExitOutcome::Retry);
        assert_eq!(calls, 0);
        assert_eq!(finish_exit(ExitOutcome::Finished, true, true, || { calls += 1; false }), ExitOutcome::Retry);
        assert_eq!(finish_exit(ExitOutcome::Finished, true, true, || { calls += 1; true }), ExitOutcome::Finished);
        assert_eq!(calls, 2);
    }

    #[test]
    fn route_requests_are_rule_gated_and_never_reused_after_drain() {
        REQUESTS.with(|requests| *requests.borrow_mut() = CampRequests::default());
        begin_camp(false, false);
        request_route(1, [1, 2, 3]);
        assert!(REQUESTS.with(|requests| requests.borrow().goals.is_empty()));
        begin_camp(true, false);
        request_route(1, [1, 2, 3]);
        request_route(1, [4, 5, 6]);
        assert_eq!(REQUESTS.with(|requests| requests.borrow().goals.clone()), vec![(1, [4, 5, 6])]);
        begin_camp(false, false);
        assert!(REQUESTS.with(|requests| requests.borrow().goals.is_empty()));
        assert!(drain_routes().0.is_empty());
    }

    #[test]
    fn colonists_are_listed_for_ride_recovery_with_both_riding_rules_off() {
        REQUESTS.with(|requests| *requests.borrow_mut() = CampRequests::default());
        let mut camp = crate::core::camp::Camp::new(1, "camp", [0, 64, 0]);
        assert!(camp.recruit(77, "Ada", 0).is_some());
        begin_camp(false, false);
        request_route(77, [40, 64, 0]);
        finish_camp(&camp);
        assert!(drain_routes().0.is_empty());
        assert_eq!(drain_colonists(), vec![77]);
        assert!(drain_colonists().is_empty());
    }

    #[test]
    fn missing_horse_wait_is_bounded_and_resets_on_reappearance_or_clock_reset() {
        let mut since = None;
        assert!(!missing_too_long(&mut since, true, 10));
        assert!(!missing_too_long(&mut since, true, 209));
        assert!(missing_too_long(&mut since, true, 210));
        assert!(!missing_too_long(&mut since, false, 211));
        assert!(!missing_too_long(&mut since, true, 300));
        assert!(!missing_too_long(&mut since, true, 5));
        assert!(!missing_too_long(&mut since, true, 204));
        assert!(missing_too_long(&mut since, true, 205));
    }

    #[test]
    fn raw_missing_timers_are_scoped_and_pruned() {
        let a = level();
        let b = LevelRef::new(WorldEpoch::new(2), DimensionKey::OVERWORLD);
        let mut timers = RawMissing::default();
        assert!(timers.observe(a, &[(1, 10, true), (2, 20, true)], 10).is_empty());
        assert!(timers.observe(b, &[(1, 10, true)], 100).is_empty());
        assert_eq!(timers.observe(a, &[(1, 10, true), (2, 20, false)], 210), vec![(1, 10)]);
        assert!(timers.observe(a, &[(2, 20, true)], 211).is_empty());
        assert!(timers.observe(a, &[(1, 10, true), (2, 20, true)], 212).is_empty());
        assert!(timers.observe(b, &[(1, 10, true)], 5).is_empty());
        assert_eq!(timers.observe(b, &[(1, 10, true)], 205), vec![(1, 10)]);
    }

    #[test]
    fn abandonment_removes_only_the_exact_reservation() {
        let level = level();
        let mut horses = HorseTrips::default();
        assert!(horses.restore_expected(level, 1, 10));
        assert!(horses.restore_expected(level, 2, 20));
        horses.abandon_expected(level, 1, 20);
        assert_eq!(horses.tracked_horse(level, 1), Some(10));
        horses.abandon_expected(level, 1, 10);
        assert_eq!(horses.tracked_horse(level, 1), None);
        assert_eq!(horses.tracked_horse(level, 2), Some(20));
    }

    #[test]
    fn refusal_preserves_the_edge_until_a_later_verified_exit() {
        reset();
        let level = level();
        assert!(restore_expected(level, 1, 10, [2, 3, 4]));
        let mut host = ScriptedRide { rider: 1, vehicle: Some(10), refuse: true, verify: false, calls: 0 };
        state::with_state(|_| assert!(request_walk(level, 1, [0, 0, 0], Some(true))));
        dispatch(level, |horses, trip| host.exit(horses, trip));
        assert_eq!(host.vehicle, Some(10));
        assert!(request_walk(level, 1, [0, 0, 0], Some(true)));
        host.refuse = false;
        dispatch(level, |horses, trip| host.exit(horses, trip));
        assert_eq!(host.vehicle, None);
        assert!(request_walk(level, 1, [0, 0, 0], Some(false)));
        assert_eq!(host.calls, 2);
        dispatch(level, |horses, trip| host.exit(horses, trip));
        assert_eq!(host.calls, 3);
        assert!(!request_walk(level, 1, [0, 0, 0], Some(false)));
        reset();
    }

    #[test]
    fn a_riding_trip_keeps_its_goal_and_leaves_for_any_other() {
        reset();
        let level = level();
        assert!(restore_expected(level, 5, 50, [0, 0, 0]));
        NAV.with(|nav| { let mut nav = nav.borrow_mut(); nav.trips[0].goal = Some([40, 0, 0]); nav.trips[0].exit_requested = false; });
        assert!(request_walk(level, 5, [40, 0, 0], Some(true)));
        assert!(!NAV.with(|nav| nav.borrow().trips[0].exit_requested));
        NAV.with(|nav| nav.borrow_mut().trips[0].exit_requested = false);
        assert!(request_walk(level, 5, [41, 0, 0], Some(true)));
        assert!(NAV.with(|nav| nav.borrow().trips[0].exit_requested));
        // A changed order exits through the interruption path even far from the original goal.
        let mut host = ScriptedRide { rider: 5, vehicle: Some(50), refuse: false, verify: false, calls: 0 };
        dispatch(level, |horses, trip| {
            assert_eq!(trip.last_good, [0, 0, 0]);
            host.exit(horses, trip)
        });
        assert_eq!(host.vehicle, None);
        assert_eq!(host.calls, 1);
        reset();
    }

    struct ExitHost {
        stop: OwnedStop,
        calls: Vec<(&'static str, u128)>,
    }

    impl ExitHost {
        fn tick(&mut self, level: LevelRef) {
            dispatch(level, |_, trip| dispatch_trip_exit(self, trip,
                |host| { host.calls.push(("stop", trip.horse)); host.stop },
                |host| { host.calls.push(("release stale", trip.horse)); (ExitOutcome::Finished, false) },
                |host| { host.calls.push(("safe exit", trip.horse)); (ExitOutcome::Finished, true) },
            ));
        }
    }

    fn start_riding(level: LevelRef, rider: u128, horse: u128) {
        assert!(restore_expected(level, rider, horse, [393, 120, -118]));
        NAV.with(|nav| {
            let mut nav = nav.borrow_mut();
            let trip = nav.trips.iter_mut().find(|trip| trip.rider == rider).unwrap();
            trip.goal = Some([439, 120, -118]);
            trip.exit_requested = false;
        });
    }

    #[test]
    fn cancellation_retries_unavailable_or_refused_stop_before_safe_exit() {
        reset();
        let level = level();
        start_riding(level, 5, 50);
        start_riding(level, 6, 60);
        assert!(request_walk(level, 5, [387, 120, -118], Some(true)));

        let mut host = ExitHost { stop: OwnedStop::Retry, calls: Vec::new() };
        host.tick(level);
        host.stop = OwnedStop::Retry;
        host.tick(level);
        assert_eq!(host.calls, [("stop", 50), ("stop", 50)]);
        host.stop = OwnedStop::Cleared;
        host.tick(level);
        host.tick(level);
        assert_eq!(host.calls, [("stop", 50), ("stop", 50), ("stop", 50), ("safe exit", 50)]);
        assert!(NAV.with(|nav| nav.borrow().trips.iter().any(|trip| trip.horse == 60 && !trip.exit_requested)));
        reset();
    }

    #[test]
    fn cancellation_does_not_dismount_a_foreign_vehicle_or_restop_a_normal_exit() {
        reset();
        let level = level();
        start_riding(level, 5, 50);
        start_riding(level, 6, 60);
        assert!(request_walk(level, 5, [387, 120, -118], Some(true)));
        NAV.with(|nav| nav.borrow_mut().trips[1].exit_requested = true);
        let mut host = ExitHost { stop: OwnedStop::ForeignVehicle, calls: Vec::new() };
        host.tick(level);
        assert_eq!(host.calls, [("stop", 50), ("release stale", 50), ("safe exit", 60)]);
        reset();
    }

    #[test]
    fn cancellation_never_bypasses_a_pending_stop() {
        reset();
        let level = level();
        start_riding(level, 5, 50);
        start_riding(level, 6, 60);
        assert!(request_walk(level, 5, [387, 120, -118], Some(true)));
        let mut host = ExitHost { stop: OwnedStop::Retry, calls: Vec::new() };
        host.tick(level);
        host.tick(level);
        assert_eq!(host.calls, [("stop", 50), ("stop", 50)]);
        host.tick(level);
        assert_eq!(host.calls, [("stop", 50), ("stop", 50), ("stop", 50)]);
        assert!(request_walk(level, 6, [387, 120, -118], Some(false)));
        host.stop = OwnedStop::Cleared;
        host.tick(level);
        assert_eq!(host.calls[3..], [("stop", 50), ("safe exit", 50), ("stop", 60), ("safe exit", 60)]);
        reset();
    }

    #[test]
    fn a_failed_ride_cools_down_only_that_rider() {
        reset();
        let level = level();
        assert!(!cooling(level, 1, 0));
        start_cooldown(level, 1, 100);
        assert!(cooling(level, 1, 101));
        assert!(!cooling(level, 2, 101));
        assert!(!cooling(level, 1, 100 + crate::core::animals::horse::COOLDOWN_TICKS));
        reset();
    }

    #[test]
    fn restored_identity_does_not_take_over_a_different_vehicle() {
        reset();
        let level = level();
        assert!(restore_expected(level, 31, 41, [7, 8, 9]));
        assert!(!restore_expected(level, 31, 42, [7, 8, 9]));
        assert!(!restore_expected(level, 32, 41, [7, 8, 9]));
        let mut host = ScriptedRide { rider: 31, vehicle: Some(42), refuse: false, verify: false, calls: 0 };
        dispatch(level, |horses, trip| {
            assert_eq!(trip.last_good, [7, 8, 9]);
            host.exit(horses, trip)
        });
        assert_eq!(host.vehicle, Some(42));
        assert!(request_walk(level, 31, [0, 0, 0], Some(true)));
        reset();
    }
}
