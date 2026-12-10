use crate::core::animals::horse::{self, Horse, Ride, Step};
use crate::core::Pos;
use mod_api::*;
use std::ops::ControlFlow;

const STUCK_TICKS: u64 = 200;

struct Trip {
    level: LevelRef,
    rider: u128,
    horse: u128,
    ride: Ride,
    last_position: [f64; 3],
    last_progress: u64,
    cancelled: bool,
}

#[derive(Default)]
pub struct HorseTrips {
    trips: Vec<Trip>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Walking, Active, Finished }

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

fn point(pos: Pos) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5]
}

fn available(host: &mut dyn ServerHost, horse: EntityRef, rider: EntityRef, colony: u32) -> bool {
    let Some(data) = super::read(host, horse) else { return false };
    let Some(position) = horse.position(&*host) else { return false };
    let saddled = host.living(horse).and_then(|living| living.with_equipment(&*host, EquipmentSlot::Saddle, |stack| stack.project()).flatten()).is_some();
    let mut occupied = false;
    if horse.visit_passengers(&*host, &mut |passenger| {
        if passenger != rider { occupied = true; }
        ControlFlow::Continue(())
    }).is_err() { return false; }
    horse::eligible(&Horse {
        entity: horse.id(),
        is_horse: crate::engine::kind_of(&*host, horse) == "minecraft:horse",
        position: position.map(|v| v.floor() as i32),
        flags: super::table::get(horse.id()),
        order: data.order,
        saddled,
        occupied,
        busy: false,
        alive: horse.is_alive(&*host) == Some(true),
    }, colony)
}

impl HorseTrips {
    pub fn cancel(&mut self, level: LevelRef, rider: u128) {
        if let Some(trip) = self.trips.iter_mut().find(|t| t.level == level && t.rider == rider) {
            trip.cancelled = true;
        }
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse: EntityRef,
        colony: u32, destination: Pos, now: u64, working_legs: u8, working_hands: u8, danger: bool) -> Outcome {
        let (Some(rider_id), Some(horse_id)) = (rider.uuid(host), horse.uuid(host)) else { return Outcome::Walking };
        let existing = self.trips.iter().position(|t| t.level == level && t.rider == rider_id);
        if existing.is_none() {
            if danger || !horse::rider_eligible(working_legs, working_hands)
                || self.trips.iter().any(|t| t.level == level && t.horse == horse_id)
                || rider.vehicle(&*host).is_some() || !available(host, horse, rider, colony) { return Outcome::Walking; }
            let (Some(start), Some(horse_pos)) = (rider.position(&*host), horse.position(&*host)) else { return Outcome::Walking };
            let target = point(destination);
            if distance_sq(start, target) < (horse::MIN_TRIP_BLOCKS * horse::MIN_TRIP_BLOCKS) as f64
                || distance_sq(start, horse_pos) >= distance_sq(start, target) { return Outcome::Walking; }
            self.trips.push(Trip { level, rider: rider_id, horse: horse_id, ride: Ride::new(horse.id()), last_position: start, last_progress: now, cancelled: false });
        }
        let index = self.trips.iter().position(|t| t.level == level && t.rider == rider_id).unwrap();
        let trip = &mut self.trips[index];
        let mounted = rider.vehicle(&*host) == Some(horse);
        let valid = trip.horse == horse_id && rider.level(&*host) == Some(level) && horse.level(&*host) == Some(level)
            && rider.is_alive(&*host) == Some(true) && available(host, horse, rider, colony)
            && horse::rider_eligible(working_legs, working_hands);
        let position = if mounted { horse.position(&*host) } else { rider.position(&*host) };
        if let Some(pos) = position {
            if distance_sq(pos, trip.last_position) >= 0.25 { trip.last_position = pos; trip.last_progress = now; }
        }
        let stuck = now.saturating_sub(trip.last_progress) >= STUCK_TICKS;
        let near = rider.position(&*host).zip(horse.position(&*host)).is_some_and(|(a, b)| distance_sq(a, b) <= 4.0);
        let arrived = horse.position(&*host).is_some_and(|p| distance_sq(p, point(destination)) <= 4.0);
        let step = trip.ride.step(valid, near, mounted, arrived, trip.cancelled || danger || stuck);
        match step {
            Step::Approach => {
                if let Some(pos) = horse.position(&*host) {
                    crate::engine::pathing::walk(host, level, rider, pos.map(|v| v.floor() as i32), 1.0, now, None);
                }
            }
            Step::Mount => { let _ = rider.start_riding(host, horse, false); }
            Step::Travel => {
                crate::engine::pathing::stop(host, level, rider);
                if let Some(mob) = host.mob(rider) {
                    mob.stop(host);
                    let _ = mob.set_target(host, None);
                    let _ = mob.set_brain_target(host, None);
                }
                if let Some(mob) = host.mob(horse) { let _ = mob.move_to(host, point(destination), 1.2); }
            }
            Step::Dismount => {
                if let Some(mob) = host.mob(horse) { mob.stop(host); }
                if host.living(rider).and_then(|living| horse.dismount_location(&*host, living)).is_some() {
                    let _ = rider.stop_riding(host);
                }
            }
            Step::Done => { self.trips.remove(index); return Outcome::Finished; }
        }
        Outcome::Active
    }
}
