//! `animals_tests::trained` (H6).

use crate::core::animals::allegiance::{Relations, Side};
use crate::core::animals::trained::{
    self, ATTACK_COOLDOWN, COMBAT_LEASH_RANGE, CombatMemory, CombatStep, GUARD_RANGE, HAUL_DROP_REACH, HAUL_PICKUP_REACH, HAUL_TIMEOUT, HaulPhase,
    HaulStep, RELEASE_RANGE, RESCUE_REACH, RESCUE_TIMEOUT, RETALIATION_WINDOW, RescuePhase, RescueStep, TargetCandidate,
};
use crate::core::animals::{AnimalData, CorpseState, Order, Owner, Trainable, train};

fn trained_data(owner: Owner, trainables: &[Trainable]) -> AnimalData {
    let mut data = AnimalData { owner: Some(owner), ..Default::default() };
    for &t in trainables {
        data.training[t.index()] = train::steps(t);
    }
    data
}

#[test]
fn capability_gates_follow_spec_5_8() {
    let col = Owner::Colony(1);
    let player = Owner::Player(42);

    let untamed = AnimalData::default();
    assert!(!trained::can_guard(&untamed, true));
    assert!(!trained::can_release(&untamed));
    assert!(!trained::can_rescue(&untamed));
    assert!(!trained::can_haul(&untamed));

    let basic_col = trained_data(col, &[]);
    assert!(!trained::can_guard(&basic_col, false));
    assert!(trained::can_guard(&basic_col, true));

    let obed = trained_data(col, &[Trainable::Obedience]);
    assert!(trained::can_guard(&obed, false));
    assert!(!trained::can_release(&obed));
    assert!(!trained::can_rescue(&obed));
    assert!(!trained::can_haul(&obed));

    // Release, Rescue and Haul all require Obedience to still be learnt.
    let no_obed = trained_data(col, &[Trainable::Release, Trainable::Rescue, Trainable::Haul]);
    assert!(!trained::can_release(&no_obed));
    assert!(!trained::can_rescue(&no_obed));
    assert!(!trained::can_haul(&no_obed));

    // Player-owned animals can Guard and Release, while Rescue and Haul require a colony.
    let player_full = trained_data(player, &[Trainable::Obedience, Trainable::Release, Trainable::Rescue, Trainable::Haul]);
    assert!(trained::can_guard(&player_full, false));
    assert!(trained::can_release(&player_full));
    assert!(!trained::can_rescue(&player_full));
    assert!(!trained::can_haul(&player_full));

    let mut col_full = trained_data(col, &[Trainable::Obedience, Trainable::Release, Trainable::Rescue, Trainable::Haul]);
    assert!(trained::can_rescue(&col_full));
    assert!(trained::can_haul(&col_full));

    // Corpses never act.
    col_full.corpse = Some(CorpseState::default());
    assert!(!trained::can_guard(&col_full, true));
    assert!(!trained::can_release(&col_full));
    assert!(!trained::can_rescue(&col_full));
    assert!(!trained::can_haul(&col_full));
}

#[test]
fn follow_order_arbitration_pauses_when_busy() {
    assert!(trained::should_apply_order(Order::Follow, false));
    assert!(trained::should_apply_order(Order::Stay, false));
    assert!(!trained::should_apply_order(Order::Free, false));
    assert!(!trained::should_apply_order(Order::Follow, true));
    assert!(!trained::should_apply_order(Order::Stay, true));
    assert!(!trained::should_apply_order(Order::Free, true));
}

#[test]
fn combat_memory_retaliation_and_melee_window() {
    let mut mem = CombatMemory::default();
    assert!(trained::is_melee_damage(5, 5, "minecraft:player_attack"));
    assert!(trained::is_melee_damage(5, 5, "minecraft:mob_attack"));
    assert!(!trained::is_melee_damage(5, 9, "minecraft:arrow"));
    assert!(!trained::is_melee_damage(5, 5, "minecraft:thorns"));
    assert!(!trained::is_melee_damage(5, 5, "minecraft:explosion"));

    mem.record_hit(10, 20, true, 1000);
    assert_eq!(mem.recent_attacker(10, 1000 + RETALIATION_WINDOW), Some(20));
    assert_eq!(mem.recent_melee_target(20, 1000 + RETALIATION_WINDOW), Some(10));
    assert_eq!(mem.recent_attacker(10, 1000 + RETALIATION_WINDOW + 1), None);
    assert_eq!(mem.recent_melee_target(20, 1000 + RETALIATION_WINDOW + 1), None);

    // Non-melee hit records attacker for Guard retaliation, but not as a Release melee target.
    mem.record_hit(30, 40, false, 2000);
    assert_eq!(mem.recent_attacker(30, 2050), Some(40));
    assert_eq!(mem.recent_melee_target(40, 2050), None);

    mem.forget(40);
    assert_eq!(mem.recent_attacker(30, 2050), None);
}

