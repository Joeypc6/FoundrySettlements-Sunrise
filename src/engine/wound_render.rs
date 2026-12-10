use super::citizens::{covers, Look};
use super::wound_layers::{self, BodyArea, Surface, WoundKind, WoundVisual};
use super::wound_wire::{VisiblePart, WireKind, WoundWire};
use crate::core::body_look::{LimbSig, LimbState};
use crate::core::garments::{Coverage, GarmentKind};
use crate::core::gore::MAX_WOUNDS;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass { Skin, Clothing }

#[derive(Clone, Copy)]
struct Target {
    model: &'static str,
    coverage: Coverage,
    armour: &'static [u8],
    slots: &'static [usize],
    x: f32,
    y: f32,
    z: f32,
    size: f32,
    area: BodyArea,
}

fn target(part: VisiblePart) -> Target {
    use VisiblePart::*;
    let (model, coverage, armour, slots, x, y, z, size, area): (_, _, &'static [u8], &'static [usize], _, _, _, _, _) = match part {
        Head => ("head", Coverage::HEAD, &[0], &[], 0.0, -4.0, -4.0, 0.75, BodyArea::HeadOrTorso),
        Torso => ("body", Coverage::TORSO, &[1], &[], 0.0, 5.0, -2.0, 0.75, BodyArea::HeadOrTorso),
        LeftEye => ("head", Coverage::HEAD, &[0], &[9], 2.0, -5.0, -4.0, 0.35, BodyArea::HeadOrTorso),
        RightEye => ("head", Coverage::HEAD, &[0], &[8], -2.0, -5.0, -4.0, 0.35, BodyArea::HeadOrTorso),
        LeftEar => ("head", Coverage::HEAD, &[0], &[11], 2.5, -4.0, -4.0, 0.35, BodyArea::HeadOrTorso),
        RightEar => ("head", Coverage::HEAD, &[0], &[10], -2.5, -4.0, -4.0, 0.35, BodyArea::HeadOrTorso),
        Jaw => ("head", Coverage::HEAD, &[0], &[12], 0.0, -1.5, -4.0, 0.35, BodyArea::HeadOrTorso),
        Nose => ("head", Coverage::HEAD, &[0], &[13], 0.0, -4.0, -4.0, 0.35, BodyArea::HeadOrTorso),
        LeftArm => ("left_arm", Coverage::ARMS, &[1], &[1], 1.0, 3.0, -2.0, 0.4, BodyArea::Limb),
        RightArm => ("right_arm", Coverage::ARMS, &[1], &[0], -1.0, 3.0, -2.0, 0.4, BodyArea::Limb),
        LeftHand | LeftFinger => ("left_arm", Coverage::ARMS, &[1], &[1, 3], 1.0, 8.0, -2.0, 0.3, BodyArea::Limb),
        RightHand | RightFinger => ("right_arm", Coverage::ARMS, &[1], &[0, 2], -1.0, 8.0, -2.0, 0.3, BodyArea::Limb),
        LeftLeg => ("left_leg", Coverage::LEGS, &[2, 3], &[5], 0.0, 4.0, -2.0, 0.4, BodyArea::Limb),
        RightLeg => ("right_leg", Coverage::LEGS, &[2, 3], &[4], 0.0, 4.0, -2.0, 0.4, BodyArea::Limb),
        LeftFoot | LeftToe => ("left_leg", Coverage::LEGS, &[2, 3], &[5, 7], 0.0, 10.0, -2.0, 0.3, BodyArea::Limb),
        RightFoot | RightToe => ("right_leg", Coverage::LEGS, &[2, 3], &[4, 6], 0.0, 10.0, -2.0, 0.3, BodyArea::Limb),
    };
    Target { model, coverage, armour, slots, x, y, z, size, area }
}

fn allowed(surface: Surface, pass: Pass, clothes: bool, armour: bool) -> bool {
    match (surface, pass) {
        (Surface::Skin, Pass::Skin) => !clothes && !armour,
        (Surface::Clothing, Pass::Clothing) => clothes,
        (Surface::Both, Pass::Clothing) => true,
        _ => false,
    }
}

