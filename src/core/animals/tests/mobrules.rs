//! `animals_tests::mobrules`.

use crate::core::animals::mobrules::{
    BLOCKABLE, Behaviour, Group, MobRule, PROVOKE_CAP, PROVOKE_TICKS, Provoked, Reason, behaviour, blocks_damage, entity_behaviour, group_of, is_calm, is_refused, resolve, same_kind_ignored,
    spawn_blocked,
};
use std::collections::BTreeMap;

fn rule(beh: Option<Behaviour>, spawns: &[(Group, bool)]) -> MobRule {
    MobRule { behaviour: beh, spawn: spawns.iter().copied().collect::<BTreeMap<_, _>>() }
}

#[test]
fn data_then_override_then_default() {
    let data = rule(Some(Behaviour::Neutral), &[(Group::Natural, false)]);
    assert_eq!(behaviour(None, None), Behaviour::Vanilla);
    assert_eq!(behaviour(Some(&data), None), Behaviour::Neutral);

    let saved = rule(Some(Behaviour::Harmless), &[(Group::Natural, true), (Group::Spawner, false)]);
    assert_eq!(behaviour(Some(&data), Some(&saved)), Behaviour::Harmless);
    assert!(!spawn_blocked(Some(&data), Some(&saved), Reason::Natural));
    assert!(spawn_blocked(Some(&data), Some(&saved), Reason::Spawner));

    let reset = rule(None, &[]);
    assert_eq!(behaviour(Some(&data), Some(&reset)), Behaviour::Neutral);
    assert!(spawn_blocked(Some(&data), Some(&reset), Reason::Natural));
    assert!(!spawn_blocked(Some(&data), Some(&reset), Reason::Spawner));

    let resolved = resolve(Some(&data), Some(&saved));
    assert_eq!(resolved.behaviour, Behaviour::Harmless);
    assert!(resolved.natural);
    assert!(!resolved.spawner);
    assert!(resolved.event);
}

#[test]
fn reason_groups_and_other_never_blocked() {
    let all_off = rule(None, &[(Group::Natural, false), (Group::Spawner, false), (Group::Event, false)]);
    for &(group, reasons) in &BLOCKABLE {
        for &reason in reasons {
            assert_eq!(group_of(reason), Some(group));
            let only_this = rule(None, &[(group, false)]);
            assert!(spawn_blocked(None, Some(&only_this), reason));
            assert!(spawn_blocked(None, Some(&all_off), reason));
        }
    }

    let natural_only = rule(None, &[(Group::Natural, false)]);
    assert!(spawn_blocked(None, Some(&natural_only), Reason::Natural));
    assert!(spawn_blocked(None, Some(&natural_only), Reason::ChunkGeneration));
    assert!(!spawn_blocked(None, Some(&natural_only), Reason::Spawner));
    assert!(!spawn_blocked(None, Some(&natural_only), Reason::Patrol));

    assert_eq!(group_of(Reason::Other), None);
    assert!(!spawn_blocked(None, Some(&all_off), Reason::Other));
    assert!(!spawn_blocked(Some(&all_off), Some(&all_off), Reason::Other));
}

#[test]
fn provoked_add_expiry_cap_and_forget() {
    let mut provoked = Provoked::default();
    provoked.hit(10, 1, 100);
    assert!(provoked.allows(10, 1, 100));
    assert!(provoked.allows(10, 1, 100 + PROVOKE_TICKS - 1));
    assert!(!provoked.allows(10, 1, 100 + PROVOKE_TICKS));
    assert!(!provoked.allows(10, 2, 100));

    provoked.hit(10, 1, 200);
    assert!(provoked.allows(10, 1, 200 + PROVOKE_TICKS - 1));

    for i in 2..=(PROVOKE_CAP as i32 + 1) {
        provoked.hit(10, i, 200 + i as u64 * 10);
    }
    assert_eq!(provoked.0.get(&10).map(Vec::len), Some(PROVOKE_CAP));
    assert!(!provoked.allows(10, 1, 300));
    assert!(provoked.allows(10, 2, 300));
    assert!(provoked.allows(10, 5, 300));

    provoked.hit(10, 10, 350);
    assert!(!provoked.allows(10, 10, 350));

    provoked.hit(20, 5, 350);
    provoked.forget(5);
    assert!(!provoked.allows(10, 5, 350));
    assert!(!provoked.allows(20, 5, 350));

    provoked.forget(10);
    assert!(!provoked.is_provoked(10, 350));
}

#[test]
fn provoked_same_kind_and_expire() {
    assert!(same_kind_ignored("minecraft:zombie", "minecraft:zombie"));
    assert!(!same_kind_ignored("minecraft:zombie", "minecraft:player"));

    let mut provoked = Provoked::default();
    provoked.hit(10, 1, 100);
    provoked.hit(10, 2, 200);
    let changed = provoked.expire(750, |_, attacker| attacker != 2);
    assert_eq!(changed, vec![10]);
    assert!(!provoked.is_provoked(10, 750));
}

#[test]
fn harmless_damage_and_mobs_p0_tags() {
    assert!(blocks_damage(Behaviour::Harmless));
    assert!(!blocks_damage(Behaviour::Neutral));
    assert!(!blocks_damage(Behaviour::Vanilla));

    assert_eq!(entity_behaviour(Behaviour::Harmless, true, true), Behaviour::Harmless);
    assert_eq!(entity_behaviour(Behaviour::Neutral, true, false), Behaviour::Vanilla);
    assert_eq!(entity_behaviour(Behaviour::Vanilla, false, true), Behaviour::Neutral);
    assert_eq!(entity_behaviour(Behaviour::Neutral, false, false), Behaviour::Neutral);

    assert!(is_calm(Behaviour::Harmless, false));
    assert!(is_calm(Behaviour::Harmless, true));
    assert!(is_calm(Behaviour::Neutral, false));
    assert!(!is_calm(Behaviour::Neutral, true));
    assert!(!is_calm(Behaviour::Vanilla, false));
}

#[test]
fn refused_kinds() {
    assert!(is_refused("minecraft:player"));
    assert!(is_refused("foundry_settlements:colonist"));
    assert!(is_refused(crate::core::raids::RAIDERS[0].0));
    assert!(!is_refused("minecraft:zombie"));
    assert!(!is_refused("minecraft:creeper"));
    assert!(!is_refused("minecraft:witch"));
}
