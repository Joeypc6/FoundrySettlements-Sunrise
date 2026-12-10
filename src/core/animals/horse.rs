use super::{Flags, Order, Owner};
use crate::core::Pos;

pub const MIN_TRIP_BLOCKS: i128 = 32;

pub fn rider_eligible(working_legs: u8, working_hands: u8) -> bool {
    working_legs >= 1 || working_hands >= 2
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountState { Unknown, Off, AssignedHorse, OtherVehicle }

pub fn release_reservation(state: MountState) -> bool {
    matches!(state, MountState::Off | MountState::OtherVehicle)
}

pub fn is_saddle(item_id: Option<&str>) -> bool {
    item_id == Some("minecraft:saddle")
}

#[derive(Clone, Copy, Debug)]
pub struct Horse {
    pub entity: u32,
    pub is_horse: bool,
    pub position: Pos,
    pub flags: Flags,
    pub order: Order,
    pub saddled: bool,
    pub occupied: bool,
    pub busy: bool,
    pub alive: bool,
}

fn distance_sq(a: Pos, b: Pos) -> i128 {
    a.into_iter().zip(b).map(|(x, y)| (i128::from(x) - i128::from(y)).pow(2)).sum()
}

pub fn eligible(horse: &Horse, colony: u32) -> bool {
    colony != 0 && horse.is_horse && horse.flags.tamed && horse.flags.owner == Some(Owner::Colony(colony))
        && !horse.flags.downed && !horse.flags.corpse && !horse.flags.baby
        && horse.order == Order::Free && horse.saddled && !horse.occupied && !horse.busy && horse.alive
}

pub fn select(horses: &[Horse], colony: u32, start: Pos, destination: Pos) -> Option<u32> {
    let trip = distance_sq(start, destination);
    if trip < MIN_TRIP_BLOCKS * MIN_TRIP_BLOCKS {
        return None;
    }
    horses.iter().filter(|h| eligible(h, colony))
        .filter(|h| distance_sq(start, h.position) < trip)
        .min_by_key(|h| (distance_sq(start, h.position), h.entity))
        .map(|h| h.entity)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Approaching,
    Riding,
    Dismounting,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Approach,
    Mount,
    Travel,
    Dismount,
    Done,
}

#[derive(Clone, Copy, Debug)]
pub struct Ride {
    pub horse: u32,
    pub phase: Phase,
}

impl Ride {
    pub fn new(horse: u32) -> Self { Self { horse, phase: Phase::Approaching } }

    pub fn step(&mut self, available: bool, near: bool, mounted: bool, arrived: bool, cancelled: bool) -> Step {
        if self.phase == Phase::Finished { return Step::Done; }
        if cancelled || !available || arrived {
            self.phase = if mounted { Phase::Dismounting } else { Phase::Finished };
        }
        match self.phase {
            Phase::Approaching if mounted => { self.phase = Phase::Riding; Step::Travel }
            Phase::Approaching if near => Step::Mount,
            Phase::Approaching => Step::Approach,
            Phase::Riding if mounted => Step::Travel,
            Phase::Riding => { self.phase = Phase::Finished; Step::Done }
            Phase::Dismounting if mounted => Step::Dismount,
            Phase::Dismounting => { self.phase = Phase::Finished; Step::Done }
            Phase::Finished => Step::Done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horse() -> Horse {
        Horse { entity: 7, is_horse: true, position: [2, 0, 0], flags: Flags { tamed: true, owner: Some(Owner::Colony(3)), ..Flags::default() },
            order: Order::Free, saddled: true, occupied: false, busy: false, alive: true }
    }

    #[test]
    fn only_available_colony_horses_are_eligible() {
        let h = horse();
        assert!(eligible(&h, 3));
        assert!(!eligible(&h, 4));
        let mut cases = Vec::new();
        let mut x = h; x.is_horse = false; cases.push(x);
        let mut x = h; x.flags.tamed = false; cases.push(x);
        let mut x = h; x.flags.owner = Some(Owner::Player(3)); cases.push(x);
        let mut x = h; x.flags.downed = true; cases.push(x);
        let mut x = h; x.flags.corpse = true; cases.push(x);
        let mut x = h; x.flags.baby = true; cases.push(x);
        let mut x = h; x.order = Order::Stay; cases.push(x);
        let mut x = h; x.order = Order::Follow; cases.push(x);
        let mut x = h; x.saddled = false; cases.push(x);
        let mut x = h; x.occupied = true; cases.push(x);
        let mut x = h; x.busy = true; cases.push(x);
        let mut x = h; x.alive = false; cases.push(x);
        assert!(cases.iter().all(|x| !eligible(x, 3)));
    }

    #[test]
    fn selects_nearest_horse_only_for_long_trips() {
        let h = horse();
        let mut farther = h; farther.entity = 8; farther.position = [5, 0, 0];
        assert_eq!(select(&[farther, h], 3, [0, 0, 0], [32, 0, 0]), Some(7));
        assert_eq!(select(&[h], 3, [0, 0, 0], [31, 0, 0]), None);
        let mut distant = h; distant.position = [40, 0, 0];
        assert_eq!(select(&[distant], 3, [0, 0, 0], [32, 0, 0]), None);
    }

    #[test]
    fn waits_for_mount_and_dismount_and_cancels_safely() {
        let mut ride = Ride::new(7);
        assert_eq!(ride.step(true, false, false, false, false), Step::Approach);
        assert_eq!(ride.step(true, true, false, false, false), Step::Mount);
        assert_eq!(ride.step(true, true, true, false, false), Step::Travel);
        assert_eq!(ride.step(true, true, true, false, true), Step::Dismount);
        assert_eq!(ride.step(true, true, true, false, false), Step::Dismount);
        assert_eq!(ride.step(true, true, false, false, false), Step::Done);
        let mut ride = Ride::new(7);
        assert_eq!(ride.step(false, false, false, false, false), Step::Done);
    }

    #[test]
    fn riding_requires_a_leg_or_both_hands() {
        assert!(!rider_eligible(0, 0));
        assert!(!rider_eligible(0, 1));
        assert!(rider_eligible(0, 2));
        assert!(rider_eligible(1, 0));
    }

    #[test]
    fn reservation_survives_unknown_and_assigned_mount() {
        assert!(!release_reservation(MountState::Unknown));
        assert!(!release_reservation(MountState::AssignedHorse));
        assert!(release_reservation(MountState::Off));
        assert!(release_reservation(MountState::OtherVehicle));
    }

    #[test]
    fn saddle_must_be_the_exact_item() {
        assert!(is_saddle(Some("minecraft:saddle")));
        assert!(!is_saddle(None));
        assert!(!is_saddle(Some("minecraft:horse_armor")));
        assert!(!is_saddle(Some("other:saddle")));
    }
}
