//! The lying pose of downed animals and bodies (client). Filled by A1.

use crate::core::animals::knock::is_hard_excluded_kind;
use mod_api::*;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::Mutex;

const CAP: usize = 512;

static DIMS: Mutex<Option<HashMap<u32, (f32, f32)>>> = Mutex::new(None);

fn note(id: u32, dims: Option<(f32, f32)>) {
    let mut map = DIMS.lock().unwrap_or_else(|e| e.into_inner());
    match dims {
        Some(pair) => {
            let map = map.get_or_insert_with(HashMap::new);
            if map.len() >= CAP {
                map.clear();
            }
            map.insert(id, pair);
        }
        None => {
            if let Some(map) = map.as_mut() {
                map.remove(&id);
            }
        }
    }
}

fn noted(id: u32) -> Option<(f32, f32)> {
    DIMS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&id).copied())
}

/// Root pose rotated 90 degrees onto its flank with feet anchored at y = 24 texels.
fn lying_pose(base: [f32; 9], width: f32, height: f32) -> PartPose {
    let (w, h) = (width * 16.0, height * 16.0);
    let mut pose = PartPose::offset_and_rotation(
        base[0] + (24.0 - h * 0.5),
        base[1] + (24.0 - w * 0.5),
        base[2],
        base[3],
        base[4],
        base[5] + FRAC_PI_2,
    );
    pose.x_scale = base[6];
    pose.y_scale = base[7];
    pose.z_scale = base[8];
    pose
}

/// A1.
pub fn render(host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) {
    let kind = event.entity.kind;
    if is_hard_excluded_kind(kind) || matches!(kind, "minecraft:villager" | "minecraft:wandering_trader") {
        note(event.entity.id, None);
        return;
    }
    if super::def(host, kind).is_none() {
        note(event.entity.id, None);
        return;
    }
    let Some(dims) = host.entity_type_dimensions(kind) else {
        note(event.entity.id, None);
        return;
    };
    let scale = if event.entity.baby { 0.5 } else { 1.0 };
    note(event.entity.id, Some((dims.width * scale, dims.height * scale)));
}

/// A1.
pub fn posed(event: &mut LivingModelPosedEvent<'_>) {
    let Some(living) = event.entity.living else { return };
    if !matches!(living.pose, Pose::Sleeping) || living.bed_orientation.is_some() {
        return;
    }
    let Some((width, height)) = noted(event.entity.id) else { return };
    let root = event.model.root();
    let pose = lying_pose(*root.local_pose, width, height);
    let _ = event.model.set_pose(root.index, pose);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lying_pose_rotates_ninety_degrees_and_places_flank_on_ground() {
        let base = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let cow = lying_pose(base, 0.9, 1.4);
        assert!((cow.x - (24.0 - 11.2)).abs() < 1e-4);
        assert!((cow.y - (24.0 - 7.2)).abs() < 1e-4);
        assert!((cow.z_rot - FRAC_PI_2).abs() < 1e-5);
        assert_eq!((cow.x_scale, cow.y_scale, cow.z_scale), (1.0, 1.0, 1.0));

        let shifted = [1.0, -2.0, 3.0, 0.1, 0.2, 0.3, 0.5, 0.5, 0.5];
        let baby = lying_pose(shifted, 0.45, 0.7);
        assert!((baby.x - (1.0 + 24.0 - 5.6)).abs() < 1e-4);
        assert!((baby.y - (-2.0 + 24.0 - 3.6)).abs() < 1e-4);
        assert!((baby.z - 3.0).abs() < 1e-4);
        assert!((baby.z_rot - (0.3 + FRAC_PI_2)).abs() < 1e-5);
        assert_eq!((baby.x_scale, baby.y_scale, baby.z_scale), (0.5, 0.5, 0.5));
    }
}
