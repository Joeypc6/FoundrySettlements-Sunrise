//! Server-side hit-scan hooks for player melee aim rays and arrow impacts on colonists (issue #93).
//!
//! Both `attack_entity` and `projectile_impact` run right before vanilla deals damage and fires
//! `living_damage_post`. They resolve the struck body part using `core::hitboxes` and stage it in
//! a slice-local map keyed by victim entity id — never touching `STATE`.

use crate::core::hitboxes::{self, HitPart, HitRay, MELEE_MAX_REACH, Pose, TargetTransform};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[path = "hitbox_debug.rs"]
pub mod debug;

const PENDING_CAP: usize = 64;

static PENDING_PARTS: Mutex<Option<HashMap<u32, HitRay>>> = Mutex::new(None);

fn is_arrow(kind: &str) -> bool {
    matches!(kind, "minecraft:arrow" | "minecraft:spectral_arrow")
}

/// Extracts a target entity's world transform (position, body yaw, pose) for hitbox lookup.
pub fn target_transform(host: &dyn ServerHost, entity: EntityRef, fallback_pos: [f64; 3]) -> TargetTransform {
    let pos = entity.position(host).unwrap_or(fallback_pos);
    let yaw_deg = entity.body_yaw(host).or_else(|| entity.rotation(host).map(|r| r[0])).unwrap_or(0.0);
    let (cautious, swimming) = super::pathing::motion_mode(entity);
    let pose = Pose::from_name(
        entity.pose(host),
        cautious || entity.is_crouching(host).unwrap_or(false),
        swimming || entity.is_swimming(host).unwrap_or(false),
    );
    TargetTransform { pos, yaw_deg, pose }
}

/// Stages a resolved body part for victim entity `entity_id` (consumed by `living_damage_post`).
pub fn record_part(entity_id: u32, part: HitPart) {
    record_ray(entity_id, HitRay::surface(part, Pose::Standing));
}

pub fn record_ray(entity_id: u32, ray: HitRay) {
    let mut guard = PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if map.len() >= PENDING_CAP && !map.contains_key(&entity_id) {
        map.clear();
    }
    map.insert(entity_id, ray);
}

/// Takes and removes the staged body part for victim entity `entity_id`, if any.
pub fn take_part(entity_id: u32) -> Option<HitPart> {
    take_ray(entity_id).map(|r| r.part)
}

pub fn take_ray(entity_id: u32) -> Option<HitRay> {
    PENDING_PARTS.lock().ok()?.as_mut()?.remove(&entity_id)
}

/// Clears staged hit-scan parts (server stop / tests).
pub fn reset() {
    debug::reset();
    if let Ok(mut guard) = PENDING_PARTS.lock() {
        guard.take();
    }
}

/// `Hooks::attack_entity`: resolves which colonist body part the attacking player's aim ray strikes.
///
/// Uses the server-authoritative player eye position and look rotation; never locks `STATE`.
pub fn attack_entity(host: &mut dyn ServerHost, event: &AttackEntityEvent<'_>) {
    if event.entity <= 0 {
        return;
    }
    if event.kind != super::COLONIST {
        super::animals::downed::attack_entity(host, event);
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let Some(body) = player.body(&*host) else { return };
    let attacker = body.entity();
    let Some(eye) = attacker.eye_position(&*host) else { return };
    let Some([yaw, pitch]) = attacker.rotation(&*host) else { return };
    let target_id = event.entity as u32;
    let target = match host.entity(target_id) {
        Some(e) => target_transform(&*host, e, event.pos),
        None => TargetTransform { pos: event.pos, yaw_deg: 0.0, pose: Pose::Standing },
    };
    let dir = hitboxes::look_dir(yaw, pitch);
    let ray = hitboxes::resolve_ray_hit(eye, dir, MELEE_MAX_REACH, target);
    debug::record(player.level(&*host), target, ray.part);
    record_ray(target_id, ray);
}

/// `Hooks::projectile_impact`: resolves which colonist body part an arrow impact strikes.
///
/// Uses the swept segment from the arrow's previous position (or impact point minus velocity) to
/// `event.at` against the colonist's pose-matched hitboxes; never locks `STATE`.
pub fn projectile_impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) {
    if !is_arrow(event.kind) {
        return;
    }
    if event.entity_kind != super::COLONIST {
        super::animals::downed::projectile_impact(host, event);
        return;
    }
    if event.dimension != super::DIMENSION {
        return;
    }
    let Some(target_id) = event.entity else { return };
    let Some(target_entity) = host.entity(target_id) else { return };
    let target = target_transform(&*host, target_entity, event.at);
    let start = host.entity(event.projectile).and_then(|proj| {
        proj.previous_position(&*host).or_else(|| {
            proj.delta_movement(&*host).map(|v| [event.at[0] - v[0], event.at[1] - v[1], event.at[2] - v[2]])
        })
    });
    let ray = match start {
        Some(prev) => hitboxes::resolve_segment_hit(prev, event.at, target),
        None => hitboxes::resolve_point_hit(event.at, target),
    };
    debug::record(target_entity.level(&*host), target, ray.part);
    record_ray(target_id, ray);
}
