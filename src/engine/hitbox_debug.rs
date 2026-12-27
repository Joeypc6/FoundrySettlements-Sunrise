use crate::core::Line;
use crate::core::armour_data::ArmourEntry;
use crate::core::body::{Kind, Side};
use crate::core::body_armour::{ArmourOutcome, HitReport};
use crate::core::hitboxes::{self, HitPart, HitRay, TargetTransform};
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

const PAYLOAD: &str = "foundry_settlements:hitbox_debug";
/// Client ticks a packet lasts without a fresh one.
const TTL: u32 = 30;
/// Ticks a struck part stays marked, fading.
const FADE: u64 = 100;
/// Bodies drawn about an op: this far, and no more than this many.
const NEAR: f64 = 16.0;
const NEAR_CAP: usize = 12;
/// Hit boxes lie inside the drawn body and its armour, so outlines are drawn this far out to be seen.
const CLEAR_BODY: f64 = 0.045;
const CLEAR_ARMOUR: f64 = 0.1;
const CLEAR_HIT: f64 = 0.11;
static TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ENABLED: Mutex<Option<HashSet<u128>>> = Mutex::new(None);
/// The last struck body, and the time it was first sent.
static LAST: Mutex<Option<(LevelRef, Snapshot, Option<u64>)>> = Mutex::new(None);
static CLIENT: Mutex<Option<(Packet, u32)>> = Mutex::new(None);
static CLIENT_LEVEL: Mutex<Option<LevelRef>> = Mutex::new(None);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct BoxOutline {
    corners: [[f64; 3]; 8],
    hit: bool,
    armoured: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Snapshot {
    boxes: Vec<BoxOutline>,
    hit: String,
    impact: Option<[f64; 3]>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Packet {
    near: Vec<BoxOutline>,
    /// The last struck body and its age in ticks.
    hit: Option<(Snapshot, u32)>,
}

fn snapshot(target: TargetTransform, hit: HitPart) -> Snapshot {
    let boxes = hitboxes::humanoid_boxes(target.pose).iter().map(|b| {
        let corners = std::array::from_fn(|i| {
            let point = std::array::from_fn(|axis| if i & (1 << axis) == 0 { b.min[axis] } else { b.max[axis] });
            hitboxes::local_to_world(point, target)
        });
        BoxOutline { corners, hit: b.kind == hit.kind && b.side == hit.side, armoured: false }
    }).collect();
    Snapshot { boxes, hit: hit.label(), impact: None }
}

/// The boxes of a standing humanoid, those `armour` covers marked and `lost` parts left out.
fn humanoid_outlines(target: TargetTransform, armour: &[ArmourEntry], lost: &[(Kind, Side)]) -> Vec<BoxOutline> {
    hitboxes::humanoid_boxes(target.pose).iter().filter(|b| !lost.contains(&(b.kind, b.side))).map(|b| {
        let corners = std::array::from_fn(|i| {
            let point = std::array::from_fn(|axis| if i & (1 << axis) == 0 { b.min[axis] } else { b.max[axis] });
            hitboxes::local_to_world(point, target)
        });
        BoxOutline { corners, hit: false, armoured: armour.iter().any(|a| a.coverage.covers_body_part(b.kind)) }
    }).collect()
}

fn centre(outline: &BoxOutline) -> [f64; 3] {
    std::array::from_fn(|axis| outline.corners.iter().map(|c| c[axis]).sum::<f64>() / 8.0)
}

/// Opacity of a mark `age` ticks old.
fn fade(age: u64) -> u32 {
    if age >= FADE {
        return 0;
    }
    0x40 + (0xBF * (FADE - age) / FADE) as u32
}

pub(super) fn record(level: Option<LevelRef>, target: TargetTransform, ray: HitRay) {
    if let Some(level) = level {
        let mut shot = snapshot(target, ray.part);
        shot.impact = if ray.direct { Some(hitboxes::local_to_world(ray.local_entry, target)) } else { shot.boxes.iter().find(|b| b.hit).map(centre) };
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((level, shot, None));
    }
}

fn animal_snapshot(target: TargetTransform, shape: hitboxes::AnimalShape, size: Option<[f32; 2]>, hit: &str) -> Snapshot {
    let boxes = hitboxes::scaled_animal_boxes(shape, target.pose, size).into_iter().map(|b| {
        let corners = std::array::from_fn(|i| {
            let point = std::array::from_fn(|axis| if i & (1 << axis) == 0 { b.min[axis] } else { b.max[axis] });
            hitboxes::local_to_world(point, target)
        });
        BoxOutline { corners, hit: b.part == hit, armoured: false }
    }).collect();
    Snapshot { boxes, hit: hit.to_owned(), impact: None }
}

pub(crate) fn record_animal(
    level: Option<LevelRef>,
    target: TargetTransform,
    shape: hitboxes::AnimalShape,
    size: Option<[f32; 2]>,
    hit: &str,
) {
    if let Some(level) = level {
        let mut shot = animal_snapshot(target, shape, size, hit);
        shot.impact = shot.boxes.iter().find(|b| b.hit).map(centre);
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((level, shot, None));
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let token = reg.play_to_client_typed::<Vec<String>>(PayloadId(PAYLOAD.into()), |parts, _cx| {
        let packet: Packet = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((packet, TTL));
        Ok(())
    });
    let _ = TO_CLIENT.set(token);
}

/// Sets the overlay for an op, or flips it with no `on`; None without permission.
pub fn switch(host: &dyn ServerHost, player: PlayerRef, on: Option<bool>) -> Option<bool> {
    if player.permission_level(host).unwrap_or(0) < 2 { return None; }
    let mut enabled = ENABLED.lock().unwrap_or_else(|e| e.into_inner());
    Some(set(enabled.get_or_insert_with(HashSet::new), player.uuid(), on))
}

fn set(enabled: &mut HashSet<u128>, player: u128, on: Option<bool>) -> bool {
    let on = on.unwrap_or_else(|| !enabled.contains(&player));
    if on { enabled.insert(player) } else { enabled.remove(&player) };
    on
}

pub fn forget(player: u128) {
    if let Some(enabled) = ENABLED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        enabled.remove(&player);
    }
}

fn enabled() -> HashSet<u128> {
    ENABLED.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The words of one blow for an op's chat.
fn summary(report: &HitReport) -> Line {
    let organ = report.organ.clone().unwrap_or_else(|| crate::line!("message.foundry_settlements.hitbox_no_organ", "none"));
    let armour = match report.armour {
        ArmourOutcome::Deflect => crate::line!("message.foundry_settlements.hitbox_deflect", "deflected"),
        ArmourOutcome::Reduce => crate::line!("message.foundry_settlements.hitbox_reduce", "reduced"),
        ArmourOutcome::Penetrate => crate::line!("message.foundry_settlements.hitbox_penetrate", "penetrated"),
    };
    crate::line!(
        "message.foundry_settlements.hitbox_summary",
        "Hit %s (organ: %s): %s, armour %s, %s health lost",
        report.part.clone(),
        organ,
        crate::core::body_sheet::damage_line(report.damage),
        armour,
        format!("{:.1}", report.lost)
    )
}

/// Tells each op with the overlay on about one blow.
pub(crate) fn report(host: &mut dyn ServerHost, report: &HitReport) {
    let enabled = enabled();
    if enabled.is_empty() {
        return;
    }
    let text = crate::engine::lang::text(&summary(report));
    for player in host.players().server_players() {
        if enabled.contains(&player.uuid()) && player.permission_level(&*host).unwrap_or(0) >= 2 {
            let _ = player.tell(host, text.clone());
        }
    }
}

fn worn(host: &dyn ServerHost, entity: EntityRef) -> Vec<ArmourEntry> {
    let Some(living) = host.living(entity) else { return Vec::new() };
    let registry = crate::engine::armour_data::snapshot();
    [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
        .into_iter()
        .filter_map(|slot| {
            let stack = living.with_equipment(host, slot, |v| v.project()).flatten()?;
            registry.get(stack.item().id(host)?)
        })
        .collect()
}

/// The parts a colonist, faction resident or raid unit has lost; a camp's colonist shows none while the
/// state is held.
fn lost_parts(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) -> Vec<(Kind, Side)> {
    if kind != crate::engine::COLONIST {
        return crate::engine::raider_body::lost(entity.id().get());
    }
    let Some(uuid) = entity.uuid(host) else { return Vec::new() };
    let colonist = crate::engine::state::try_with_state(|s| {
        s.camps.iter().find_map(|c| c.by_uuid(uuid).and_then(|id| c.index(id)).map(|i| hitboxes::lost_parts(&c.colonists[i].body)))
    })
    .flatten();
    // A faction resident is of the colonist's kind, but its body is a unit's (`raider_body`).
    of_colonist_kind(colonist, || crate::engine::raider_body::lost(entity.id().get()))
}

fn of_colonist_kind(colonist: Option<Vec<(Kind, Side)>>, unit: impl FnOnce() -> Vec<(Kind, Side)>) -> Vec<(Kind, Side)> {
    colonist.unwrap_or_else(unit)
}

/// The boxes of the bodies nearest `at`: colonists, raiders and animals.
fn nearby(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) -> Vec<BoxOutline> {
    let (min, max) = (std::array::from_fn(|i| at[i] - NEAR), std::array::from_fn(|i| at[i] + NEAR));
    let mut found: Vec<(f64, EntityRef, String, [f64; 3])> = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        let kind = e.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned());
        if let (Some(kind), Some(pos)) = (kind, e.position(host)) {
            found.push(((0..3).map(|i| (pos[i] - at[i]).powi(2)).sum(), e, kind, pos));
        }
        std::ops::ControlFlow::Continue(())
    });
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bodies = 0;
    let mut boxes = Vec::new();
    for (_, entity, kind, pos) in found {
        if bodies >= NEAR_CAP {
            break;
        }
        let drawn = if kind == crate::engine::COLONIST || crate::engine::raid_damage::is_raider(&kind) {
            let lost = lost_parts(host, entity, &kind);
            humanoid_outlines(super::target_transform(host, entity, pos), &worn(host, entity), &lost)
        } else if let Some((target, shape, size)) = crate::engine::animals::downed::animal_target(host, entity.id().get(), &kind, pos) {
            animal_snapshot(target, shape, size, "").boxes
        } else {
            continue;
        };
        bodies += 1;
        boxes.extend(drawn);
    }
    boxes
}

pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % 10 != 0 { return; }
    let Some(token) = TO_CLIENT.get() else { return };
    let enabled = enabled();
    if enabled.is_empty() { return; }
    let last = {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, sent)) = last.as_mut() {
            sent.get_or_insert(time);
        }
        last.clone()
    };
    let hit = last.filter(|(hit_level, ..)| *hit_level == level).and_then(|(_, shot, sent)| {
        let age = time.saturating_sub(sent.unwrap_or(time));
        (age < FADE).then_some((shot, age as u32))
    });
    for player in host.players().server_players() {
        if !enabled.contains(&player.uuid()) || player.level(&*host) != Some(level) || player.permission_level(&*host).unwrap_or(0) < 2 {
            continue;
        }
        let Some(at) = player.body(&*host).and_then(|b| b.entity().position(&*host)) else { continue };
        let packet = Packet { near: nearby(host, level, at), hit: hit.clone() };
        let Ok(json) = ::serde_json::to_string(&packet) else { continue };
        if let Err(e) = token.send(host, player, &super::super::chunks(&json, 4000)) {
            log::warn!("foundry: hitbox debug sync wasn't sent: {e:?}");
        }
    }
}

