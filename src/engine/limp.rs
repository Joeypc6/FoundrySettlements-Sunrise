use mod_api::ModelPart;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gait {
    left_scale: f32,
    right_scale: f32,
    lean: f32,
    dip: f32,
}

fn gait(side: u8, severity: f32, walk_pos: f32, walk_speed: f32) -> Gait {
    let neutral = Gait { left_scale: 1.0, right_scale: 1.0, ..Gait::default() };
    if !matches!(side, 1 | 2) || !severity.is_finite() || !walk_pos.is_finite() || !walk_speed.is_finite() {
        return neutral;
    }
    let amount = severity.clamp(0.0, 1.0) * walk_speed.clamp(0.0, 1.0);
    let phase = (walk_pos * 0.6662).cos();
    let support = if side == 1 { (-phase).max(0.0) } else { phase.max(0.0) };
    let lean = if side == 1 { -1.0 } else { 1.0 } * amount * support * 0.18;
    Gait {
        left_scale: if side == 1 { 1.0 - amount * 0.65 } else { 1.0 },
        right_scale: if side == 2 { 1.0 - amount * 0.65 } else { 1.0 },
        lean,
        dip: amount * support * 0.045,
    }
}

/// Apply after walk, pose and action for upright walking; side 0=none, 1=left, 2=right; translate drawing down by the returned world-space dip before scaling.
pub(super) fn apply(root: &mut ModelPart, side: u8, severity: f32, walk_pos: f32, walk_speed: f32) -> f32 {
    let gait = gait(side, severity, walk_pos, walk_speed);
    if let Some(leg) = root.get_child_mut("left_leg") {
        leg.x_rot *= gait.left_scale;
    }
    if let Some(leg) = root.get_child_mut("right_leg") {
        leg.x_rot *= gait.right_scale;
    }
    if let Some(body) = root.get_child_mut("body") {
        body.z_rot += gait.lean;
    }
    gait.dip
}

#[cfg(test)]
mod tests {
    use super::gait;

    #[test]
    fn healthy_and_rest_are_neutral() {
        let neutral = gait(0, 0.0, 0.0, 1.0);
        assert_eq!(gait(1, 1.0, 0.0, 0.0), neutral);
        assert_eq!(gait(2, 0.0, 0.0, 1.0), neutral);
    }

    #[test]
    fn injury_shortens_only_the_affected_stride_and_scales_with_severity() {
        let left = gait(1, 1.0, 0.0, 1.0);
        let mild = gait(1, 0.25, 0.0, 1.0);
        let right = gait(2, 1.0, 0.0, 1.0);
        assert!(left.left_scale < mild.left_scale && mild.left_scale < 1.0);
        assert_eq!(left.right_scale, 1.0);
        assert_eq!(right.left_scale, 1.0);
        assert_eq!(left.left_scale, right.right_scale);
    }

    #[test]
    fn dip_follows_the_injured_sides_support_phase() {
        let opposite = std::f32::consts::PI / 0.6662;
        let left = gait(1, 1.0, opposite, 1.0);
        let right = gait(2, 1.0, 0.0, 1.0);
        assert!(left.dip > 0.0 && left.lean < 0.0);
        assert_eq!(left.dip, right.dip);
        assert_eq!(left.lean, -right.lean);
        assert_eq!(gait(1, 1.0, 0.0, 1.0).dip, 0.0);
    }

    #[test]
    fn bad_wire_values_never_make_nonfinite_transforms() {
        let neutral = gait(0, 0.0, 0.0, 1.0);
        assert_eq!(gait(3, 1.0, 0.0, 1.0), neutral);
        assert_eq!(gait(1, f32::NAN, 0.0, 1.0), neutral);
        assert_eq!(gait(1, 1.0, f32::INFINITY, 1.0), neutral);
        assert_eq!(gait(1, 1.0, 0.0, f32::NAN), neutral);
        assert_eq!(gait(1, 2.0, 0.0, 2.0), gait(1, 1.0, 0.0, 1.0));
    }
}
