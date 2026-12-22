use crate::core::hitboxes::{self, HitPart, TargetTransform};
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

const PAYLOAD: &str = "foundry_settlements:hitbox_debug";
const TTL: u32 = 30;
static TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ENABLED: Mutex<Option<HashSet<u128>>> = Mutex::new(None);
static LAST: Mutex<Option<(LevelRef, Snapshot)>> = Mutex::new(None);
static CLIENT: Mutex<Option<(Snapshot, u32)>> = Mutex::new(None);
static CLIENT_LEVEL: Mutex<Option<LevelRef>> = Mutex::new(None);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct BoxOutline {
    corners: [[f64; 3]; 8],
    hit: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Snapshot {
    boxes: Vec<BoxOutline>,
    hit: String,
}

fn snapshot(target: TargetTransform, hit: HitPart) -> Snapshot {
    let boxes = hitboxes::humanoid_boxes(target.pose).iter().map(|b| {
        let corners = std::array::from_fn(|i| {
            let point = std::array::from_fn(|axis| if i & (1 << axis) == 0 { b.min[axis] } else { b.max[axis] });
            hitboxes::local_to_world(point, target)
        });
        BoxOutline { corners, hit: b.kind == hit.kind && b.side == hit.side }
    }).collect();
    Snapshot { boxes, hit: hit.label() }
}

pub(super) fn record(level: Option<LevelRef>, target: TargetTransform, hit: HitPart) {
    if let Some(level) = level {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((level, snapshot(target, hit)));
    }
}

fn animal_snapshot(target: TargetTransform, shape: hitboxes::AnimalShape, size: Option<[f32; 2]>, hit: &str) -> Snapshot {
    let boxes = hitboxes::scaled_animal_boxes(shape, target.pose, size).into_iter().map(|b| {
        let corners = std::array::from_fn(|i| {
            let point = std::array::from_fn(|axis| if i & (1 << axis) == 0 { b.min[axis] } else { b.max[axis] });
            hitboxes::local_to_world(point, target)
        });
        BoxOutline { corners, hit: b.part == hit }
    }).collect();
    Snapshot { boxes, hit: hit.to_owned() }
}

pub(crate) fn record_animal(
    level: Option<LevelRef>,
    target: TargetTransform,
    shape: hitboxes::AnimalShape,
    size: Option<[f32; 2]>,
    hit: &str,
) {
    if let Some(level) = level {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((level, animal_snapshot(target, shape, size, hit)));
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let token = reg.play_to_client_typed::<Vec<String>>(PayloadId(PAYLOAD.into()), |parts, _cx| {
        let packet: Snapshot = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((packet, TTL));
        Ok(())
    });
    let _ = TO_CLIENT.set(token);
}

pub fn toggle(host: &dyn ServerHost, player: PlayerRef) -> Option<bool> {
    if player.permission_level(host).unwrap_or(0) < 2 { return None; }
    let mut enabled = ENABLED.lock().unwrap_or_else(|e| e.into_inner());
    let enabled = enabled.get_or_insert_with(HashSet::new);
    if enabled.remove(&player.uuid()) { Some(false) } else { enabled.insert(player.uuid()); Some(true) }
}

pub fn forget(player: u128) {
    if let Some(enabled) = ENABLED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        enabled.remove(&player);
    }
}

pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % 10 != 0 { return; }
    let Some(token) = TO_CLIENT.get() else { return };
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some((hit_level, packet)) = last else { return };
    if hit_level != level { return; }
    let Ok(json) = ::serde_json::to_string(&packet) else { return };
    let enabled = ENABLED.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    for player in host.players().server_players() {
        if enabled.contains(&player.uuid()) && player.level(&*host) == Some(level) && player.permission_level(&*host).unwrap_or(0) >= 2 {
            if let Err(e) = token.send(host, player, &super::super::chunks(&json, 4000)) {
                log::warn!("foundry: hitbox debug sync wasn't sent: {e:?}");
            }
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

pub fn draw(draw: &mut dyn WorldDrawContext) {
    let snapshot = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some((snapshot, _)) = snapshot else { return };
    for b in &snapshot.boxes {
        let color = if b.hit { 0xFFFF_4444 } else { 0xFF44_FFFF };
        let mut lines = Vec::with_capacity(12);
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    lines.push(WorldLine::new(b.corners[i], b.corners[i | bit], color, 2.0, WorldDepth::Tested));
                }
            }
        }
        let _ = draw.lines(&lines);
        if b.hit {
            let p = b.corners[7];
            let _ = draw.name_tag(p, &Text::literal(snapshot.hit.clone()), NameTagOptions::new(true, true, 0xF0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Kind, Side};
    use crate::core::hitboxes::Pose;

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
}