pub fn client_tick(host: &dyn ClientHost) {
    let level = host.local_player().and_then(|p| p.level(host));
    let mut previous = CLIENT_LEVEL.lock().unwrap_or_else(|e| e.into_inner());
    let mut client = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    if level.is_none() || previous.is_some() && *previous != level { *client = None; }
    *previous = level;
    if let Some((_, ttl)) = client.as_mut() {
        *ttl = ttl.saturating_sub(1);
        if *ttl == 0 { *client = None; }
    }
}

pub fn clear_client() {
    *CLIENT_LEVEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn reset() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ENABLED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    clear_client();
}

fn outset(corners: [[f64; 3]; 8], by: f64) -> [[f64; 3]; 8] {
    std::array::from_fn(|i| {
        let mut out = corners[i];
        for bit in [1, 2, 4] {
            let edge: [f64; 3] = std::array::from_fn(|axis| corners[i][axis] - corners[i ^ bit][axis]);
            let length = edge.iter().map(|e| e * e).sum::<f64>().sqrt();
            if length > 0.0 {
                for axis in 0..3 {
                    out[axis] += edge[axis] / length * by;
                }
            }
        }
        out
    })
}

fn edges(outline: &BoxOutline, color: u32, width: f32, clear: f64) -> Vec<WorldLine> {
    let corners = outset(outline.corners, clear);
    let mut lines = Vec::with_capacity(12);
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                lines.push(WorldLine::new(corners[i], corners[i | bit], color, width, WorldDepth::Tested));
            }
        }
    }
    lines
}

