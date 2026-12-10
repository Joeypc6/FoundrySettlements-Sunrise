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

// Deliberate drops must use the persistent never-pickup delay until an explicit collection policy clears it.
pub fn eligible_metadata(age: Option<i32>, delay: Option<i32>, target: Option<u128>, owner_present: bool) -> bool {
    age.is_some_and(|age| age >= PLAYER_DROP_GRACE_TICKS as i32) && delay.is_some_and(|delay| delay <= 0) && target.is_none() && !owner_present
}

pub fn collect_on_route(w: &mut dyn super::World, colonist: super::ColonistId, pos: super::Vec3, own: super::Pos, reserved: &std::collections::HashSet<u64>) {
    if !pos.iter().all(|v| v.is_finite()) { return; }
    for item in w.items(super::camp::block_of(pos), PICKUP_REACH as i32) {
        if reserved.contains(&item.handle) || !item.pos.iter().all(|v| v.is_finite()) || super::part_spoil::is_loose_part(&item.item) { continue; }
        if may_pick_up(pos, item.pos, Origin::Other, w.foreign_claim(super::camp::block_of(item.pos), own), item.count, item.count)
            && w.route_pick_up(colonist, item.handle, own) { break; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(origin: Origin, foreign: bool, count: u32, free: u32) -> bool {
        may_pick_up([0.0; 3], [3.0, 0.0, 0.0], origin, foreign, count, free)
    }

    #[test]
    fn metadata_requires_mature_unrestricted_items() {
        assert!(eligible_metadata(Some(200), Some(0), None, false));
        assert!(!eligible_metadata(Some(199), Some(0), None, false));
        assert!(!eligible_metadata(None, Some(0), None, false));
        assert!(!eligible_metadata(Some(200), None, None, false));
        assert!(!eligible_metadata(Some(200), Some(1), None, false));
        assert!(!eligible_metadata(Some(200), Some(0), Some(1), false));
        assert!(!eligible_metadata(Some(200), Some(0), None, true));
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
