use std::cell::RefCell;

use mod_api::*;

use crate::core::Pos;
use super::animals::horse::{ExitOutcome, HorseTrips};

#[derive(Clone, Copy)]
struct Trip {
    level: LevelRef,
    rider: u128,
    horse: u128,
    last_good: Pos,
    rescue: bool,
    exit_requested: bool,
}

#[derive(Default)]
struct Navigation {
    trips: Vec<Trip>,
    horses: HorseTrips,
    dispatching: bool,
}

thread_local! {
    static NAV: RefCell<Navigation> = RefCell::new(Navigation::default());
}

pub fn track_mounted(host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse: EntityRef, last_good: Pos) -> bool {
    let (Some(rider_uuid), Some(horse_uuid)) = (rider.uuid(&*host), horse.uuid(&*host)) else { return false };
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
            nav.trips.push(Trip { level, rider: rider_uuid, horse: horse_uuid, last_good, rescue: false, exit_requested: false });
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
        nav.trips.push(Trip { level, rider, horse, last_good, rescue: false, exit_requested: true });
        true
    })
}

fn blocks_walk(tracked: bool, passenger: Option<bool>) -> bool {
    tracked || passenger != Some(false)
}

pub fn block_walk(host: &dyn ServerHost, level: LevelRef, rider: EntityRef) -> bool {
    let Some(uuid) = rider.uuid(host) else { return true };
    let tracked = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if let Some(trip) = nav.trips.iter_mut().find(|t| t.level == level && t.rider == uuid) {
            trip.exit_requested = true;
            true
        } else { false }
    });
    blocks_walk(tracked, rider.is_passenger(host))
}

pub fn take_recovery(host: &dyn ServerHost, level: LevelRef, rider: EntityRef) -> bool {
    let Some(uuid) = rider.uuid(host) else { return false };
    if rider.is_passenger(host) != Some(false) { return false; }
    NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        nav.trips.iter_mut().find(|t| t.level == level && t.rider == uuid).is_some_and(|t| std::mem::take(&mut t.rescue))
    })
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let Some((mut horses, trips)) = NAV.with(|nav| {
        let mut nav = nav.borrow_mut();
        if nav.dispatching { return None; }
        nav.dispatching = true;
        Some((std::mem::take(&mut nav.horses), nav.trips.iter().copied().filter(|t| t.level == level && t.exit_requested).collect::<Vec<_>>()))
    }) else { return };
    for trip in trips {
        if horses.tracked_horse(level, trip.rider).is_none() && !horses.restore_expected(level, trip.rider, trip.horse) { continue; }
        let outcome = horses.safe_exit(host, level, trip.rider, trip.last_good, now);
        match outcome {
            ExitOutcome::MoveToward(target) => {
                let rider = level.entity_by_uuid(&*host, EntityUuid(trip.rider));
                let horse = level.entity_by_uuid(&*host, EntityUuid(trip.horse));
                if let (Some(rider), Some(horse)) = (rider, horse) {
                    if rider.is_passenger(&*host) == Some(true) && rider.vehicle(&*host) == Some(horse) && horses.tracked_horse(level, trip.rider) == Some(trip.horse) {
                        if let Some(mob) = host.mob(horse) {
                            let _ = mob.move_to(host, [f64::from(target[0]) + 0.5, f64::from(target[1]), f64::from(target[2]) + 0.5], 1.0);
                        }
                    }
                }
            }
            ExitOutcome::Rescue => {
                let off = level.entity_by_uuid(&*host, EntityUuid(trip.rider)).is_some_and(|r| r.is_passenger(&*host) == Some(false));
                if off { NAV.with(|nav| { if let Some(t) = nav.borrow_mut().trips.iter_mut().find(|t| t.level == level && t.rider == trip.rider) { t.rescue = true; } }); }
            }
            ExitOutcome::Finished => NAV.with(|nav| nav.borrow_mut().trips.retain(|t| t.level != level || t.rider != trip.rider)),
            ExitOutcome::Retry | ExitOutcome::CheckNextTick => {}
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
    use super::blocks_walk;

    #[test]
    fn walking_waits_for_verified_exit_and_blocks_unknown_passengers() {
        assert!(blocks_walk(true, Some(true)));
        assert!(blocks_walk(true, Some(false)));
        assert!(blocks_walk(true, None));
        assert!(blocks_walk(false, Some(true)));
        assert!(blocks_walk(false, None));
        assert!(!blocks_walk(false, Some(false)));
    }
}