fn visual_kind(kind: WireKind) -> WoundKind {
    match kind { WireKind::Cut => WoundKind::Cut, WireKind::Burn => WoundKind::Burn, WireKind::Infection => WoundKind::Infection, WireKind::Bleeding => WoundKind::Bleeding, WireKind::Frostbite => WoundKind::Frostbite, WireKind::Scar => WoundKind::Scar }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Face { x: f32, z: f32, yaw: f32, width: f32 }

fn faces(layer: wound_layers::Layer, target: Target, dx: f32, depth: f32, arm_bounds: Option<(f32, f32)>) -> Vec<Face> {
    if !layer.wraps_all_faces() {
        return vec![Face { x: target.x + dx, z: target.z - depth, yaw: 0.0, width: target.size }];
    }
    let (center, width, length) = match target.model {
        "head" => (0.0, 8.0, 8.0),
        "body" => (0.0, 8.0, 4.0),
        "left_arm" => (1.0, 4.0, 4.0),
        "right_arm" => (-1.0, 4.0, 4.0),
        _ => (0.0, 4.0, 4.0),
    };
    let (center, width) = arm_bounds.unwrap_or((center, width));
    let half_width = width / 2.0 + depth;
    let half_length = length / 2.0 + depth;
    vec![
        Face { x: center, z: -half_length, yaw: 0.0, width: half_width / 4.0 },
        Face { x: center, z: half_length, yaw: 180.0, width: half_width / 4.0 },
        Face { x: center - half_width, z: 0.0, yaw: 90.0, width: half_length / 4.0 },
        Face { x: center + half_width, z: 0.0, yaw: -90.0, width: half_length / 4.0 },
    ]
}

fn skin_arm_bounds(part: &ModelPart) -> Option<(f32, f32)> {
    let mut vertices = part.polygons.iter().take(6).flat_map(|face| face.vertices.iter());
    let first = vertices.next()?.pos[0];
    let (min, max) = vertices.fold((first, first), |(min, max), vertex| (min.min(vertex.pos[0]), max.max(vertex.pos[0])));
    Some(((min + max) / 2.0, max - min))
}

fn wrap_depth(garments: &[super::citizens::WornGarment], outfit: bool, target: Target) -> f32 {
    let outfit = if outfit && target.model != "head" { 0.25_f32 } else { 0.0 };
    let garment = garments.iter().filter_map(|w| GarmentKind::ALL.get(w.kind as usize))
        .filter(|kind| kind.coverage().overlaps(target.coverage))
        .copied()
        .map(super::citizens::garment_grow).fold(outfit, f32::max);
    garment + 0.03
}

fn visible_wounds<'a>(wounds: &'a [u16], sig: &'a LimbSig) -> impl Iterator<Item = WoundWire> + 'a {
    wounds.iter().take(MAX_WOUNDS).filter_map(|raw| WoundWire::decode(*raw)).filter(|wire| {
        target(wire.part).slots.iter().all(|&slot| sig.0[slot] == LimbState::Natural)
    })
}

fn model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(root, "mark", CubeListBuilder::create().tex_offs(0, 0).add_box_faces([-4.0, -4.0, 0.0], [8.0, 8.0, 0.0], &[Direction::North]), PartPose::ZERO);
    LayerDefinition::create(mesh, 8, 8).bake_root()
}

static MODEL: Mutex<Option<ModelPart>> = Mutex::new(None);

fn draw_pass(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, look: &Look, sig: &LimbSig, gore: bool, tint: u32, pass: Pass) {
    let Ok(mut guard) = MODEL.lock() else { return };
    let mark = guard.get_or_insert_with(model);
    for wire in visible_wounds(&look.wounds, sig) {
        let target = target(wire.part);
        let Some(part) = root.get_child(target.model).filter(|part| part.visible) else { continue };
        let clothes = covers(&look.garments, target.coverage) || (look.outfit && target.model != "head");
        let armour = look.armour.iter().any(|w| target.armour.contains(&w.slot));
        let kind = visual_kind(wire.kind);
        let visual = WoundVisual { kind, severe: wire.severe, tended: wire.tended, seed: wire.seed, area: target.area };
        for layer in wound_layers::layers(visual, gore) {
            if !allowed(layer.surface, pass, clothes, armour) { continue; }
            let depth = if pass == Pass::Skin { if wire.kind == WireKind::Infection { 0.029 } else { 0.03 } } else { 0.75 };
            let dx = (f32::from(wire.seed & 3) - 1.5) * 0.12;
            let dy = (f32::from((wire.seed >> 2) & 3) - 1.5) * 0.12;
            draw.push();
            draw.translate([part.x / 16.0, part.y / 16.0, part.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], part.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], part.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], part.x_rot.to_degrees(), [0.0; 3]);
            let arm_bounds = if layer.wraps_all_faces() && matches!(target.model, "left_arm" | "right_arm") && !covers(&look.garments, target.coverage) {
                let Some(bounds) = skin_arm_bounds(part) else { draw.pop(); continue };
                Some(bounds)
            } else { None };
            for face in faces(layer, target, dx, if layer.wraps_all_faces() { wrap_depth(&look.garments, look.outfit, target) } else { depth }, arm_bounds) {
                draw.push();
                draw.translate([face.x / 16.0, (target.y + dy) / 16.0, face.z / 16.0]);
                draw.rotate_about([0.0, 1.0, 0.0], face.yaw, [0.0; 3]);
                draw.scale([face.width, target.size, 1.0]);
                draw.model_part(mark, &wound_layers::texture_id(layer), tint);
                draw.pop();
            }
            draw.pop();
        }
    }
}

