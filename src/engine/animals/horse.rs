use crate::core::animals::horse;
use crate::core::Pos;
use mod_api::*;
use std::ops::ControlFlow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitOutcome { Retry, MoveToward(Pos), CheckNextTick, Rescue, Finished }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountOutcome { Mounted, Refused, Recovery }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HorseCandidate { pub horse_uuid: u128, pub approach: Pos }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering { pub accepted: bool, pub position: [f64; 3], pub on_ground: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressStatus { Moving, Waiting, Stuck, Airborne }

pub struct Progress { position: [f64; 3], advanced_at: u64, airborne_since: Option<u64> }

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

impl Progress {
    pub fn new(position: [f64; 3], now: u64) -> Self { Self { position, advanced_at: now, airborne_since: None } }

    pub fn observe(&mut self, state: Steering, now: u64) -> ProgressStatus {
        if !state.position.iter().all(|v| v.is_finite()) { return ProgressStatus::Stuck; }
        if state.on_ground { self.airborne_since = None; } else {
            let since = *self.airborne_since.get_or_insert(now);
            if now.saturating_sub(since) >= 40 { return ProgressStatus::Airborne; }
        }
        if distance_sq(self.position, state.position) >= 0.25 {
            self.position = state.position;
            self.advanced_at = now;
            return ProgressStatus::Moving;
        }
        if now.saturating_sub(self.advanced_at) >= 200 { ProgressStatus::Stuck } else { ProgressStatus::Waiting }
    }
}

fn assigned_vehicle<T: PartialEq>(expected: Option<T>, actual: Option<T>) -> bool {
    matches!((expected, actual), (Some(expected), Some(actual)) if expected == actual)
}

fn safe_cell(host: &dyn Host, level: LevelRef, rider: EntityRef, cell: Pos) -> bool {
    safe_position(host, level, rider, [f64::from(cell[0]) + 0.5, f64::from(cell[1]), f64::from(cell[2]) + 0.5])
}

fn near_exit(position: [f64; 3], exit: Pos) -> bool {
    (position[0] - (f64::from(exit[0]) + 0.5)).abs() <= 1.5
        && (position[2] - (f64::from(exit[2]) + 0.5)).abs() <= 1.5
        && (position[1] - f64::from(exit[1])).abs() <= 1.0
}

fn arrival_exit(steering: Steering, goal: Pos, landing: Option<[f64; 3]>,
    safe_landing: impl FnOnce([f64; 3]) -> bool, safe_side: impl FnMut(Pos) -> bool) -> bool {
    if !steering.on_ground || !horse::arrived(steering.position, goal) { return false; }
    let Some(landing) = landing else { return false };
    if !horse::arrived(landing, goal) || !safe_landing(landing) { return false; }
    let at = steering.position.map(|v| v.floor() as i32);
    horse::find_exit(at, safe_side).is_some_and(|exit| near_exit(landing, exit))
}

fn safe_position(host: &dyn Host, level: LevelRef, rider: EntityRef, target: [f64; 3]) -> bool {
    let Some(position) = rider.position(host) else { return false };
    let Some([min, max]) = rider.bounding_box(host) else { return false };
    let cell = target.map(|v| v.floor() as i32);
    let bounds = [min[0] - position[0] + target[0], min[1] - position[1] + target[1], min[2] - position[2] + target[2],
        max[0] - position[0] + target[0], max[1] - position[1] + target[1], max[2] - position[2] + target[2]];
    if bounds.iter().any(|v| !v.is_finite()) { return false; }
    for x in (bounds[0].floor() as i32)..=(bounds[3].floor() as i32) {
        for z in (bounds[2].floor() as i32)..=(bounds[5].floor() as i32) {
            for y in (bounds[1].floor() as i32 - 1)..=(bounds[4].floor() as i32) {
                let p = [x, y, z];
                if !level.is_loaded(host, p) { return false; }
                let Some(state) = level.block_state(host, p) else { return false };
                if !level.fluid_state(host, p).is_some_and(|fluid| fluid.is_empty()) { return false; }
                let Some(id) = state.block().id(host) else { return false };
                if matches!(id, "minecraft:lava" | "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:bubble_column" | "minecraft:campfire" | "minecraft:soul_campfire") { return false; }
                if y == cell[1] - 1 && host.block_states().collision_is_full_block(state) != Some(true) { return false; }
            }
        }
    }
    level.has_collisions(host, bounds) == Some(false)
}

pub fn eligible_horse(host: &mut dyn ServerHost, horse: EntityRef, colony: u32, busy: bool) -> bool {
    eligible_for(host, horse, None, colony, busy)
}

pub fn is_busy(horse: EntityRef) -> bool { super::trained::is_busy(horse.id().get()) }

fn safe_pre_mount_cell(position: [f64; 3], mut safe: impl FnMut([f64; 3], Pos) -> bool) -> Option<Pos> {
    if !position.iter().all(|v| v.is_finite()) { return None; }
    let cell = position.map(|v| v.floor() as i32);
    safe(position, cell).then_some(cell)
}

pub fn safe_pre_mount(host: &dyn ServerHost, level: LevelRef, rider_uuid: u128) -> Option<Pos> {
    let rider = level.entity_by_uuid(host, EntityUuid(rider_uuid))?;
    if rider.level(host) != Some(level) || rider.is_passenger(host) != Some(false) { return None; }
    safe_pre_mount_cell(rider.position(host)?, |position, cell| {
        safe_position(host, level, rider, position) && safe_cell(host, level, rider, cell)
    })
}

fn eligible_for(host: &mut dyn ServerHost, horse: EntityRef, rider: Option<EntityRef>, colony: u32, busy: bool) -> bool {
    let Some(data) = super::read(host, horse) else { return false };
    let Some(position) = horse.position(&*host) else { return false };
    let Some(living) = host.living(horse) else { return false };
    let Some(tags) = horse.tags(&*host) else { return false };
    let saddle = living.with_equipment(&*host, EquipmentSlot::Saddle, |stack| stack.project()).flatten();
    let mut flags = super::table::get(horse.id().get());
    flags.owner = data.owner;
    flags.tamed = living.is_tamed(&*host) == Some(true) || tags.contains(crate::core::animals::TAG_TAMED);
    flags.downed = tags.contains(crate::core::animals::TAG_DOWNED);
    flags.corpse = tags.contains(crate::core::animals::TAG_CORPSE);
    flags.baby = living.baby(&*host) != Some(false);
    let occupied = if let Some(rider) = rider {
        let mut seen_rider = false;
        let mut other = false;
        if horse.visit_passengers(&*host, &mut |passenger| {
            if passenger == rider { seen_rider = true; } else { other = true; }
            ControlFlow::Continue(())
        }).is_err() { return false; }
        horse.is_vehicle(&*host) != Some(true) || !seen_rider || other
    } else { horse.is_vehicle(&*host) != Some(false) };
    horse::eligible(&horse::Horse {
        entity: horse.id().get(),
        is_horse: crate::engine::kind_of(&*host, horse) == "minecraft:horse",
        position: position.map(|v| v.floor() as i32),
        flags,
        order: data.order,
        saddled: horse::is_saddle(saddle.as_ref().and_then(|s| s.item().id(&*host))),
        occupied,
        busy,
        alive: horse.is_alive(&*host) == Some(true),
    }, colony)
}

struct Reservation {
    level: LevelRef,
    rider_uuid: u128,
    horse_uuid: u128,
    retry_since: Option<u64>,
    verify: bool,
    approaching: bool,
    return_navigation: ExitNavigation,
}

#[derive(Default)]
struct ExitNavigation(bool);

impl ExitNavigation {
    fn moved(&mut self, accepted: bool) { self.0 |= accepted; }

    fn ready(&mut self, stop: impl FnOnce() -> bool) -> bool {
        if self.0 && !stop() { return false; }
        self.0 = false;
        true
    }

    fn release<C: ?Sized>(&mut self, context: &mut C, stop: impl FnOnce(&mut C) -> bool, dismount: impl FnOnce(&mut C)) -> bool {
        if !self.ready(|| stop(context)) { return false; }
        dismount(context);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedStop { Cleared, Retry, ForeignVehicle }

fn settle_owned_waypoint(on_expected: bool, on_foreign: bool, has_rider: bool, has_other: bool,
    occupied: Option<bool>, stop: impl FnOnce() -> bool) -> OwnedStop {
    if has_rider != on_expected { return OwnedStop::Retry; }
    let cleared = if on_foreign { OwnedStop::ForeignVehicle } else { OwnedStop::Cleared };
    if has_other { return cleared; }
    if occupied == Some(on_expected) && stop() { cleared } else { OwnedStop::Retry }
}

/// Stop only navigation owned by this reservation. The caller verifies that the
/// reservation still names this pair before invoking the host.
pub fn stop_owned_waypoint(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse_uuid: u128) -> OwnedStop {
    let Some(mounted) = rider.is_passenger(&*host) else { return OwnedStop::Retry; };
    let (actual, on_foreign) = if mounted {
        let Some(vehicle) = rider.vehicle(&*host) else { return OwnedStop::Retry; };
        let Some(uuid) = vehicle.uuid(host) else { return OwnedStop::Retry; };
        (Some(vehicle), uuid != horse_uuid)
    } else { (None, false) };
    let Some(horse) = level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) else { return OwnedStop::Retry; };
    let on_expected = mounted && !on_foreign;
    if on_expected && actual != Some(horse) { return OwnedStop::Retry; }
    let mut has_rider = false;
    let mut has_other = false;
    if horse.visit_passengers(&*host, &mut |passenger| {
        if passenger == rider { has_rider = true; } else { has_other = true; }
        ControlFlow::Continue(())
    }).is_err() { return OwnedStop::Retry; }
    settle_owned_waypoint(on_expected, on_foreign, has_rider, has_other, horse.is_vehicle(&*host), ||
        host.mob(horse).is_some_and(|mob| mob.stop(host))
            || (level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) == Some(horse)
                && host.mob(horse).and_then(|mob| mob.is_done(&*host)) == Some(true)))
}

#[derive(Default)]
pub struct HorseTrips {
    reservations: Vec<Reservation>,
}

impl HorseTrips {
    pub fn tracked_horse(&self, level: LevelRef, rider_uuid: u128) -> Option<u128> {
        self.reservations.iter().find(|r| r.level == level && r.rider_uuid == rider_uuid).map(|r| r.horse_uuid)
    }

    pub fn abandon_expected(&mut self, level: LevelRef, rider_uuid: u128, horse_uuid: u128) {
        self.reservations.retain(|r| r.level != level || r.rider_uuid != rider_uuid || r.horse_uuid != horse_uuid);
    }

    pub fn reserve_approach(&mut self, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
        if self.reservations.iter().any(|r| r.level == level && (r.rider_uuid == rider_uuid || r.horse_uuid == horse_uuid)) {
            return false;
        }
        self.reservations.push(Reservation { level, rider_uuid, horse_uuid, retry_since: None, verify: false, approaching: true, return_navigation: ExitNavigation::default() });
        true
    }

    fn approach_index(&self, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> Option<usize> {
        self.reservations.iter().position(|r| r.level == level && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid && r.approaching)
    }

    pub fn release_approach(&mut self, host: &dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
        let Some(index) = self.approach_index(level, rider_uuid, horse_uuid) else { return false };
        let Some(rider) = level.entity_by_uuid(host, EntityUuid(rider_uuid)) else { return false };
        if rider.level(host) != Some(level) || rider.is_passenger(host) != Some(false) { return false; }
        self.reservations.remove(index);
        true
    }

    pub fn select(&self, host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, colony: u32,
        destination: Pos, busy: impl Fn(EntityRef) -> bool) -> Option<HorseCandidate> {
        let rider_uuid = rider.uuid(host)?;
        if self.tracked_horse(level, rider_uuid).is_some() || rider.level(&*host) != Some(level)
            || rider.is_alive(&*host) != Some(true) || rider.is_passenger(&*host) != Some(false) { return None; }
        let start = rider.position(&*host)?;
        let goal = destination.map(f64::from);
        if distance_sq(start, goal) < (horse::MIN_TRIP_BLOCKS * horse::MIN_TRIP_BLOCKS) as f64 { return None; }
        let min = [start[0] - 16.0, start[1] - 8.0, start[2] - 16.0];
        let max = [start[0] + 16.0, start[1] + 8.0, start[2] + 16.0];
        let mut candidates = Vec::new();
        level.visit_entities_in(&*host, min, max, &mut |entity| {
            candidates.push(entity);
            if candidates.len() >= 128 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        }).ok()?;
        let mut best: Option<(f64, u128, Pos)> = None;
        for entity in candidates {
            if entity.level(&*host) != Some(level) || !eligible_horse(host, entity, colony, busy(entity))
                || host.mob(entity).and_then(|mob| mob.is_done(&*host)) != Some(true) { continue; }
            let Some(uuid) = entity.uuid(host) else { continue };
            if self.reservations.iter().any(|r| r.level == level && r.horse_uuid == uuid) { continue; }
            let Some(at) = entity.position(&*host) else { continue };
            let distance = distance_sq(start, at);
            if distance >= distance_sq(start, goal) { continue; }
            let Some(approach) = horse::find_exit(at.map(|v| v.floor() as i32), |p| safe_cell(&*host, level, rider, p)) else { continue };
            if best.is_none_or(|(d, id, _)| distance < d || (distance == d && uuid < id)) { best = Some((distance, uuid, approach)); }
        }
        best.map(|(_, horse_uuid, approach)| HorseCandidate { horse_uuid, approach })
    }

    pub fn mount(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128,
        colony: u32, limbs: impl Fn(EntityRef) -> (u8, u8), busy: impl Fn(EntityRef) -> bool) -> MountOutcome {
        let Some(index) = self.approach_index(level, rider_uuid, horse_uuid) else { return MountOutcome::Refused };
        let (Some(rider), Some(mount)) = (level.entity_by_uuid(&*host, EntityUuid(rider_uuid)), level.entity_by_uuid(&*host, EntityUuid(horse_uuid))) else { return MountOutcome::Refused };
        let (legs, hands) = limbs(rider);
        if rider.level(&*host) != Some(level) || mount.level(&*host) != Some(level) || rider.is_alive(&*host) != Some(true)
            || !horse::rider_eligible(legs, hands)
            || rider.is_passenger(&*host) != Some(false) || !eligible_horse(host, mount, colony, busy(mount))
            || host.mob(mount).and_then(|mob| mob.is_done(&*host)) != Some(true) { return MountOutcome::Refused; }
        let (Some(a), Some(b)) = (rider.position(&*host), mount.position(&*host)) else { return MountOutcome::Refused };
        if distance_sq(a, b) > 4.0 || !safe_position(&*host, level, rider, a) { return MountOutcome::Refused; }
        self.reservations[index].approaching = false;
        let _ = rider.start_riding(host, mount, false);
        let current_rider = level.entity_by_uuid(&*host, EntityUuid(rider_uuid));
        let current_horse = level.entity_by_uuid(&*host, EntityUuid(horse_uuid));
        if current_rider != Some(rider) || current_horse != Some(mount) { return MountOutcome::Recovery; }
        match rider.is_passenger(&*host) {
            Some(false) => {
                self.reservations.retain(|r| !(r.level == level && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid));
                MountOutcome::Refused
            }
            Some(true) if rider.vehicle(&*host) == Some(mount) && self.tracked_horse(level, rider_uuid) == Some(horse_uuid)
                && rider.is_alive(&*host) == Some(true) && { let (legs, hands) = limbs(rider); horse::rider_eligible(legs, hands) }
                && eligible_for(host, mount, Some(rider), colony, busy(mount)) => MountOutcome::Mounted,
            _ => MountOutcome::Recovery,
        }
    }

    pub fn steer(&self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128,
        colony: u32, goal: Pos, limbs: impl Fn(EntityRef) -> (u8, u8), busy: impl Fn(EntityRef) -> bool) -> Option<Steering> {
        if self.tracked_horse(level, rider_uuid) != Some(horse_uuid) { return None; }
        let rider = level.entity_by_uuid(&*host, EntityUuid(rider_uuid))?;
        let mount = level.entity_by_uuid(&*host, EntityUuid(horse_uuid))?;
        let rider_ok = || { let (legs, hands) = limbs(rider); horse::rider_eligible(legs, hands) };
        if rider.vehicle(&*host) != Some(mount) || rider.is_alive(&*host) != Some(true)
            || !rider_ok() || !eligible_for(host, mount, Some(rider), colony, busy(mount)) { return None; }
        let rider_mob = host.mob(rider)?;
        rider_mob.stop(host);
        let _ = rider_mob.set_target(host, None);
        let _ = rider_mob.set_brain_target(host, None);
        if level.entity_by_uuid(&*host, EntityUuid(rider_uuid)) != Some(rider)
            || level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) != Some(mount)
            || rider.vehicle(&*host) != Some(mount) || self.tracked_horse(level, rider_uuid) != Some(horse_uuid)
            || rider.is_alive(&*host) != Some(true) || !rider_ok() || !eligible_for(host, mount, Some(rider), colony, busy(mount)) { return None; }
        let accepted = host.mob(mount)?.move_to(host, [f64::from(goal[0]) + 0.5, f64::from(goal[1]), f64::from(goal[2]) + 0.5], 1.2);
        if level.entity_by_uuid(&*host, EntityUuid(rider_uuid)) != Some(rider)
            || level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) != Some(mount)
            || rider.vehicle(&*host) != Some(mount) || self.tracked_horse(level, rider_uuid) != Some(horse_uuid)
            || rider.is_alive(&*host) != Some(true) || !rider_ok() || !eligible_for(host, mount, Some(rider), colony, busy(mount)) {
            if level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) == Some(mount) {
                if let Some(mob) = host.mob(mount) { mob.stop(host); }
            }
            return None;
        }
        Some(Steering { accepted, position: mount.position(&*host)?, on_ground: mount.on_ground(&*host) == Some(true) })
    }

    pub fn safe_last_good(&self, host: &dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> Option<Pos> {
        if self.tracked_horse(level, rider_uuid) != Some(horse_uuid) { return None; }
        let rider = level.entity_by_uuid(host, EntityUuid(rider_uuid))?;
        let mount = level.entity_by_uuid(host, EntityUuid(horse_uuid))?;
        if rider.vehicle(host) != Some(mount) || mount.on_ground(host) != Some(true) { return None; }
        let cell = mount.position(host)?.map(|v| v.floor() as i32);
        safe_cell(host, level, rider, cell).then_some(cell)
    }

    pub fn can_finish_ride(&self, host: &dyn ServerHost, level: LevelRef, rider_uuid: u128,
        horse_uuid: u128, steering: Steering, goal: Pos) -> bool {
        if !steering.on_ground || !horse::arrived(steering.position, goal) { return false; }
        let Some(rider) = level.entity_by_uuid(host, EntityUuid(rider_uuid)) else { return false };
        let Some(mount) = level.entity_by_uuid(host, EntityUuid(horse_uuid)) else { return false };
        if rider.vehicle(host) != Some(mount) { return false; }
        // The engine chooses the side. A horse inside the arrival radius can leave its rider outside it.
        let landing = host.living(rider).and_then(|living| mount.dismount_location(host, living));
        arrival_exit(steering, goal, landing, |pos| safe_position(host, level, rider, pos),
            |cell| safe_cell(host, level, rider, cell))
    }

    pub fn restore_expected(&mut self, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
        if let Some(existing) = self.reservations.iter().find(|r| r.level == level && r.rider_uuid == rider_uuid) {
            return existing.horse_uuid == horse_uuid && !existing.approaching;
        }
        if self.reservations.iter().any(|r| r.level == level && r.horse_uuid == horse_uuid) { return false; }
        self.reservations.push(Reservation { level, rider_uuid, horse_uuid, retry_since: None, verify: false, approaching: false, return_navigation: ExitNavigation::default() });
        true
    }

    pub fn track_mounted(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse: EntityRef) -> bool {
        let (Some(rider_uuid), Some(horse_uuid)) = (rider.uuid(host), horse.uuid(host)) else { return false };
        if rider.level(&*host) != Some(level) || horse.level(&*host) != Some(level)
            || rider.vehicle(&*host) != Some(horse) {
            return false;
        }
        self.restore_expected(level, rider_uuid, horse_uuid)
    }

    pub fn move_exit_toward(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128, target: Pos) {
        let Some(reservation) = self.reservations.iter_mut()
            .find(|r| r.level == level && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid) else { return; };
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(rider_uuid)) else { return; };
        let Some(horse) = level.entity_by_uuid(&*host, EntityUuid(horse_uuid)) else { return; };
        if rider.is_passenger(&*host) != Some(true) || rider.vehicle(&*host) != Some(horse) { return; }
        let mut other = false;
        let mut seen_rider = false;
        if horse.visit_passengers(&*host, &mut |passenger| {
            if passenger == rider { seen_rider = true; } else { other = true; }
            ControlFlow::Continue(())
        }).is_err() || !seen_rider || other { return; }
        if let Some(mob) = host.mob(horse) {
            reservation.return_navigation.moved(mob.move_to(host,
                [f64::from(target[0]) + 0.5, f64::from(target[1]), f64::from(target[2]) + 0.5], 1.0));
        }
    }

    pub fn finish_foreign_navigation(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef,
        rider_uuid: u128, horse_uuid: u128) -> bool {
        self.reservations.iter_mut().find(|r| r.level == level && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid)
            .is_none_or(|reservation| reservation.return_navigation.ready(||
                stop_owned_waypoint(host, level, rider, horse_uuid) == OwnedStop::ForeignVehicle))
    }

    pub fn safe_exit(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128, last_good: Pos, now: u64) -> ExitOutcome {
        let Some(index) = self.reservations.iter().position(|r| r.level == level && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid) else { return ExitOutcome::Retry };
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(rider_uuid)) else { return ExitOutcome::Retry };
        let horse = level.entity_by_uuid(&*host, EntityUuid(horse_uuid));
        let passenger = rider.is_passenger(&*host);
        if passenger == Some(false) && !self.reservations[index].return_navigation.ready(||
            stop_owned_waypoint(host, level, rider, horse_uuid) == OwnedStop::Cleared) { return ExitOutcome::Retry; }
        match passenger {
            None => return ExitOutcome::Retry,
            Some(false) if self.reservations[index].verify => {
                let Some(pos) = rider.position(&*host) else { return ExitOutcome::Rescue };
                self.reservations.remove(index);
                return if safe_position(&*host, level, rider, pos) { ExitOutcome::Finished } else { ExitOutcome::Rescue };
            }
            Some(false) => {
                let Some(pos) = rider.position(&*host) else { return ExitOutcome::Rescue };
                if safe_position(&*host, level, rider, pos) { self.reservations[index].verify = true; return ExitOutcome::CheckNextTick; }
                if safe_cell(&*host, level, rider, last_good) {
                    let _ = rider.teleport_to(host, [f64::from(last_good[0]) + 0.5, f64::from(last_good[1]), f64::from(last_good[2]) + 0.5], None);
                    self.reservations[index].verify = true;
                    return ExitOutcome::CheckNextTick;
                }
                self.reservations.remove(index);
                return ExitOutcome::Rescue;
            }
            Some(true) => {}
        }
        let actual = rider.vehicle(&*host);
        if !assigned_vehicle(horse, actual) { return ExitOutcome::Retry; }
        let Some(horse) = horse else { return ExitOutcome::Retry };
        let Some(position) = horse.position(&*host) else { return ExitOutcome::Retry };
        let at = position.map(|v| v.floor() as i32);
        let Some(exit) = horse::find_exit(at, |cell| safe_cell(&*host, level, rider, cell)) else {
            let since = *self.reservations[index].retry_since.get_or_insert(now);
            return if now.saturating_sub(since) >= 100 { ExitOutcome::MoveToward(last_good) } else { ExitOutcome::Retry };
        };
        if !self.reservations[index].return_navigation.release(host,
            |host| stop_owned_waypoint(host, level, rider, horse_uuid) == OwnedStop::Cleared,
            |host| { let _ = rider.stop_riding(host); }) { return ExitOutcome::Retry; }
        let mounted = rider.is_passenger(&*host);
        let actual = rider.position(&*host);
        let safe = actual.is_some_and(|pos| safe_position(&*host, level, rider, pos));
        let near = actual.is_some_and(|pos| near_exit(pos, exit));
        match horse::after_exit(mounted, safe, near) {
            horse::AfterExit::Retain => ExitOutcome::Retry,
            horse::AfterExit::Verify => { self.reservations[index].verify = true; ExitOutcome::CheckNextTick }
            horse::AfterExit::Repair => {
                let destination = horse::repair_destination(exit, last_good, |p| safe_cell(&*host, level, rider, p));
                if let Some(p) = destination {
                    let _ = rider.teleport_to(host, [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5], None);
                    self.reservations[index].verify = true;
                    ExitOutcome::CheckNextTick
                } else {
                    self.reservations.remove(index);
                    ExitOutcome::Rescue
                }
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_mount_stops_before_dismount_after_a_safe_landing_is_found() {
        let mut navigation = ExitNavigation::default();
        let mut calls = vec!["move toward last good"];
        navigation.moved(true);
        navigation.moved(false); // A failed refresh does not erase the active return waypoint.
        calls.push("safe landing found");
        assert!(!navigation.release(&mut calls, |calls| { calls.push("stop refused"); false },
            |_| panic!("dismounted before stopping")));
        assert!(navigation.release(&mut calls, |calls| { calls.push("stop accepted"); true },
            |calls| calls.push("dismount")));
        assert_eq!(calls, ["move toward last good", "safe landing found", "stop refused", "stop accepted", "dismount"]);
        assert!(navigation.ready(|| panic!("stop must not be repeated after confirmation")));
    }

    #[test]
    fn external_dismount_cleans_owned_navigation_only_while_the_horse_is_empty() {
        let mut navigation = ExitNavigation::default();
        navigation.moved(true);
        assert!(!navigation.ready(|| settle_owned_waypoint(false, false, false, false, None,
            || panic!("unconfirmed occupancy")) == OwnedStop::Cleared));
        assert!(!navigation.ready(|| settle_owned_waypoint(false, false, false, false, Some(false),
            || false) == OwnedStop::Cleared));
        assert!(navigation.ready(|| settle_owned_waypoint(false, false, false, false, Some(false),
            || true) == OwnedStop::Cleared));

        navigation.moved(true);
        assert!(navigation.ready(|| settle_owned_waypoint(false, false, false, true, Some(true),
            || panic!("new occupant's mount must not be stopped")) == OwnedStop::Cleared));
        assert_eq!(settle_owned_waypoint(false, true, false, true, Some(true),
            || panic!("new occupant's mount must not be stopped")), OwnedStop::ForeignVehicle);
        assert_eq!(settle_owned_waypoint(false, true, false, false, Some(false), || true), OwnedStop::ForeignVehicle);
    }

    #[test]
    fn arrival_waits_until_the_engine_landing_is_inside_the_goal_radius() {
        let goal = [439, 120, -118];
        let mut steering = Steering {
            accepted: true,
            position: [435.78813304268675, 120.0, -117.0001032996615],
            on_ground: true,
        };
        let mut landing = [435.6001378276234, 120.0, -116.0018561002407];
        assert!(horse::arrived(steering.position, goal));
        assert!(!horse::arrived(landing, goal));
        assert!(!arrival_exit(steering, goal, Some(landing), |_| true, |_| true));

        steering.position[0] += 1.0;
        landing[0] += 1.0;
        assert!(arrival_exit(steering, goal, Some(landing), |_| true, |_| true));
    }

    #[test]
    fn arrival_requires_ground_and_both_engine_and_fallback_clearance() {
        let goal = [439, 120, -118];
        let steering = Steering { accepted: true, position: [439.5, 120.0, -117.5], on_ground: true };
        let landing = Some([439.5, 120.0, -116.5]);
        assert!(arrival_exit(steering, goal, landing, |_| true, |cell| cell == [439, 120, -117]));
        assert!(!arrival_exit(steering, goal, landing, |_| false, |_| true));
        assert!(!arrival_exit(steering, goal, landing, |_| true, |_| false));
        assert!(!arrival_exit(steering, goal, None, |_| true, |_| true));
        assert!(!arrival_exit(Steering { on_ground: false, ..steering }, goal, landing, |_| true, |_| true));
        assert!(!arrival_exit(Steering { position: [434.0, 120.0, -117.5], ..steering }, goal, landing, |_| true, |_| true));
        assert!(!arrival_exit(steering, goal, Some([439.5, 121.5, -117.5]), |_| true, |_| true));
    }

    #[test]
    fn restores_only_the_expected_assignment_without_conflicts() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let other = LevelRef::new(WorldEpoch::new(1), DimensionKey::NETHER);
        let mut trips = HorseTrips::default();
        assert_eq!(trips.tracked_horse(level, 1), None);
        assert!(trips.restore_expected(level, 1, 10));
        assert!(trips.restore_expected(level, 1, 10));
        assert!(!trips.restore_expected(level, 1, 11));
        assert!(!trips.restore_expected(level, 2, 10));
        assert!(trips.restore_expected(other, 2, 10));
        assert_eq!(trips.tracked_horse(level, 1), Some(10));
        assert_eq!(trips.tracked_horse(level, 2), None);
    }

    #[test]
    fn approach_reservations_are_exclusive_and_identity_bound() {
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let other = LevelRef::new(WorldEpoch::new(1), DimensionKey::NETHER);
        let mut trips = HorseTrips::default();
        assert!(trips.reserve_approach(level, 1, 10));
        assert!(!trips.reserve_approach(level, 1, 10));
        assert!(!trips.reserve_approach(level, 1, 11));
        assert!(!trips.reserve_approach(level, 2, 10));
        assert!(trips.reserve_approach(other, 1, 10));
        assert!(trips.approach_index(level, 1, 10).is_some());
        assert!(trips.approach_index(level, 1, 11).is_none());
        assert!(trips.approach_index(level, 2, 10).is_none());
        assert!(!trips.restore_expected(level, 1, 10));
        trips.reservations[0].approaching = false;
        assert!(trips.approach_index(level, 1, 10).is_none());
        assert!(trips.restore_expected(level, 1, 10));
    }

    #[test]
    fn pre_mount_position_requires_safe_actual_and_recovery_cell() {
        assert_eq!(safe_pre_mount_cell([1.2, 4.0, -0.2], |_, _| true), Some([1, 4, -1]));
        assert_eq!(safe_pre_mount_cell([1.2, 4.0, -0.2], |_, _| false), None);
        assert_eq!(safe_pre_mount_cell([f64::NAN, 4.0, 0.0], |_, _| true), None);
    }

    #[test]
    fn unknown_or_wrong_vehicle_never_authorizes_dismount() {
        assert!(assigned_vehicle(Some(10), Some(10)));
        assert!(!assigned_vehicle(Some(10), Some(11)));
        assert!(!assigned_vehicle(Some(10), None));
        assert!(!assigned_vehicle(None, Some(10)));
        assert!(!assigned_vehicle::<u32>(None, None));
    }

    #[test]
    fn accepted_navigation_does_not_count_as_motion() {
        let mut progress = Progress::new([0.0, 0.0, 0.0], 0);
        let mut state = Steering { accepted: true, position: [0.0, 0.0, 0.0], on_ground: true };
        assert_eq!(progress.observe(state, 199), ProgressStatus::Waiting);
        assert_eq!(progress.observe(state, 200), ProgressStatus::Stuck);
        state.position[0] = 0.5;
        assert_eq!(progress.observe(state, 201), ProgressStatus::Moving);
        state.on_ground = false;
        assert_eq!(progress.observe(state, 202), ProgressStatus::Waiting);
        assert_eq!(progress.observe(state, 242), ProgressStatus::Airborne);
    }
}
