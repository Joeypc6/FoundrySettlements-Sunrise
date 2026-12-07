//! RAIDS R6: keeping a captive with the raider that carries it, and setting them down when freed.

use mod_api::*;

pub fn carry(host: &mut dyn ServerHost, level: LevelRef, carrier: u128, captive: EntityRef) -> bool {
    let Some(carrier) = level.entity_by_uuid(&*host, EntityUuid(carrier)) else { return false };
    if captive.vehicle(&*host) == Some(carrier) {
        return true;
    }
    captive.start_riding(host, carrier, true).is_ok()
}

pub fn drop(host: &mut dyn ServerHost, captive: EntityRef) {
    let _ = captive.stop_riding(host);
}