pub fn draw(draw: &mut dyn WorldDrawContext) {
    let client = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some((packet, ttl)) = client else { return };
    for b in &packet.near {
        let color = if b.armoured { 0x99FF_CC33 } else { 0x9944_FFFF };
        let clear = if b.armoured { CLEAR_ARMOUR } else { CLEAR_BODY };
        let _ = draw.lines(&edges(b, color, 1.0, clear));
    }
    let Some((shot, age)) = &packet.hit else { return };
    let alpha = fade(u64::from(*age) + u64::from(TTL.saturating_sub(ttl)));
    if alpha == 0 {
        return;
    }
    let color = (alpha << 24) | 0xFF_4444;
    for b in shot.boxes.iter().filter(|b| b.hit) {
        let _ = draw.lines(&edges(b, color, 3.0, CLEAR_HIT));
        let _ = draw.name_tag(b.corners[7], &Text::literal(shot.hit.clone()), NameTagOptions::new(true, true, 0xF0));
    }
    if let Some(at) = shot.impact {
        let cross: Vec<WorldLine> = (0..3)
            .map(|axis| {
                let (mut from, mut to) = (at, at);
                from[axis] -= 0.1;
                to[axis] += 0.1;
                WorldLine::new(from, to, (alpha << 24) | 0xFF_FFFF, 3.0, WorldDepth::Tested)
            })
            .collect();
        let _ = draw.lines(&cross);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Kind, Side};
    use crate::core::hitboxes::Pose;

    #[test]
    fn a_resident_no_camp_knows_loses_the_boxes_its_unit_body_lost() {
        let arm = vec![(Kind::Arm, Side::Left)];
        assert_eq!(of_colonist_kind(None, || arm.clone()), arm);
        assert_eq!(of_colonist_kind(Some(Vec::new()), || arm.clone()), Vec::new(), "a colonist's own body decides");
    }

    #[test]
    fn the_overlay_switch_sets_or_flips_one_op() {
        let mut enabled = HashSet::new();
        assert!(set(&mut enabled, 1, Some(true)) && set(&mut enabled, 1, Some(true)));
        assert!(enabled.contains(&1));
        assert!(!set(&mut enabled, 1, Some(false)) && !enabled.contains(&1));
        assert!(set(&mut enabled, 1, None) && !set(&mut enabled, 1, None));
        assert!(enabled.is_empty());
    }

    #[test]
    fn snapshot_rotates_boxes_and_marks_only_the_resolved_part() {
        let target = TargetTransform { pos: [10.0, 2.0, 3.0], yaw_deg: 90.0, pose: Pose::Prone };
        let part = HitPart::new(Kind::Arm, Side::Left);
        let packet = snapshot(target, part);
        assert_eq!(packet.boxes.len(), 11);
        assert_eq!(packet.boxes.iter().filter(|b| b.hit).count(), 1);
        assert_eq!(packet.hit, "left_arm");
        let first = &packet.boxes[0];
        let local = hitboxes::world_to_local(first.corners[0], target);
        let expected = hitboxes::humanoid_boxes(Pose::Prone)[0].min;
        for axis in 0..3 { assert!((local[axis] - expected[axis]).abs() < 1e-5); }
    }

    #[test]
    fn an_outline_is_drawn_outside_the_box_it_marks() {
        let target = TargetTransform { pos: [0.0; 3], yaw_deg: 37.0, pose: Pose::Standing };
        let head = &snapshot(target, HitPart::new(Kind::Head, Side::Center)).boxes[0];
        for (corner, out) in head.corners.iter().zip(outset(head.corners, 0.1)) {
            let (at, grown) = (hitboxes::world_to_local(*corner, target), hitboxes::world_to_local(out, target));
            for (axis, mid) in [0.0f32, 1.7, 0.0].into_iter().enumerate() {
                assert!(((grown[axis] - mid).abs() - (at[axis] - mid).abs() - 0.1).abs() < 1e-4, "{at:?} {grown:?}");
            }
        }
    }

    #[test]
    fn animal_snapshot_scales_rotates_and_marks_only_struck_part() {
        let target = TargetTransform { pos: [4.0, 64.0, -2.0], yaw_deg: 90.0, pose: Pose::Standing };
        let packet = animal_snapshot(target, hitboxes::AnimalShape::Quadruped, Some([0.45, 0.7]), "front_left_leg");
        assert_eq!(packet.boxes.len(), 11);
        assert_eq!(packet.boxes.iter().filter(|b| b.hit).count(), 1);
        assert_eq!(packet.hit, "front_left_leg");
        let first = &packet.boxes[0];
        let local = hitboxes::world_to_local(first.corners[0], target);
        let expected = hitboxes::scaled_animal_boxes(hitboxes::AnimalShape::Quadruped, Pose::Standing, Some([0.45, 0.7]))[0].min;
        for axis in 0..3 { assert!((local[axis] - expected[axis]).abs() < 1e-5); }
    }

    #[test]
    fn nearby_boxes_show_which_parts_the_armour_covers() {
        let target = TargetTransform { pos: [0.0; 3], yaw_deg: 0.0, pose: Pose::Standing };
        let helmet = crate::core::armour_data::ArmourRegistry::shipped().get("minecraft:iron_helmet").unwrap();
        let outlines = humanoid_outlines(target, &[helmet], &[]);
        let boxes = hitboxes::humanoid_boxes(Pose::Standing);
        assert_eq!(outlines.len(), boxes.len());
        for (outline, b) in outlines.iter().zip(boxes) {
            assert_eq!(outline.armoured, helmet.coverage.covers_body_part(b.kind), "{:?}", b.kind);
        }
        assert!(outlines.iter().any(|o| o.armoured) && outlines.iter().any(|o| !o.armoured));
    }

    #[test]
    fn a_direct_touch_marks_its_point_and_the_mark_fades() {
        let target = TargetTransform { pos: [0.0, 64.0, 0.0], yaw_deg: 0.0, pose: Pose::Standing };
        let ray = hitboxes::resolve_ray_hit([0.0, 65.0, -3.0], [0.0, 0.0, 1.0], 5.0, target);
        assert!(ray.direct);
        let at = hitboxes::local_to_world(ray.local_entry, target);
        assert!((at[1] - 65.0).abs() < 1e-3 && at[2].abs() < 1.0, "{at:?}");
        assert!(fade(0) > fade(50) && fade(50) > fade(99) && fade(FADE) == 0);
    }
}
