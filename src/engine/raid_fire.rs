use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::raid_fire_units::{self, ARROW_FIRE_TICKS};
use crate::core::Pos;
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};

const HIT_CAP: usize = 64;

static ARSON: AtomicBool = AtomicBool::new(true);
static FIRE_ARCHERS: RwLock<BTreeSet<u128>> = RwLock::new(BTreeSet::new());
static ARROW_HITS: Mutex<Vec<Pos>> = Mutex::new(Vec::new());

fn is_arrow(kind: &str) -> bool {
    matches!(kind, "minecraft:arrow" | "minecraft:spectral_arrow")
}

pub fn sync(arson: bool, camps: &[Camp]) {
    ARSON.store(arson, Ordering::Relaxed);
    let archers: BTreeSet<u128> = camps.iter().flat_map(|c| c.raid_ai.fire.fire_archers.iter().copied()).collect();
    *FIRE_ARCHERS.write().unwrap_or_else(|e| e.into_inner()) = archers;
}

pub fn offhand(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, item: Option<&str>) {
    let Some(living) = level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| host.living(e)) else { return };
    let stack = item.and_then(|id| {
        let key = host.item_key(&Identifier::parse(id).ok()?)?;
        ItemStack::new(key, 1)
    });
    if let Err(e) = living.set_equipment(host, EquipmentSlot::OffHand, stack) {
        log::warn!("foundry: raider offhand failed: {e:?}");
    }
}

pub(crate) fn should_burn_arrow(arson: bool, owner_kind: &str, owner_uuid: Option<u128>, archers: &BTreeSet<u128>) -> bool {
    arson && raid_fire_units::is_fire_shooter(owner_kind, owner_uuid, archers)
}

pub fn arrow_joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if !is_arrow(kind) || !ARSON.load(Ordering::Relaxed) {
        return;
    }
    let Some(owner) = entity.owner(&*host) else { return };
    let owner_kind = super::kind_of(&*host, owner);
    let owner_uuid = owner.uuid(host);
    let burn = {
        let archers = FIRE_ARCHERS.read().unwrap_or_else(|e| e.into_inner());
        should_burn_arrow(true, &owner_kind, owner_uuid, &archers)
    };
    if burn {
        let _ = entity.set_remaining_fire_ticks(host, ARROW_FIRE_TICKS);
    }
}

pub(crate) fn push_hit(queue: &mut Vec<Pos>, at: Pos) {
    if queue.len() < HIT_CAP && !queue.contains(&at) {
        queue.push(at);
    }
}

pub(crate) fn queue_hit(at: Pos) {
    let mut q = ARROW_HITS.lock().unwrap_or_else(|e| e.into_inner());
    push_hit(&mut q, at);
}

pub fn projectile_impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) {
    if event.dimension != super::DIMENSION || event.entity.is_some() || !is_arrow(event.kind) || !ARSON.load(Ordering::Relaxed) || event.owner == 0 {
        return;
    }
    let Some(proj) = host.entity(event.projectile) else { return };
    if proj.is_on_fire(&*host) != Some(true) {
        return;
    }
    let Some(owner) = host.entity(event.owner) else { return };
    let owner_kind = super::kind_of(&*host, owner);
    let owner_uuid = owner.uuid(host);
    let ours = {
        let archers = FIRE_ARCHERS.read().unwrap_or_else(|e| e.into_inner());
        should_burn_arrow(true, &owner_kind, owner_uuid, &archers)
    };
    if ours {
        queue_hit(event.block);
    }
}

pub(crate) fn assign_hits(claims: &[Claim], hits: Vec<Pos>) -> Vec<Vec<Pos>> {
    let mut out = vec![Vec::new(); claims.len()];
    for pos in hits {
        if let Some(i) = claims.iter().position(|c| c.holds(pos)) {
            out[i].push(pos);
        }
    }
    out
}

pub fn take_hits(camps: &[Camp]) -> Vec<Vec<Pos>> {
    let hits = std::mem::take(&mut *ARROW_HITS.lock().unwrap_or_else(|e| e.into_inner()));
    if hits.is_empty() {
        return vec![Vec::new(); camps.len()];
    }
    let claims: Vec<Claim> = camps.iter().map(Claim::of).collect();
    assign_hits(&claims, hits)
}

pub fn reset() {
    ARSON.store(true, Ordering::Relaxed);
    FIRE_ARCHERS.write().unwrap_or_else(|e| e.into_inner()).clear();
    ARROW_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burning_arrow_filter_checks_arson_pharaoh_and_fire_archers() {
        let mut archers = BTreeSet::new();
        archers.insert(7);
        assert!(should_burn_arrow(true, raid_fire_units::PHARAOH, None, &archers));
        assert!(!should_burn_arrow(false, raid_fire_units::PHARAOH, None, &archers));
        assert!(should_burn_arrow(true, "foundry_settlements:archerbarbarian", Some(7), &archers));
        assert!(!should_burn_arrow(true, "foundry_settlements:archerbarbarian", Some(8), &archers));
    }

    #[test]
    fn hit_queue_dedups_and_caps_and_assigns_only_inside_claims() {
        let mut q = Vec::new();
        push_hit(&mut q, [1, 64, 1]);
        push_hit(&mut q, [1, 64, 1]);
        assert_eq!(q.len(), 1);
        for i in 0..(HIT_CAP as i32 + 10) {
            push_hit(&mut q, [i, 64, 2]);
        }
        assert_eq!(q.len(), HIT_CAP);

        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let claims = vec![Claim::of(&camp)];
        let assigned = assign_hits(&claims, vec![[10, 64, 10], [82, 64, 0]]);
        assert_eq!(assigned[0], vec![[10, 64, 10]]);
    }
}
