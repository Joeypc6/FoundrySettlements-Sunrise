//! Policy for collecting items encountered during an existing route.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Other,
    PlayerDrop { age_ticks: u64 },
    DeliberateDrop,
    Unknown,
}

pub const PLAYER_DROP_GRACE_TICKS: u64 = 200;
pub const PICKUP_REACH: f64 = 3.0;

pub fn may_pick_up(position: [f64; 3], item_position: [f64; 3], origin: Origin, foreign_claim: bool, count: u32, free: u32) -> bool {
    if foreign_claim || count == 0 || count > free || !position.iter().chain(item_position.iter()).all(|v| v.is_finite()) {
        return false;
    }
    let distance_squared: f64 = (0..3).map(|i| (position[i] - item_position[i]).powi(2)).sum();
    distance_squared <= PICKUP_REACH * PICKUP_REACH
        && match origin {
            Origin::Other => true,
            Origin::PlayerDrop { age_ticks } => age_ticks >= PLAYER_DROP_GRACE_TICKS,
            Origin::DeliberateDrop | Origin::Unknown => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(origin: Origin, foreign: bool, count: u32, free: u32) -> bool {
        may_pick_up([0.0; 3], [3.0, 0.0, 0.0], origin, foreign, count, free)
    }

    #[test]
    fn respects_claims_and_complete_stack_capacity() {
        assert!(allowed(Origin::Other, false, 4, 4));
        assert!(!allowed(Origin::Other, true, 4, 4));
        assert!(!allowed(Origin::Other, false, 4, 3));
        assert!(!allowed(Origin::Other, false, 0, 4));
    }

    #[test]
    fn protects_player_and_deliberate_drops() {
        assert!(!allowed(Origin::PlayerDrop { age_ticks: PLAYER_DROP_GRACE_TICKS - 1 }, false, 1, 1));
        assert!(allowed(Origin::PlayerDrop { age_ticks: PLAYER_DROP_GRACE_TICKS }, false, 1, 1));
        assert!(!allowed(Origin::DeliberateDrop, false, 1, 1));
        assert!(!allowed(Origin::Unknown, false, 1, 1));
    }

    #[test]
    fn pickup_is_only_within_reach_and_rejects_invalid_positions() {
        assert!(!may_pick_up([0.0; 3], [3.01, 0.0, 0.0], Origin::Other, false, 1, 1));
        assert!(!may_pick_up([f64::NAN, 0.0, 0.0], [0.0; 3], Origin::Other, false, 1, 1));
    }
}