#[test]
fn combat_target_priority_release_over_retaliation_over_guard() {
    let cand = |id: u32, dist: f64, hostile: bool, ally: bool, down: bool| TargetCandidate {
        entity_id: id,
        dist_sq_from_anchor: dist * dist,
        is_hostile: hostile,
        is_ally: ally,
        downed_or_corpse: down,
    };

    let release = Some(cand(101, 20.0, false, false, false));
    let ret = [cand(102, 5.0, false, false, false)];
    let near = [cand(103, 4.0, true, false, false)];

    // 1. Release target wins even if farther than Guard targets (up to RELEASE_RANGE).
    assert_eq!(trained::pick_combat_target(1, release, &ret, &near), Some(101));

    // 2. Out-of-range or allied/downed Release target is ignored; retaliation wins over proximity.
    let too_far = Some(cand(101, RELEASE_RANGE + 1.0, false, false, false));
    assert_eq!(trained::pick_combat_target(1, too_far, &ret, &near), Some(102));

    let allied_rel = Some(cand(101, 3.0, false, true, false));
    assert_eq!(trained::pick_combat_target(1, allied_rel, &ret, &near), Some(102));

    // 3. Guard proximity picks nearest hostile within GUARD_RANGE and skips allies, self, downed, and out-of-range.
    let mixed = [
        cand(1, 1.0, true, false, false),
        cand(201, 2.0, true, true, false),
        cand(202, 2.5, true, false, true),
        cand(203, GUARD_RANGE + 0.5, true, false, false),
        cand(204, 12.0, true, false, false),
        cand(205, 8.0, true, false, false),
    ];
    assert_eq!(trained::pick_combat_target(1, None, &[], &mixed), Some(205));

    // Ally check protects same owner and same colony colonists.
    let rels = Relations::default();
    assert!(trained::is_ally(&rels, Owner::Colony(1), Side::Colony(1), false, true));
    assert!(trained::is_ally(&rels, Owner::Colony(1), Side::Colony(1), true, false));
    assert!(!trained::is_ally(&rels, Owner::Colony(1), Side::Monster, false, false));
}

#[test]
fn combat_step_cooldown_and_leash() {
    assert_eq!(trained::combat_step(100, 0, 16.0, false, false), CombatStep::Chase);
    assert_eq!(trained::combat_step(100, 90, 4.0, true, false), CombatStep::Chase);
    assert_eq!(trained::combat_step(100, 100 - ATTACK_COOLDOWN, 4.0, true, false), CombatStep::Strike);
    assert_eq!(trained::combat_step(100, 0, (COMBAT_LEASH_RANGE + 1.0).powi(2), false, false), CombatStep::End);
    assert_eq!(trained::combat_step(100, 0, 4.0, true, true), CombatStep::End);
}

#[test]
fn rescue_bed_selection_and_state_machine() {
    let hospital = [[10, 64, 10], [20, 64, 20]];
    let all = [[2, 64, 2], [10, 64, 10], [20, 64, 20], [5, 64, 5]];
    let own = Some([5, 64, 5]);

    // Prefers free hospital bed over own bed and general beds.
    assert_eq!(trained::pick_colonist_bed([0.0, 64.0, 0.0], own, &hospital, &all, &[]), Some([10, 64, 10]));
    // Falls back to own bed when hospital beds are occupied.
    assert_eq!(trained::pick_colonist_bed([0.0, 64.0, 0.0], own, &hospital, &all, &hospital), Some([5, 64, 5]));
    // Falls back to nearest free general bed when own bed is occupied.
    let occ = [[10, 64, 10], [20, 64, 20], [5, 64, 5]];
    assert_eq!(trained::pick_colonist_bed([0.0, 64.0, 0.0], own, &hospital, &all, &occ), Some([2, 64, 2]));

    // Animal bed picks nearest free.
    assert_eq!(trained::pick_animal_bed([0.0, 64.0, 0.0], &[[8, 64, 0], [3, 64, 0]], &[[3, 64, 0]]), Some([8, 64, 0]));

    // Rescue phase transitions & timeout abort.
    assert_eq!(trained::rescue_step(RescuePhase::Approaching, 100, 50, (RESCUE_REACH + 1.0).powi(2), true), RescueStep::MoveToPatient);
    assert_eq!(trained::rescue_step(RescuePhase::Approaching, 100, 50, (RESCUE_REACH - 0.5).powi(2), true), RescueStep::PickUp);
    assert_eq!(trained::rescue_step(RescuePhase::Carrying, 100, 50, (RESCUE_REACH + 1.0).powi(2), true), RescueStep::CarryToBed);
    assert_eq!(trained::rescue_step(RescuePhase::Carrying, 100, 50, (RESCUE_REACH - 0.5).powi(2), true), RescueStep::LayDown);
    assert_eq!(trained::rescue_step(RescuePhase::Carrying, 50 + RESCUE_TIMEOUT + 1, 50, 1.0, true), RescueStep::Abort);
    assert_eq!(trained::rescue_step(RescuePhase::Carrying, 100, 50, 1.0, false), RescueStep::Abort);
}

#[test]
fn haul_stockpile_selection_and_state_machine() {
    assert_eq!(trained::pick_stockpile([0.0, 64.0, 0.0], &[[12, 64, 0], [4, 64, 0], [9, 64, 0]]), Some([4, 64, 0]));
    assert_eq!(trained::pick_stockpile([0.0, 64.0, 0.0], &[]), None);

    assert_eq!(trained::haul_step(HaulPhase::Seeking, 100, 50, (HAUL_PICKUP_REACH + 1.0).powi(2), true), HaulStep::MoveToItem);
    assert_eq!(trained::haul_step(HaulPhase::Seeking, 100, 50, (HAUL_PICKUP_REACH - 0.2).powi(2), true), HaulStep::PickUp);
    assert_eq!(trained::haul_step(HaulPhase::Delivering, 100, 50, (HAUL_DROP_REACH + 1.0).powi(2), true), HaulStep::MoveToStockpile);
    assert_eq!(trained::haul_step(HaulPhase::Delivering, 100, 50, (HAUL_DROP_REACH - 0.2).powi(2), true), HaulStep::Deposit);
    assert_eq!(trained::haul_step(HaulPhase::Delivering, 50 + HAUL_TIMEOUT + 1, 50, 1.0, true), HaulStep::Abort);
    assert_eq!(trained::haul_step(HaulPhase::Seeking, 100, 50, 1.0, false), HaulStep::Abort);
}
