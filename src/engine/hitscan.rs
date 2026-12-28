//! Server-side hit-scan hooks for player melee aim rays and arrow impacts on colonists (issue #93).
//!
//! Both `attack_entity` and `projectile_impact` run right before vanilla deals damage and fires
//! `living_damage_post`. They resolve the struck body part using `core::hitboxes` and stage it in
//! a slice-local map keyed by victim entity id — never touching `STATE`.

use crate::core::hitboxes::{self, HitPart, HitRay, MELEE_REACH_SLACK, Pose, Struck, TargetTransform};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "hitbox_debug.rs"]
pub mod debug;

const PENDING_CAP: usize = 64;

/// Refused attack rays, so only every 64th is logged.
static REFUSED: AtomicU32 = AtomicU32::new(0);

static PENDING_PARTS: Mutex<Option<HashMap<u32, (HitRay, Struck)>>> = Mutex::new(None);

pub(super) fn is_arrow(kind: &str) -> bool {
    matches!(kind, "minecraft:arrow" | "minecraft:spectral_arrow")
}

/// Extracts a target entity's world transform (position, body yaw, pose) for hitbox lookup.
pub fn target_transform(host: &dyn ServerHost, entity: EntityRef, fallback_pos: [f64; 3]) -> TargetTransform {
    let pos = entity.position(host).unwrap_or(fallback_pos);
    let (cautious, swimming) = super::pathing::motion_mode(entity);
    let pose = Pose::from_name(
        entity.pose(host),
        cautious || entity.is_crouching(host).unwrap_or(false),
        swimming || entity.is_swimming(host).unwrap_or(false),
    );
    let no_ai = host.mob(entity).and_then(|m| m.no_ai(host)) == Some(true);
    let laid = entity.tags(host).is_some_and(|t| t.contains(super::prone::LAID));
    // In water or in a bed it is not drawn on its back on the ground.
    let elsewhere = entity.is_in_water(host) == Some(true) || entity.pose(host) == Some("sleeping");
    let down = lies_still(pose, no_ai, laid, elsewhere);
    let pose = if down { Pose::Supine } else { pose };
    let yaw_deg = box_yaw(down, entity.head_yaw(host), entity.body_yaw(host).or_else(|| entity.rotation(host).map(|r| r[0])));
    TargetTransform { pos, yaw_deg, pose }
}

/// Whether a body is drawn lying along its head: one on the ground with its AI off (raiders, a faction's
/// residents) or laid down by this mod (a downed colonist), not a crawler, not in water and not in a bed.
fn lies_still(pose: Pose, no_ai: bool, laid: bool, elsewhere: bool) -> bool {
    pose == Pose::Prone && (no_ai || laid) && !elsewhere
}

/// The way a body's boxes are turned. One down on the ground is drawn along its head's yaw (`citizens::lay_on_ground`):
/// that one reaches the client, while each side turns a body's yaw on its own.
fn box_yaw(down: bool, head: Option<f32>, body: Option<f32>) -> f32 {
    head.filter(|_| down).or(body).unwrap_or(0.0)
}

/// Stages a resolved body part for victim entity `entity_id` (consumed by `living_damage_post`).
pub fn record_part(entity_id: u32, part: HitPart, struck: Struck) {
    record_ray(entity_id, HitRay::surface(part, Pose::Standing), struck);
}

pub fn record_ray(entity_id: u32, ray: HitRay, struck: Struck) {
    let mut guard = PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if map.len() >= PENDING_CAP && !map.contains_key(&entity_id) {
        map.clear();
    }
    map.insert(entity_id, (ray, struck));
}

/// Takes the body part staged for victim entity `entity_id`, if `source` is the hit it was staged for.
pub fn take_part(entity_id: u32, source: &HurtSource<'_>) -> Option<HitPart> {
    take_ray(entity_id, source).map(|r| r.part)
}

pub fn take_ray(entity_id: u32, source: &HurtSource<'_>) -> Option<HitRay> {
    let mut guard = PENDING_PARTS.lock().ok()?;
    let map = guard.as_mut()?;
    let struck = map.get(&entity_id)?.1;
    if !struck.matches(source.causing, source.direct, source.damage_type) {
        return None;
    }
    map.remove(&entity_id).map(|(ray, _)| ray)
}

fn drop_part(entity_id: u32) {
    if let Some(map) = PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        map.remove(&entity_id);
    }
}

