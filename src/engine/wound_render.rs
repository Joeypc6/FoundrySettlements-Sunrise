use super::citizens::{covers, Look};
use super::wound_layers::{self, BodyArea, Surface, WoundKind, WoundVisual};
use super::wound_wire::{VisiblePart, WireKind, WoundWire};
use crate::core::body_look::{LimbSig, LimbState};
use crate::core::garments::Coverage;
use crate::core::gore::MAX_WOUNDS;
use mod_api::*;
use std::sync::Mutex;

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

fn visible_wounds<'a>(wounds: &'a [u16], sig: &'a LimbSig) -> impl Iterator<Item = WoundWire> + 'a {
    wounds.iter().take(MAX_WOUNDS).filter_map(|raw| WoundWire::decode(*raw)).filter(|wire| {
        target(wire.part).slots.iter().all(|&slot| sig.0[slot] == LimbState::Natural)
    })
}

fn model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(root, "mark", CubeListBuilder::create().tex_offs(0, 0).add_box([-4.0, -4.0, 0.0], [8.0, 8.0, 0.0]), PartPose::ZERO);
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
        let kind = match wire.kind { WireKind::Cut => WoundKind::Cut, WireKind::Burn => WoundKind::Burn, WireKind::Infection => WoundKind::Infection, WireKind::Bleeding => WoundKind::Bleeding };
        let visual = WoundVisual { kind, severe: wire.severe, tended: wire.tended, seed: wire.seed, area: target.area };
        for layer in wound_layers::layers(visual, gore) {
            if !allowed(layer.surface, pass, clothes, armour) { continue; }
            let depth = if pass == Pass::Skin { 0.03 } else { 0.75 };
            let dx = (f32::from(wire.seed & 3) - 1.5) * 0.12;
            let dy = (f32::from((wire.seed >> 2) & 3) - 1.5) * 0.12;
            draw.push();
            draw.translate([part.x / 16.0, part.y / 16.0, part.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], part.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], part.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], part.x_rot.to_degrees(), [0.0; 3]);
            draw.translate([(target.x + dx) / 16.0, (target.y + dy) / 16.0, (target.z - depth) / 16.0]);
            draw.scale([target.size, target.size, 1.0]);
            draw.model_part(mark, &wound_layers::texture_id(layer), tint);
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

#[cfg(test)]
mod tests {
    use super::*;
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