pub(super) fn skin(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, look: &Look, sig: &LimbSig, gore: bool, tint: u32) {
    draw_pass(draw, root, look, sig, gore, tint, Pass::Skin);
}

pub(super) fn clothing(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, look: &Look, sig: &LimbSig, gore: bool, tint: u32) {
    draw_pass(draw, root, look, sig, gore, tint, Pass::Clothing);
}

const DRIP_INTERVAL: Duration = Duration::from_secs(1);
const SAMPLE_LIFETIME: Duration = Duration::from_millis(250);
const CACHE_LIFETIME: Duration = Duration::from_secs(30);
const DRIP_CAP: usize = 256;

struct Sample { at: [f64; 3], seen: Instant, bleed: u8 }

fn drip_interval(bleed: u8) -> Duration {
    let interval_ms = 255_000 / u64::from(bleed.max(1));
    Duration::from_millis(interval_ms.min(10_000))
}

#[derive(Default)]
struct Drips { pending: HashMap<u32, Sample>, last: HashMap<u32, Instant> }

impl Drips {
    fn note(&mut self, id: u32, at: [f64; 3], bleed: u8, now: Instant) {
        self.pending.retain(|_, sample| now.saturating_duration_since(sample.seen) <= SAMPLE_LIFETIME);
        if bleed == 0 || at.iter().any(|v| !v.is_finite()) || (self.pending.len() >= DRIP_CAP && !self.pending.contains_key(&id)) { return; }
        self.pending.insert(id, Sample { at, seen: now, bleed });
    }
    fn drain(&mut self, now: Instant) -> Vec<[f64; 3]> {
        self.last.retain(|_, last| now.saturating_duration_since(*last) <= CACHE_LIFETIME);
        let pending = std::mem::take(&mut self.pending);
        let mut result = Vec::new();
        for (id, sample) in pending {
            if now.saturating_duration_since(sample.seen) > SAMPLE_LIFETIME { continue; }
            if self.last.get(&id).is_some_and(|last| now.saturating_duration_since(*last) < drip_interval(sample.bleed)) { continue; }
            if self.last.len() >= DRIP_CAP && !self.last.contains_key(&id) { continue; }
            self.last.insert(id, now);
            result.push(sample.at);
        }
        result
    }
}

static DRIPS: Mutex<Option<Drips>> = Mutex::new(None);