/// The attacker's melee range in blocks: the held item's `attack_range`, else the attribute (creative included).
pub(crate) fn attack_reach(host: &dyn ServerHost, attacker: EntityRef) -> Option<f64> {
    let living = host.living(attacker)?;
    let held = living.with_hand_item(host, Hand::Main, |v| v.project()).flatten();
    match held.and_then(|stack| ItemResource::of(&stack).entity_attack_range(host, living)) {
        Some(range) => Some(f64::from(range.max + range.hitbox_margin)),
        None => living.attribute_value(host, "minecraft:entity_interaction_range"),
    }
}

/// Clears staged hit-scan parts (server stop / tests).
pub fn reset() {
    debug::reset();
    if let Ok(mut guard) = PENDING_PARTS.lock() {
        guard.take();
    }
}

/// The crew's stand-in strikes for a colonist: its look picks no part, that colonist's aim does.
pub(super) fn looks_pick_the_part() -> bool {
    super::acting_colonist().is_none()
}

/// `Hooks::attack_entity`: resolves which colonist or raider body part the attacking player's aim ray strikes.
///
/// Uses the server-authoritative eye and look; an impossible ray stages no part and leaves the damage alone,
/// since `PlayerRef::attack` fires this hook too. Never locks `STATE`.
pub fn attack_entity(host: &mut dyn ServerHost, event: &AttackEntityEvent<'_>) {
    if event.entity <= 0 {
        return;
    }
    if event.kind != super::COLONIST && !super::raid_damage::is_raider(event.kind) {
        super::animals::downed::attack_entity(host, event);
        return;
    }
    if !looks_pick_the_part() {
        // Nor does a ray an earlier blow left behind.
        drop_part(event.entity as u32);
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
    let reach = attack_reach(&*host, attacker).filter(|&reach| hitboxes::melee_ray_possible(eye, dir, reach, target));
    let Some(reach) = reach else {
        if REFUSED.fetch_add(1, Ordering::Relaxed) % 64 == 0 {
            log::debug!("foundry: attack ray on entity {target_id} is out of reach or angle; no part staged");
        }
        drop_part(target_id);
        return;
    };
    let ray = hitboxes::resolve_ray_hit(eye, dir, (reach + MELEE_REACH_SLACK) as f32, target);
    debug::record(player.level(&*host), target, ray);
    record_ray(target_id, ray, Struck::Melee(attacker.id().get()));
}

/// `Hooks::projectile_impact`: resolves which colonist body part an arrow impact strikes.
///
/// Uses the swept segment from the arrow's previous position (or impact point minus velocity) to
/// `event.at` against the colonist's pose-matched hitboxes; never locks `STATE`.
pub fn projectile_impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) {
    if !is_arrow(event.kind) {
        return;
    }
    if event.entity_kind != super::COLONIST && !super::raid_damage::is_raider(event.entity_kind) {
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
    let mut ray = match start {
        Some(prev) => hitboxes::resolve_segment_hit(prev, event.at, target),
        None => hitboxes::resolve_point_hit(event.at, target),
    };
    ray.burning = host.entity(event.projectile).and_then(|proj| proj.is_on_fire(&*host)) == Some(true);
    let speed = host.entity(event.projectile).and_then(|proj| proj.delta_movement(&*host)).map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
    ray.force = hitboxes::arrow_force(speed);
    debug::record(target_entity.level(&*host), target, ray);
    record_ray(target_id, ray, Struck::Arrow(event.projectile));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_down_on_the_ground_is_turned_with_its_head() {
        assert_eq!(box_yaw(true, Some(210.0), Some(180.0)), 210.0);
        assert_eq!(box_yaw(false, Some(210.0), Some(180.0)), 180.0, "a crawler looking round keeps its boxes along its body");
        assert_eq!(box_yaw(true, None, Some(180.0)), 180.0);
    }

    #[test]
    fn downed_bodies_lie_still_and_crawlers_do_not() {
        assert!(lies_still(Pose::Prone, true, false, false), "a resident or raider with its AI off");
        assert!(lies_still(Pose::Prone, false, true, false), "a downed colonist keeps its AI");
        assert!(!lies_still(Pose::Prone, false, false, false), "a crawler");
        assert!(!lies_still(Pose::Standing, true, true, false));
        assert!(!lies_still(Pose::Prone, true, true, true), "in water or in a bed");
    }
}
