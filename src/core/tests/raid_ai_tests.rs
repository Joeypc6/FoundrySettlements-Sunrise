//! B-downed: raider morale and flight, kidnapper rules (pure parts).

use crate::core::raid_ai::*;

fn group(n: usize, flee_at: f32) -> RaidGroup {
    RaidGroup { id: 1, faction: 1, members: (0..n as u64).collect(), start_len: n, flee_at, flee_after: 12_000, started: 100, fleeing: false, kidnappers: vec![], loot: vec![] }
}

#[test]
fn flee_threshold_in_range() {
    let mut ai = RaidAi::default();
    for seed in 0..500u64 {
        let g = ai.register(seed as u32, 1, (0..10).collect(), 0, seed).clone();
        assert!((FLEE_AT_MIN..=FLEE_AT_MAX).contains(&g.flee_at), "{}", g.flee_at);
        assert!((FLEE_AFTER_MIN..=FLEE_AFTER_MAX).contains(&g.flee_after), "{}", g.flee_after);
    }
    // Not all the same.
    let first = ai.groups[0].flee_at;
    assert!(ai.groups.iter().any(|g| g.flee_at != first));
}

#[test]
fn flee_on_losses() {
    let g = group(10, 0.5);
    assert!(!flee_now(&g, 2, 2, 200), "4 of 10 lost");
    assert!(flee_now(&g, 3, 2, 200), "5 of 10 lost: downed and dead both count");
    assert!(flee_now(&g, 0, 5, 200));
    // A second group's losses do not count: each group updates on its own members.
    let mut ai = RaidAi { groups: vec![group(10, 0.5), RaidGroup { id: 2, ..group(10, 0.5) }], ..Default::default() };
    ai.groups[0].members.truncate(5);
    ai.groups[1].members.truncate(9);
    ai.update(200, |_| false);
    assert!(ai.groups[0].fleeing);
    assert!(!ai.groups[1].fleeing);
}

#[test]
fn flee_on_timer() {
    let g = group(10, 0.7);
    assert!(!flee_now(&g, 0, 0, 100 + 11_999));
    assert!(flee_now(&g, 0, 0, 100 + 12_000));
}

#[test]
fn fleeing_picks_up_own_downed_within_12() {
    let me = [0.0, 64.0, 0.0];
    let downed = [(5u64, [20.0, 64.0, 0.0]), (6, [10.0, 64.0, 0.0]), (7, [3.0, 64.0, 0.0])];
    assert_eq!(downed_ally_to_carry(me, &downed), Some(7));
    assert_eq!(downed_ally_to_carry(me, &downed[..2]), Some(6));
    assert_eq!(downed_ally_to_carry(me, &downed[..1]), None);
}

#[test]
fn loots_up_to_two_stacks() {
    assert_eq!(loot_stacks(10.0, 5), 2);
    assert_eq!(loot_stacks(10.0, 1), 1);
    assert_eq!(loot_stacks(25.0, 5), 0);
}

#[test]
fn despawns_at_edge() {
    assert!(leaves_map(2.9, 50.0));
    assert!(!leaves_map(10.0, 50.0));
    assert!(leaves_map(10.0, 160.0));
}

#[test]
fn kidnap_needs_no_defender_within_6() {
    assert!(kidnap_clear(&[6.5, 20.0]));
    assert!(!kidnap_clear(&[5.9]));
    assert!(kidnap_clear(&[]));
    assert!(kidnap_reached(2.0));
    assert!(!kidnap_reached(2.5));
}

#[test]
fn group_dropped_when_empty() {
    let mut ai = RaidAi::default();
    ai.register(1, 1, vec![1, 2], 0, 9);
    ai.register(2, 1, vec![3], 0, 9);
    ai.prune(|h| h != 3);
    assert_eq!(ai.groups.len(), 1);
    assert_eq!(ai.groups[0].id, 1);
}

#[test]
fn save_round_trip() {
    let mut ai = RaidAi::default();
    ai.register(1, 2, (0..12).collect(), 500, 42);
    let json = serde_json::to_string(&ai).unwrap();
    let back: RaidAi = serde_json::from_str(&json).unwrap();
    assert_eq!(ai, back);
    // Handles are runtime: a save without members still loads.
    let g: RaidGroup = serde_json::from_str(r#"{"id":1,"faction":1,"start_len":3,"flee_at":0.5,"flee_after":11000,"started":0}"#).unwrap();
    assert!(g.members.is_empty() && !g.fleeing);
}
