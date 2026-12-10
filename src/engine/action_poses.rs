use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionPose {
    Swing,
    Eat,
    DrawBow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ArmRotations {
    pub right: [f32; 3],
    pub left: Option<[f32; 3]>,
}

pub(super) fn bow_draw_cue(draw: Option<(u64, u16)>, now: u64) -> Option<(u8, u16)> {
    let (started_at, duration_ticks) = draw?;
    let elapsed = now.checked_sub(started_at)?;
    if duration_ticks == 0 { return None; }
    let progress = elapsed.min(u64::from(duration_ticks)) * 100 / u64::from(duration_ticks);
    Some((ActionPose::DrawBow.code(), progress as u16))
}

impl ActionPose {
    pub(super) fn code(self) -> u8 {
        match self { Self::Swing => 1, Self::Eat => 2, Self::DrawBow => 3 }
    }

    pub(super) fn from_code(code: u8) -> Option<Self> {
        match code { 1 => Some(Self::Swing), 2 => Some(Self::Eat), 3 => Some(Self::DrawBow), _ => None }
    }

    pub(super) fn duration(self) -> f32 {
        match self {
            Self::Swing => 6.0,
            Self::Eat => 32.0,
            Self::DrawBow => 20.0,
        }
    }

    pub(super) fn rotations(self, elapsed: f32, head_pitch: f32, head_yaw: f32) -> Option<ArmRotations> {
        if !elapsed.is_finite() || elapsed < 0.0 || (self != Self::DrawBow && elapsed >= self.duration()) {
            return None;
        }
        let progress = elapsed / self.duration();
        match self {
            Self::Swing => {
                let swing = (progress * PI).sin();
                Some(ArmRotations { right: [-PI / 10.0 - 1.5 * swing, 0.0, 0.05], left: None })
            }
            Self::Eat => {
                let bite = (elapsed * PI / 4.0).sin();
                Some(ArmRotations { right: [-1.25 + head_pitch - 0.15 * bite, head_yaw - 0.2, 0.1], left: None })
            }
            Self::DrawBow => {
                let draw = elapsed.min(1.0);
                Some(ArmRotations {
                    right: [-PI / 2.0 + head_pitch, head_yaw - 0.1, 0.0],
                    left: Some([-PI / 2.0 + head_pitch, head_yaw + 0.1 + 0.4 * draw, 0.0]),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swing_moves_forward_and_returns_before_expiring() {
        let start = ActionPose::Swing.rotations(0.0, 0.0, 0.0).unwrap();
        let middle = ActionPose::Swing.rotations(3.0, 0.0, 0.0).unwrap();
        let end = ActionPose::Swing.rotations(5.99, 0.0, 0.0).unwrap();
        assert!(middle.right[0] < start.right[0] - 1.0);
        assert!((end.right[0] - start.right[0]).abs() < 0.02);
        assert_eq!(middle.left, None);
        assert_eq!(ActionPose::Swing.rotations(6.0, 0.0, 0.0), None);
    }

    #[test]
    fn eating_bites_with_hand_near_face_and_tracks_head() {
        let a = ActionPose::Eat.rotations(0.0, 0.3, 0.4).unwrap();
        let b = ActionPose::Eat.rotations(2.0, 0.3, 0.4).unwrap();
        assert!(a.right[0] < -0.9 && a.right[0] > -1.0);
        assert!(b.right[0] < a.right[0]);
        assert!((a.right[1] - 0.2).abs() < 0.001);
        assert_eq!(a.left, None);
    }

    #[test]
    fn bow_raises_both_arms_and_draws_toward_aim() {
        let start = ActionPose::DrawBow.rotations(0.0, 0.2, 0.3).unwrap();
        let late = ActionPose::DrawBow.rotations(1.0, 0.2, 0.3).unwrap();
        assert!((start.right[0] - (-PI / 2.0 + 0.2)).abs() < 0.001);
        assert!(late.left.unwrap()[1] > start.left.unwrap()[1]);
        assert_eq!(ActionPose::DrawBow.rotations(20.0, 0.2, 0.3), Some(late));
    }

    #[test]
    fn invalid_or_expired_times_have_no_pose() {
        for action in [ActionPose::Swing, ActionPose::Eat, ActionPose::DrawBow] {
            for time in [-1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(action.rotations(time, 0.0, 0.0), None);
            }
        }
        assert_eq!(ActionPose::Eat.rotations(ActionPose::Eat.duration(), 0.0, 0.0), None);
    }
}

#[cfg(test)]
mod cue_tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_unknown_codes_are_inert() {
        for pose in [ActionPose::Swing, ActionPose::Eat, ActionPose::DrawBow] {
            assert_eq!(ActionPose::from_code(pose.code()), Some(pose));
        }
        assert_eq!(ActionPose::from_code(0), None);
        assert_eq!(ActionPose::from_code(255), None);
    }

    #[test]
    fn bow_cue_tracks_authoritative_draw_and_cancellation() {
        assert_eq!(bow_draw_cue(Some((100, 20)), 99), None);
        assert_eq!(bow_draw_cue(Some((100, 0)), 100), None);
        assert_eq!(bow_draw_cue(Some((100, 20)), 100), Some((ActionPose::DrawBow.code(), 0)));
        assert_eq!(bow_draw_cue(Some((100, 20)), 110), Some((ActionPose::DrawBow.code(), 50)));
        assert_eq!(bow_draw_cue(Some((100, 20)), 140), Some((ActionPose::DrawBow.code(), 100)));
        assert_eq!(bow_draw_cue(None, 140), None);
    }
}
