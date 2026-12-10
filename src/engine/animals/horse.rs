use crate::core::animals::horse;
use crate::core::Pos;
use mod_api::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitOutcome { Retry, MoveToward(Pos), CheckNextTick, Rescue, Finished }

fn assigned_vehicle<T: PartialEq>(expected: Option<T>, actual: Option<T>) -> bool {
    matches!((expected, actual), (Some(expected), Some(actual)) if expected == actual)
}

fn safe_cell(host: &dyn Host, level: LevelRef, rider: EntityRef, cell: Pos) -> bool {
    safe_position(host, level, rider, [f64::from(cell[0]) + 0.5, f64::from(cell[1]), f64::from(cell[2]) + 0.5])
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
    let Some(data) = super::read(host, horse) else { return false };
    let Some(position) = horse.position(&*host) else { return false };
    let Some(living) = host.living(horse) else { return false };
    let Some(tags) = horse.tags(&*host) else { return false };
    let saddle = living.with_equipment(&*host, EquipmentSlot::Saddle, |stack| stack.project()).flatten();
    let mut flags = super::table::get(horse.id());
    flags.owner = data.owner;
    flags.tamed = living.is_tamed(&*host) == Some(true) || tags.contains(crate::core::animals::TAG_TAMED);
    flags.downed = tags.contains(crate::core::animals::TAG_DOWNED);
    flags.corpse = tags.contains(crate::core::animals::TAG_CORPSE);
    flags.baby = living.baby(&*host) != Some(false);
    horse::eligible(&horse::Horse {
        entity: horse.id(),
        is_horse: crate::engine::kind_of(&*host, horse) == "minecraft:horse",
        position: position.map(|v| v.floor() as i32),
        flags,
        order: data.order,
        saddled: horse::is_saddle(saddle.as_ref().and_then(|s| s.item().id(&*host))),
        occupied: horse.is_vehicle(&*host) != Some(false),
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
}

#[derive(Default)]
pub struct HorseTrips {
    reservations: Vec<Reservation>,
}

impl HorseTrips {
    pub fn can_start(&self) -> bool { false }

    pub fn tracked_horse(&self, level: LevelRef, rider_uuid: u128) -> Option<u128> {
        self.reservations.iter().find(|r| r.level == level && r.rider_uuid == rider_uuid).map(|r| r.horse_uuid)
    }

    pub fn restore_expected(&mut self, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
        if let Some(existing) = self.tracked_horse(level, rider_uuid) { return existing == horse_uuid; }
        if self.reservations.iter().any(|r| r.level == level && r.horse_uuid == horse_uuid) { return false; }
        self.reservations.push(Reservation { level, rider_uuid, horse_uuid, retry_since: None, verify: false });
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

    pub fn safe_exit(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, last_good: Pos, now: u64) -> ExitOutcome {
        let Some(index) = self.reservations.iter().position(|r| r.level == level && r.rider_uuid == rider_uuid) else { return ExitOutcome::Retry };
        let Some(rider) = level.entity_by_uuid(&*host, EntityUuid(rider_uuid)) else { return ExitOutcome::Retry };
        let horse = level.entity_by_uuid(&*host, EntityUuid(self.reservations[index].horse_uuid));
        match rider.is_passenger(&*host) {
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
        let _ = rider.stop_riding(host);
        let mounted = rider.is_passenger(&*host);
        let actual = rider.position(&*host);
        let safe = actual.is_some_and(|pos| safe_position(&*host, level, rider, pos));
        let near = actual.is_some_and(|pos| (pos[0] - (f64::from(exit[0]) + 0.5)).abs() <= 1.5 && (pos[2] - (f64::from(exit[2]) + 0.5)).abs() <= 1.5 && (pos[1] - f64::from(exit[1])).abs() <= 1.0);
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
        assert!(!trips.can_start());
    }

    #[test]
    fn unknown_or_wrong_vehicle_never_authorizes_dismount() {
        assert!(assigned_vehicle(Some(10), Some(10)));
        assert!(!assigned_vehicle(Some(10), Some(11)));
        assert!(!assigned_vehicle(Some(10), None));
        assert!(!assigned_vehicle(None, Some(10)));
        assert!(!assigned_vehicle::<u32>(None, None));
    }
}