fn rotate_x(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}
fn rotate_y(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}
fn rotate_z(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

fn world_point(entity: [f64; 3], yaw: f32, part: &ModelPart, local: [f32; 3], drop: f32, limp: f32) -> [f64; 3] {
    let mut p = local.map(|v| f64::from(v) / 16.0);
    p = rotate_x(p, f64::from(part.x_rot));
    p = rotate_y(p, f64::from(part.y_rot));
    p = rotate_z(p, f64::from(part.z_rot));
    p[0] += f64::from(part.x) / 16.0;
    p[1] += f64::from(part.y) / 16.0 - 1.501;
    p[2] += f64::from(part.z) / 16.0;
    let scale = f64::from(super::citizens::SCALE);
    p = [p[0] * scale, -p[1] * scale - f64::from(drop + limp), -p[2] * scale];
    p = rotate_y(p, -f64::from(yaw).to_radians());
    [entity[0] + p[0], entity[1] + p[1], entity[2] + p[2]]
}

fn drip_eligible(wire: WoundWire, gore: bool, pose: u8, visible: bool, armour: bool) -> bool {
    gore && pose == 0 && visible && !armour && wire.kind == WireKind::Bleeding && !wire.tended
}

pub(super) fn note_drip(entity: &EntityRenderState, root: &ModelPart, look: &Look, sig: &LimbSig, gore: bool, pose: u8, drop: f32, limp: f32) {
    if let Ok(mut guard) = DRIPS.lock() { if let Some(drips) = guard.as_mut() { drips.pending.remove(&entity.id); } }
    if !gore || pose != 0 || !entity.yaw.is_finite() { return; }
    for wire in visible_wounds(&look.wounds, sig) {
        let target = target(wire.part);
        let Some(part) = root.get_child(target.model).filter(|p| p.visible) else { continue };
        let clothes = covers(&look.garments, target.coverage) || (look.outfit && target.model != "head");
        let armour = look.armour.iter().any(|w| target.armour.contains(&w.slot));
        if !drip_eligible(wire, gore, pose, part.visible, armour) { continue; }
        let dx = (f32::from(wire.seed & 3) - 1.5) * 0.12;
        let dy = (f32::from((wire.seed >> 2) & 3) - 1.5) * 0.12;
        let depth = if clothes { 0.75 } else { 0.03 };
        let at = world_point(entity.position, entity.yaw, part, [target.x + dx, target.y + dy, target.z - depth], drop, limp);
        if let Ok(mut guard) = DRIPS.lock() { guard.get_or_insert_with(Drips::default).note(entity.id, at, look.bleed, Instant::now()); }
        break;
    }
}

pub(super) fn take_drips(gore: bool) -> Vec<[f64; 3]> {
    let Ok(mut guard) = DRIPS.lock() else { return Vec::new() };
    let drips = guard.get_or_insert_with(Drips::default);
    if !gore { drips.pending.clear(); return Vec::new(); }
    drips.drain(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frostbite_uses_skin_overlays_with_or_without_gore() {
        for (severe, sprite) in [(false, "frost_mild"), (true, "frost_severe")] {
            for gore in [false, true] {
                let visual = WoundVisual { kind: visual_kind(WireKind::Frostbite), severe, tended: false, seed: 3, area: BodyArea::Limb };
                assert_eq!(wound_layers::layers(visual, gore), [wound_layers::Layer { surface: Surface::Skin, sprite }]);
            }
        }
    }
    #[test]
    fn mark_has_one_outward_face_with_uvs_inside_the_sprite() {
        let model = model();
        let mark = model.get_child("mark").unwrap();
        assert_eq!(mark.polygons.len(), 1);
        let polygon = &mark.polygons[0];
        assert_eq!(polygon.normal, [0.0, 0.0, -1.0]);
        for vertex in polygon.vertices {
            assert!((0.0..=1.0).contains(&vertex.u));
            assert!((0.0..=1.0).contains(&vertex.v));
            assert_eq!(vertex.pos[2], 0.0);
        }
        let wrap = wound_layers::Layer { surface: Surface::Both, sprite: "bandage_limb" };
        for (face, expected) in faces(wrap, target(VisiblePart::LeftArm), 0.0, 0.75, None).iter().zip([[0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]]) {
            let radians = face.yaw.to_radians();
            let actual = [-radians.sin(), -radians.cos()];
            assert!((actual[0] - expected[0]).abs() < 1e-6);
            assert!((actual[1] - expected[1]).abs() < 1e-6);
        }
    }
    #[test]
    fn wraps_cover_four_sides_at_actual_part_bounds() {
        let wrap = wound_layers::Layer { surface: Surface::Both, sprite: "bandage_limb" };
        let arm = faces(wrap, target(VisiblePart::LeftArm), 0.4, 0.75, None);
        assert_eq!(arm.len(), 4);
        assert_eq!(arm.iter().map(|f| f.yaw).collect::<Vec<_>>(), [0.0, 180.0, 90.0, -90.0]);
        assert_eq!((arm[0].x, arm[0].z), (1.0, -2.75));
        assert_eq!((arm[1].x, arm[1].z), (1.0, 2.75));
        assert_eq!((arm[2].x, arm[3].x), (-1.75, 3.75));
        let torso = faces(wrap, target(VisiblePart::Torso), 0.0, 0.75, None);
        assert_eq!((torso[2].x, torso[3].x), (-4.75, 4.75));
        assert_eq!(torso[0].width, 4.75 / 4.0);
        assert_eq!(torso[2].width, 2.75 / 4.0);
        let mark = wound_layers::Layer { surface: Surface::Skin, sprite: "cut_skin_0" };
        let face = faces(mark, target(VisiblePart::LeftArm), 0.4, 0.03, None);
        assert_eq!(face.len(), 1);
        assert_eq!(face[0].x, 1.4);
        assert_eq!(face[0].yaw, 0.0);
    }
    #[test]
    fn wraps_fit_bare_and_clothed_posed_arms() {
        let wrap = wound_layers::Layer { surface: Surface::Both, sprite: "bandage_limb" };
        let mut garments = Vec::new();
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        mesh.add_or_replace_child(root, "arm", CubeListBuilder::create().add_box([-1.0, -2.0, -2.0], [3.0, 12.0, 4.0]), PartPose::offset(5.0, 2.0, 0.0));
        let mut model = LayerDefinition::create(mesh, 8, 8).bake_root();
        let part = model.get_child_mut("arm").unwrap();
        part.x_rot = 0.7;
        part.y_rot = -0.3;
        part.z_rot = 0.4;
        for (kind, grow) in [(None, 0.0), (Some(GarmentKind::Shirt), 0.4), (Some(GarmentKind::Parka), 0.65)] {
            garments.clear();
            if let Some(kind) = kind {
                garments.push(super::super::citizens::WornGarment { kind: GarmentKind::ALL.iter().position(|k| *k == kind).unwrap() as u8, ..Default::default() });
            }
            for (visible, center) in [(VisiblePart::LeftArm, 1.0), (VisiblePart::RightArm, -1.0)] {
                let target = target(visible);
                let depth = wrap_depth(&garments, false, target);
                assert!((depth - grow - 0.03).abs() < 1e-6);
                let bounds = if kind.is_none() { Some((if center > 0.0 { 0.5 } else { -0.5 }, 3.0)) } else { None };
                if kind.is_none() && center > 0.0 { assert_eq!(skin_arm_bounds(part), bounds); }
                let faces = faces(wrap, target, 0.4, depth, bounds);
                assert_eq!(faces.len(), 4);
                assert_eq!(faces.iter().map(|f| f.yaw).collect::<Vec<_>>(), [0.0, 180.0, 90.0, -90.0]);
                let x_extent = if kind.is_none() { 1.5 + 0.03 } else { 2.0 + grow + 0.03 };
                let center = bounds.map_or(center, |b| b.0);
                let z_extent = 2.0 + grow + 0.03;
                for (index, (face, expected)) in faces.iter().zip([[center, -z_extent], [center, z_extent], [center - x_extent, 0.0], [center + x_extent, 0.0]]).enumerate() {
                    assert!((face.x - expected[0]).abs() < 1e-6 && (face.z - expected[1]).abs() < 1e-6);
                    assert!((face.width * 4.0 - if index < 2 { x_extent } else { z_extent }).abs() < 1e-6);
                    let actual = world_point([0.0; 3], 0.0, part, [face.x, target.y, face.z], 0.0, 0.0);
                    let surface = world_point([0.0; 3], 0.0, part, [expected[0], target.y, expected[1]], 0.0, 0.0);
                    assert!(actual.iter().zip(surface).all(|(a, b)| (a - b).abs() < 1e-6));
                }
            }
        }
    }
    #[test]
    fn drips_require_a_visible_untended_bleeding_wound() {
        let mut wound = WoundWire { part: VisiblePart::LeftArm, kind: WireKind::Bleeding, severe: false, tended: false, seed: 0 };
        assert!(drip_eligible(wound, true, 0, true, false));
        assert!(!drip_eligible(wound, false, 0, true, false));
        assert!(!drip_eligible(wound, true, 3, true, false));
        assert!(!drip_eligible(wound, true, 0, false, false));
        assert!(!drip_eligible(wound, true, 0, true, true));
        wound.tended = true;
        assert!(!drip_eligible(wound, true, 0, true, false));
        wound.tended = false;
        wound.kind = WireKind::Cut;
        assert!(!drip_eligible(wound, true, 0, true, false));
    }
    #[test]
    fn drip_throttle_is_per_colonist_and_prunes_stale_entries() {
        let mut drips = Drips::default();
        let now = Instant::now();
        drips.note(1, [1.0, 2.0, 3.0], 255, now);
        drips.note(1, [4.0, 5.0, 6.0], 255, now);
        drips.note(2, [7.0, 8.0, 9.0], 255, now);
        assert_eq!(drips.drain(now).len(), 2);
        drips.note(1, [0.0; 3], 255, now);
        assert!(drips.drain(now).is_empty());
        let later = now + DRIP_INTERVAL;
        drips.note(1, [0.0; 3], 255, later);
        assert_eq!(drips.drain(later).len(), 1);
        drips.note(3, [0.0; 3], 255, later);
        assert!(drips.drain(later + CACHE_LIFETIME + DRIP_INTERVAL).is_empty());
        assert!(drips.last.is_empty());
    }
    #[test]
    fn drip_cadence_tracks_current_bleed_and_stops_at_zero() {
        let mut drips = Drips::default();
        let now = Instant::now();
        drips.note(1, [0.0; 3], 26, now);
        assert_eq!(drips.drain(now).len(), 1);
        let later = now + Duration::from_secs(1);
        drips.note(1, [0.0; 3], 26, later);
        assert!(drips.drain(later).is_empty());
        drips.note(1, [0.0; 3], 255, later);
        assert_eq!(drips.drain(later).len(), 1);
        drips.note(1, [0.0; 3], 0, later + Duration::from_secs(10));
        assert!(drips.drain(later + Duration::from_secs(10)).is_empty());
        assert_eq!(drip_interval(1), Duration::from_secs(10));
        assert_eq!(drip_interval(255), Duration::from_secs(1));
    }
    #[test]
    fn world_point_tracks_part_rotation_and_body_yaw() {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        mesh.add_or_replace_child(root, "part", CubeListBuilder::create(), PartPose::ZERO);
        let mut model = LayerDefinition::create(mesh, 8, 8).bake_root();
        let part = model.get_child_mut("part").unwrap();
        part.x_rot = std::f32::consts::FRAC_PI_2;
        let a = world_point([10.0, 20.0, 30.0], 0.0, part, [0.0, 16.0, 0.0], 0.0, 0.0);
        let b = world_point([10.0, 20.0, 30.0], 90.0, part, [0.0, 16.0, 0.0], 0.0, 0.0);
        assert!((a[2] - (30.0 - f64::from(super::super::citizens::SCALE))).abs() < 1e-5);
        assert!((b[0] - (10.0 + f64::from(super::super::citizens::SCALE))).abs() < 1e-5);
        assert!((b[2] - 30.0).abs() < 1e-5);
    }
    #[test]
    fn surfaces_respect_coverage_and_draw_order() {
        assert!(allowed(Surface::Skin, Pass::Skin, false, false));
        assert!(!allowed(Surface::Skin, Pass::Skin, true, false));
        assert!(!allowed(Surface::Skin, Pass::Skin, false, true));
        assert!(!allowed(Surface::Clothing, Pass::Clothing, false, false));
        assert!(allowed(Surface::Clothing, Pass::Clothing, true, false));
        assert!(allowed(Surface::Both, Pass::Clothing, false, false));
        assert!(!allowed(Surface::Both, Pass::Skin, false, false));
    }
    #[test]
    fn malformed_excess_and_missing_parts_are_ignored() {
        use crate::core::body::{Kind, Side};
        let wire = WoundWire { part: VisiblePart::LeftHand, kind: WireKind::Cut, severe: false, tended: false, seed: 3 }.encode();
        let mut input = vec![wire; MAX_WOUNDS + 1];
        input[0] = 31;
        assert_eq!(visible_wounds(&input, &LimbSig::default()).count(), MAX_WOUNDS - 1);
        let missing = LimbSig::default().with(Kind::Arm, Side::Left, LimbState::Missing);
        assert_eq!(visible_wounds(&input, &missing).count(), 0);
    }
    #[test]
    fn parts_follow_the_correct_limb_and_prosthetic_ancestors() {
        let hand = target(VisiblePart::LeftHand);
        assert_eq!(hand.model, "left_arm");
        assert_eq!(hand.slots, &[1, 3]);
        assert_eq!(target(VisiblePart::RightToe).slots, &[4, 6]);
        assert_eq!(target(VisiblePart::RightEye).model, "head");
    }
}
