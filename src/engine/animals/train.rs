//! Training (spec 5.8). H5.

use crate::core::animals::bond::Cause;
use crate::core::animals::tame as core_tame;
use crate::core::animals::train as core_train;
use crate::core::animals::{MasterRef, Owner, Trainable, herd as core_herd};
use crate::core::{ColonistId, Reason};
use crate::engine::state::try_with_state;
use crate::engine::world::SunriseWorld;
use mod_api::*;

fn game_time(host: &dyn Host) -> u64 {
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

/// One colonist training attempt on `animal` with a carried `item` (spec 5.3, 5.8). H5.
pub fn attempt(
    w: &mut SunriseWorld<'_, '_>,
    c: ColonistId,
    animal: EntityRef,
    item: &str,
    trainable: Trainable,
) -> Result<bool, Reason> {
    let colonist_uuid = *w.uuids.get(&c).ok_or(Reason::Unloaded)?;
    let settings = super::tame::snapshot_settings();
    if !settings.animals || !settings.training {
        return Err(Reason::Refused("training disabled".into()));
    }
    let skill = super::tame::colonist_skill(colonist_uuid);
    let now = w.time;
    let host = &mut **w.host.get_mut();

    if animal.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    let kind = animal
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|n| n.as_str().to_owned())
        .ok_or_else(|| Reason::Refused("unknown animal".into()))?;
    let def = super::def(&*host, &kind).ok_or_else(|| Reason::Refused("not tameable".into()))?;
    if !super::tame::is_food_id(&*host, &def, item) {
        return Err(Reason::Refused("wrong food".into()));
    }

    let flags = super::tame::live_flags(&*host, animal);
    if flags.downed || flags.corpse {
        return Err(Reason::Refused("animal unavailable".into()));
    }
    let mut data = super::read(host, animal).unwrap_or_default();
    if !flags.tamed && data.owner.is_none() {
        return Err(Reason::Refused("not tamed".into()));
    }
    if data.corpse.is_some() || now < data.next_train {
        return Err(Reason::Refused("training on cooldown".into()));
    }
    if !core_train::can_learn(&def, &data, trainable) || core_train::learnt(&data, trainable) {
        return Err(Reason::Refused("cannot learn trainable".into()));
    }

    let consumed = w
        .cargo
        .get_mut(&colonist_uuid)
        .and_then(|cargo| cargo.take_one(&*host, item))
        .is_some();
    if !consumed {
        return Err(Reason::WaitingFor(item.to_owned()));
    }

    let trainer = MasterRef::Colonist(c.0);
    let bonded = data.bonded == Some(trainer);
    let p = core_train::chance(skill, def.wildness(), bonded);
    let seed = now ^ u64::from(animal.id().get()) ^ (colonist_uuid as u64) ^ (trainable.index() as u64);
    let roll = super::tame::next_roll(seed);

    if core_tame::roll_succeeds(p, roll) {
        core_train::apply_step(&mut data, &def, trainable, now);
        if settings.bonding && data.bonded.is_none() {
            super::bond::roll_bond(host, animal, &mut data, trainer, Cause::Trained, seed ^ 0xB0AD_57E9);
        }
        let _ = super::write(host, animal, &data);
        super::tame::spawn_hearts(host, animal);
        Ok(true)
    } else {
        data.next_train = now.saturating_add(core_train::TRAIN_COOLDOWN);
        let _ = super::write(host, animal, &data);
        super::tame::spawn_smoke(host, animal);
        Ok(false)
    }
}

/// `/foundry animal train <trainable>`: forces one training step on `animal` (spec 5.8, 10). H5.
pub fn force(host: &mut dyn ServerHost, animal: EntityRef, trainable: Trainable) -> bool {
    if animal.is_alive(&*host) != Some(true) {
        return false;
    }
    let flags = super::tame::live_flags(&*host, animal);
    if flags.corpse {
        return false;
    }
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else {
        return false;
    };
    let Some(def) = super::def(&*host, &kind) else {
        return false;
    };
    let mut data = super::read(host, animal).unwrap_or_default();
    if !flags.tamed && data.owner.is_none() {
        return false;
    }
    let now = game_time(&*host);
    if !core_train::apply_step(&mut data, &def, trainable, now) {
        return false;
    }
    data.next_train = 0;
    if !super::write(host, animal, &data) {
        return false;
    }
    if let (Some(Owner::Colony(cid)), Some(uuid)) = (data.owner, animal.uuid(host)) {
        let updated = data.clone();
        let _ = try_with_state(|state| {
            if let Some(camp) = state.camps.iter_mut().find(|c| c.colony_id == cid) {
                if let Some(row) = core_herd::row_mut(camp, uuid) {
                    row.data = updated;
                    state.dirty = true;
                }
            }
        });
    }
    super::tame::spawn_hearts(host, animal);
    true
}

/// Probe for `reentry_tests`: confirms train helpers touch no state lock.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::tame::snapshot_settings();
    let _ = super::table::get(id);
}
