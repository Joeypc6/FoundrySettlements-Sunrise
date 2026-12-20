//! RAIDS R6: keeping a captive with the raider that carries it, and setting them down when freed.

use mod_api::*;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Colonists stand 1.95 tall: the captive is held just above the carrier's feet, as `camp::carry_follow` does.
const CARRY_Y_OFFSET: f64 = 0.1;

/// Captives held without gravity; read and written under this lock only, never `with_state`.
static CARRIED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

fn set_no_gravity(host: &mut dyn ServerHost, entity: EntityRef, no_gravity: bool) {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("NoGravity"), Tag::Byte(i8::from(no_gravity)));
    let _ = entity.merge_nbt(host, nbt);
}

pub fn is_carried(entity: u32) -> bool {
    CARRIED.lock().is_ok_and(|c| c.contains(&entity))
}

pub fn carry(host: &mut dyn ServerHost, level: LevelRef, carrier: u128, captive: EntityRef) -> bool {
    let Some(carrier_entity) = level.entity_by_uuid(&*host, EntityUuid(carrier)) else { return false };
    let Some(pos) = carrier_entity.position(&*host) else { return false };
    if captive.is_passenger(&*host) == Some(true) {
        let _ = captive.stop_riding(host);
    }
    if CARRIED.lock().is_ok_and(|mut c| c.insert(captive.id().get())) {
        set_no_gravity(host, captive, true);
    }
    if let Some(mob) = host.mob(carrier_entity) {
        let _ = mob.set_target(host, None);
    }
    super::pathing::stop(host, level, captive);
    let _ = captive.teleport_to(host, [pos[0], pos[1] + CARRY_Y_OFFSET, pos[2]], None);
    true
}

pub fn drop(host: &mut dyn ServerHost, captive: EntityRef) {
    forget(captive.id().get());
    if captive.is_passenger(&*host) == Some(true) {
        let _ = captive.stop_riding(host);
    }
    set_no_gravity(host, captive, false);
}

/// A colonist joining a level was never mid-carry: clear gravity so a save made mid-carry never leaves one floating.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef) {
    forget(entity.id().get());
    set_no_gravity(host, entity, false);
}

pub fn forget(entity: u32) {
    if let Ok(mut carried) = CARRIED.lock() {
        carried.remove(&entity);
    }
}

pub fn change_target(event: &mut LivingChangeTargetEvent<'_>) {
    if let Some(target) = *event.new_target {
        if is_carried(target.id().get()) {
            *event.new_target = None;
        }
    }
}

pub fn reset() {
    if let Ok(mut carried) = CARRIED.lock() {
        carried.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `reset` clears every id, so the tests that share `CARRIED` run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn hold(entity: u32) {
        CARRIED.lock().unwrap().insert(entity);
    }

    #[test]
    fn a_held_captive_is_carried_until_forgotten() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let id = 7_100_001;
        assert!(!is_carried(id));
        hold(id);
        assert!(is_carried(id));
        forget(id);
        assert!(!is_carried(id));
    }

    #[test]
    fn forgetting_one_captive_leaves_the_others() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (a, b) = (7_100_011, 7_100_012);
        hold(a);
        hold(b);
        forget(a);
        assert!(!is_carried(a));
        assert!(is_carried(b));
        forget(b);
    }

    #[test]
    fn reset_clears_every_held_captive() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let id = 7_100_021;
        hold(id);
        reset();
        assert!(!is_carried(id));
    }

    #[test]
    fn the_carry_offset_keeps_the_captive_at_the_carriers_feet() {
        assert!((CARRY_Y_OFFSET - 0.1).abs() < f64::EPSILON);
    }
}
