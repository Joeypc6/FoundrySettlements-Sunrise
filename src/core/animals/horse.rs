use super::{Flags, Order, Owner};
use crate::core::Pos;

pub const MIN_TRIP_BLOCKS: i128 = 32;
pub const ARRIVE_BLOCKS: f64 = 4.0;
pub const WAYPOINT_BLOCKS: f64 = 24.0;
pub const COOLDOWN_TICKS: u64 = 1200;

pub fn arrived(position: [f64; 3], goal: Pos) -> bool {
    let (dx, dz) = (position[0] - f64::from(goal[0]) - 0.5, position[2] - f64::from(goal[2]) - 0.5);
    (dx * dx + dz * dz).sqrt() <= ARRIVE_BLOCKS
}

/// A point at most `max` blocks from `position` toward `goal`, so the horse's own path search stays short.
pub fn waypoint(position: [f64; 3], goal: Pos, max: f64) -> Pos {
    let (dx, dz) = (f64::from(goal[0]) + 0.5 - position[0], f64::from(goal[2]) + 0.5 - position[2]);
    let length = (dx * dx + dz * dz).sqrt();
    if !length.is_finite() || length <= max { return goal; }
    let scale = max / length;
    [(position[0] + dx * scale).floor() as i32, position[1].floor() as i32, (position[2] + dz * scale).floor() as i32]
}

pub fn cooling_down(until: Option<u64>, now: u64) -> bool {
    until.is_some_and(|until| now < until)
}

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

pub fn exit_candidates(at: Pos) -> [Pos; 4] {
    [[at[0] + 1, at[1], at[2]], [at[0] - 1, at[1], at[2]],
     [at[0], at[1], at[2] + 1], [at[0], at[1], at[2] - 1]]
}

pub fn find_exit(at: Pos, mut safe: impl FnMut(Pos) -> bool) -> Option<Pos> {
    for side in exit_candidates(at) {
        for drop in 0..=3 {
            let cell = [side[0], side[1] - drop, side[2]];
            if safe(cell) { return Some(cell); }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterExit { Retain, Verify, Repair }

pub fn after_exit(mounted: Option<bool>, safe: bool, near: bool) -> AfterExit {
    match mounted {
        Some(false) if safe && near => AfterExit::Verify,
        Some(false) => AfterExit::Repair,
        _ => AfterExit::Retain,
    }
}

pub fn repair_destination(exit: Pos, last_good: Pos, mut safe: impl FnMut(Pos) -> bool) -> Option<Pos> {
    [exit, last_good].into_iter().find(|p| safe(*p))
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
    fn arrival_is_horizontal_and_near() {
        assert!(arrived([40.5, 70.0, 0.5], [40, 64, 0]));
        assert!(arrived([36.5, 64.0, 0.5], [40, 64, 0]));
        assert!(!arrived([35.0, 64.0, 0.5], [40, 64, 0]));
    }

    #[test]
    fn waypoint_steps_toward_a_far_goal_and_keeps_a_near_one() {
        assert_eq!(waypoint([0.5, 64.0, 0.5], [100, 70, 0], 24.0), [24, 64, 0]);
        assert_eq!(waypoint([0.5, 64.0, 0.5], [10, 70, 0], 24.0), [10, 70, 0]);
        assert_eq!(waypoint([0.5, 64.0, 0.5], [0, 70, -100], 24.0), [0, 64, -24]);
    }

    #[test]
    fn cooldown_blocks_until_its_end() {
        assert!(!cooling_down(None, 5));
        assert!(cooling_down(Some(10), 9));
        assert!(!cooling_down(Some(10), 10));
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

    #[test]
    fn exit_search_finds_remaining_side_or_refuses() {
        let sides = exit_candidates([0, 4, 0]);
        for blocked in 1..=4 {
            let chosen = find_exit([0, 4, 0], |p| sides[blocked..].contains(&p));
            assert_eq!(chosen, sides.get(blocked).copied());
        }
    }

    #[test]
    fn hook_refusal_and_consumed_exit_need_distinct_recovery() {
        assert_eq!(after_exit(Some(true), true, true), AfterExit::Retain);
        assert_eq!(after_exit(None, false, false), AfterExit::Retain);
        assert_eq!(after_exit(Some(false), false, true), AfterExit::Repair);
        assert_eq!(after_exit(Some(false), true, false), AfterExit::Repair);
        assert_eq!(after_exit(Some(false), true, true), AfterExit::Verify);
    }

    #[test]
    fn repair_rechecks_planned_exit_before_last_good() {
        let exit = [1, 0, 0];
        let last_good = [0, 0, 0];
        assert_eq!(repair_destination(exit, last_good, |_| true), Some(exit));
        assert_eq!(repair_destination(exit, last_good, |p| p == last_good), Some(last_good));
        assert_eq!(repair_destination(exit, last_good, |_| false), None);
    }

    #[test]
    fn unknown_after_unload_retains_and_off_after_death_recovers() {
        assert_eq!(after_exit(None, false, false), AfterExit::Retain);
        assert_eq!(after_exit(Some(false), false, false), AfterExit::Repair);
        assert_eq!(after_exit(Some(false), true, true), AfterExit::Verify);
    }
}
