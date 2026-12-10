use crate::core::animals::horse::{self, MountState};
use mod_api::*;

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
}

#[derive(Default)]
pub struct HorseTrips {
    reservations: Vec<Reservation>,
}

impl HorseTrips {
    pub fn can_start(&self) -> bool { false }

    pub fn track_mounted(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider: EntityRef, horse: EntityRef) -> bool {
        let (Some(rider_uuid), Some(horse_uuid)) = (rider.uuid(host), horse.uuid(host)) else { return false };
        if rider.level(&*host) != Some(level) || horse.level(&*host) != Some(level)
            || rider.vehicle(&*host) != Some(horse)
            || self.reservations.iter().any(|r| r.level == level && (r.rider_uuid == rider_uuid || r.horse_uuid == horse_uuid)) {
            return false;
        }
        self.reservations.push(Reservation { level, rider_uuid, horse_uuid });
        true
    }

    pub fn cancel(&mut self, host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128) -> bool {
        let Some(index) = self.reservations.iter().position(|r| r.level == level && r.rider_uuid == rider_uuid) else { return true };
        let reservation = &self.reservations[index];
        let rider = level.entity_by_uuid(&*host, EntityUuid(reservation.rider_uuid));
        let horse = level.entity_by_uuid(&*host, EntityUuid(reservation.horse_uuid));
        let state = match rider {
            None => MountState::Unknown,
            Some(rider) => match rider.is_passenger(&*host) {
                Some(false) => MountState::Off,
                Some(true) => match (rider.vehicle(&*host), horse) {
                    (Some(vehicle), Some(horse)) if vehicle == horse => MountState::AssignedHorse,
                    (Some(vehicle), Some(horse)) if vehicle != horse => MountState::OtherVehicle,
                    _ => MountState::Unknown,
                },
                None => MountState::Unknown,
            },
        };
        if horse::release_reservation(state) {
            self.reservations.remove(index);
            return true;
        }
        if state == MountState::AssignedHorse {
            if let Some(mob) = horse.and_then(|horse| host.mob(horse)) { mob.stop(host); }
        }
        false
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        let reservations: Vec<_> = self.reservations.iter().map(|r| (r.level, r.rider_uuid)).collect();
        for (level, rider) in reservations { self.cancel(host, level, rider); }
    }
}
