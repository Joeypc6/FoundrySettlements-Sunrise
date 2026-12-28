//! `animals_tests::corpse`.

use crate::core::thoughts::DAY;
use crate::core::animals::corpse::{
    BONES_MAX, BONES_MIN, CorpseHitKind, DAMAGED_YIELD_MULT, ROT_DETERIORATE_PER_DAY, ROT_STEP, Stack, Stage,
    advance, apply_damage, bones_for, classify_damage, corpse_damage_passes, death_keeps_body, deteriorate, fresh,
    fresh_with, is_corpse_eligible_kind, keeps_corpse, leaves_body, over_cap, parts_yield_factor, rot_of_permille, scale_drops,
    scaled, stage, yield_factor,
};
use crate::core::health::{CreatureBody, HealthData, QUADRUPED};
use crate::core::animals::{CorpseState, Settings};
use crate::core::camp::Camp;
use crate::core::corpses::{DESSICATED_DAYS, FRESH_DAYS, ROTTING_DAYS};

fn at_rot(rot: f32) -> CorpseState {
    CorpseState { rot, ..CorpseState::default() }
}

fn days(d: f32) -> u64 {
    (d * DAY as f32) as u64
}

#[test]
fn stages_follow_the_rot_value_and_end_in_gone() {
    assert_eq!(stage(&at_rot(0.0)), Stage::Fresh);
    assert_eq!(stage(&at_rot(0.99)), Stage::Fresh);
    assert_eq!(stage(&at_rot(1.0)), Stage::Rotting);
    assert_eq!(stage(&at_rot(1.99)), Stage::Rotting);
    assert_eq!(stage(&at_rot(2.0)), Stage::Dessicated);
    assert_eq!(stage(&at_rot(2.99)), Stage::Dessicated);
    assert_eq!(stage(&at_rot(3.0)), Stage::Gone);
    assert_eq!(stage(&at_rot(9.0)), Stage::Gone);
}

#[test]
fn stage_yields_and_bones() {
    assert_eq!(yield_factor(Stage::Fresh), 1.0);
    assert_eq!(yield_factor(Stage::Rotting), 0.5);
    assert_eq!(yield_factor(Stage::Dessicated), 0.0);
    assert_eq!(yield_factor(Stage::Gone), 0.0);
    for roll in 0..50 {
        let bones = bones_for(Stage::Dessicated, roll);
        assert!((BONES_MIN..=BONES_MAX).contains(&bones));
        for other in [Stage::Fresh, Stage::Rotting, Stage::Gone] {
            assert_eq!(bones_for(other, roll), 0);
        }
    }
    assert_eq!((bones_for(Stage::Dessicated, 0), bones_for(Stage::Dessicated, 1)), (1, 2));
}

#[test]
fn rot_runs_on_the_ledger_curve_and_stops_in_the_cold() {
    let mut c = fresh(0, false);
    advance(&mut c, 0.0, 100 * DAY);
    assert_eq!(c.rot, 0.0, "a frozen body does not rot");
    assert_eq!(c.last, 100 * DAY, "but the clock moves on");
    let mut c = fresh(0, false);
    advance(&mut c, 0.5, days(FRESH_DAYS));
    assert!((c.rot - 0.5).abs() < 1e-3, "half rate: half the way after the fresh time: {}", c.rot);
    let mut c = fresh(0, false);
    advance(&mut c, 1.0, days(FRESH_DAYS) / 2);
    assert!((c.rot - 0.5).abs() < 1e-3);
    assert_eq!(c.last, days(FRESH_DAYS) / 2);
}

#[test]
fn a_body_unloaded_for_days_catches_up_across_stages() {
    let mut c = fresh(1000, false);
    advance(&mut c, 1.0, 1000 + days(FRESH_DAYS + ROTTING_DAYS));
    assert!((c.rot - 2.0).abs() < 1e-2, "fresh and rotting spent: {}", c.rot);
    assert_eq!(stage(&c), Stage::Dessicated);
    let mut c = fresh(0, false);
    advance(&mut c, 1.0, days(FRESH_DAYS + ROTTING_DAYS + DESSICATED_DAYS) + 10);
    assert_eq!(stage(&c), Stage::Gone, "all three spans at full rate");
    let mut c = fresh(0, false);
    advance(&mut c, 1.0, days(FRESH_DAYS + ROTTING_DAYS + DESSICATED_DAYS / 2.0));
    assert!((c.rot - 2.5).abs() < 1e-2, "half the dessicated span: {}", c.rot);
}

#[test]
fn catching_up_in_one_step_equals_many_small_passes() {
    let mut one = fresh(0, false);
    advance(&mut one, 0.8, days(9.0));
    let mut many = fresh(0, false);
    let mut now = 0;
    while now < days(9.0) {
        now = (now + ROT_STEP * 50).min(days(9.0));
        advance(&mut many, 0.8, now);
    }
    assert!((one.rot - many.rot).abs() < 1e-3, "{} vs {}", one.rot, many.rot);
}

#[test]
fn a_clock_that_goes_back_never_rots_and_never_rewinds() {
    let mut c = CorpseState { died: 0, rot: 0.4, last: 5000, burnt: false, ..CorpseState::default() };
    advance(&mut c, 1.0, 100);
    assert_eq!((c.rot, c.last), (0.4, 5000));
}

#[test]
fn the_rot_command_number_is_rot_times_a_thousand() {
    assert_eq!(rot_of_permille(0), 0.0);
    assert_eq!(rot_of_permille(1500), 1.5);
    assert_eq!(stage(&at_rot(rot_of_permille(1500))), Stage::Rotting);
    assert_eq!(stage(&at_rot(rot_of_permille(2500))), Stage::Dessicated);
    assert_eq!(rot_of_permille(9999), 3.0);
    assert_eq!(stage(&at_rot(rot_of_permille(3000))), Stage::Gone);
}

#[test]
fn the_cap_picks_the_oldest_loaded_body_only_once_it_is_reached() {
    let mut rules = Settings::default();
    rules.corpse_cap = 3;
    assert_eq!(over_cap(&[], &rules), None);
    assert_eq!(over_cap(&[10, 20], &rules), None, "room for one more");
    assert_eq!(over_cap(&[30, 10, 20], &rules), Some(1), "at the cap the oldest goes");
    assert_eq!(over_cap(&[30, 10, 20, 40], &rules), Some(1), "over it too");
    assert_eq!(over_cap(&[7, 7, 9], &rules), Some(0), "a tie goes to the first");
    rules.corpse_cap = 1;
    assert_eq!(over_cap(&[5], &rules), Some(0));
    rules.corpse_cap = 0;
    assert_eq!(over_cap(&[5, 6], &rules), Some(0), "cap 0 keeps none");
}

#[test]
fn the_default_cap_is_128() {
    let rules = Settings::default();
    let full: Vec<u64> = (0..128).rev().collect();
    assert_eq!(over_cap(&full[..127], &rules), None);
    assert_eq!(over_cap(&full, &rules), Some(127), "the last one listed is the oldest (tick 0)");
}

#[test]
fn stochastic_rounding_keeps_the_mean_and_the_whole_part() {
    assert_eq!(scaled(4, 1.0, 0), 4);
    assert_eq!(scaled(4, 1.0, 999), 4);
    assert_eq!(scaled(5, 0.0, 0), 0);
    assert_eq!(scaled(5, -1.0, 0), 0, "a negative factor gives nothing");
    assert_eq!(scaled(1, 0.5, 499), 1);
    assert_eq!(scaled(1, 0.5, 500), 0);
    let half: u32 = (0..1000).map(|roll| scaled(1, 0.5, roll)).sum();
    assert_eq!(half, 500, "a single item at half yield comes out half the time");
    let three_quarters: u32 = (0..1000).map(|roll| scaled(10, 0.75, roll)).sum();
    assert_eq!(three_quarters, 7500, "ten at 0.75 average 7.5");
    let boosted: u32 = (0..1000).map(|roll| scaled(2, 1.25, roll)).sum();
    assert_eq!(boosted, 2500, "a skilled butcher gets more than the death drops");
}

#[test]
fn scaled_stacks_sum_close_to_the_share_and_equipment_is_never_scaled() {
    let stacks = [
        Stack { count: 3, equipment: false },
        Stack { count: 1, equipment: true },
        Stack { count: 2, equipment: false },
        Stack { count: 1, equipment: true },
    ];
    for seed in 0..200 {
        let out = scale_drops(&stacks, 0.0, seed);
        assert_eq!(out, vec![0, 1, 0, 1], "factor 0 leaves only the gear");
        let rotting = scale_drops(&stacks, 0.5, seed);
        assert_eq!((rotting[1], rotting[3]), (1, 1), "the saddle and the armour are never halved");
        assert!((1..=2).contains(&rotting[0]) && rotting[2] <= 1);
        assert_eq!(scale_drops(&stacks, 1.0, seed), vec![3, 1, 2, 1]);
    }
    let total: u32 = (0..2000).map(|seed| scale_drops(&stacks[..1], 0.5, seed)[0]).sum();
    assert!((2800..=3200).contains(&total), "3 items at 0.5 over 2000 bodies is about 3000: {total}");
}

#[test]
fn a_death_keeps_a_body_except_kill_void_and_lava() {
    for kept in ["minecraft:player_attack", "minecraft:mob_attack", "minecraft:fall", "minecraft:on_fire", "minecraft:arrow", "explosion"] {
        assert!(death_keeps_body(kept), "{kept}");
    }
    let generic_kill = format!("minecraft:{}", "generic_kill");
    for lost in [generic_kill.as_str(), "generic_kill", "minecraft:out_of_world", "minecraft:lava", "lava"] {
        assert!(!death_keeps_body(lost), "{lost}");
    }
}

#[test]
fn a_camp_keeps_a_body_per_the_rules_and_hunting_needs_a_table() {
    let mut camp = Camp::new(1, "A2", [0, 64, 0]);
    camp.rt.animal_rules = Settings::default();
    assert!(keeps_corpse(&camp, false), "a slaughter always leaves a body when corpses are on");
    assert!(!keeps_corpse(&camp, true), "a hunt without a butcher table leaves vanilla drops");
    camp.rt.butcher_tables.push([3, 64, 3]);
    assert!(keeps_corpse(&camp, true));
    camp.rt.animal_rules.corpses = false;
    assert!(!keeps_corpse(&camp, false) && !keeps_corpse(&camp, true), "animal_corpses off");
    camp.rt.animal_rules.corpses = true;
    camp.rt.animal_rules.animals = false;
    assert!(!keeps_corpse(&camp, false), "the master switch off");
    camp.rt.animal_rules.animals = true;
    camp.rt.animal_rules.corpse_cap = 0;
    assert!(!keeps_corpse(&camp, false), "a cap of 0 keeps none");
}

#[test]
fn the_shared_advance_keeps_the_human_record_the_same() {
    use crate::core::corpses::{Corpse, Origin, Stage as RecordStage};
    let mut record = Corpse { id: 1, name: "x".into(), origin: Origin::Colonist, human: true, faction: None, died: 0, pos: [0, 64, 0], rot: 0.0, placed: true, last: 0, apparel: vec![], gear: vec![], gear_key: 0, risen: false, person: None, held_by: None, snapshot: None, look: None, ops: Vec::new(), cut: None, dont_strip: None, exhumed: false };
    record.advance(1.0, days(FRESH_DAYS) + 10);
    assert_eq!(record.stage(), RecordStage::Rotting);
    record.advance(1.0, days(ROTTING_DAYS));
    assert_eq!(record.stage(), RecordStage::Dessicated);
    assert!(!record.gone());
    record.advance(1.0, days(DESSICATED_DAYS));
    assert!(record.gone());
}

#[test]
fn every_mob_kind_except_player_and_colonist_is_corpse_eligible() {
    for eligible in [
        "minecraft:polar_bear",
        "foundry_settlements:grizzly_bear",
        "foundry_settlements:barbarian",
        "minecraft:zombie",
        "minecraft:skeleton",
        "minecraft:stray",
        "minecraft:phantom",
        "minecraft:villager",
        "minecraft:warden",
    ] {
        assert!(is_corpse_eligible_kind(eligible), "{eligible}");
    }
    assert!(!is_corpse_eligible_kind("minecraft:player"));
    assert!(!is_corpse_eligible_kind("foundry_settlements:colonist"));
}

#[test]
fn a_boss_leaves_no_body() {
    for boss in ["minecraft:ender_dragon", "minecraft:wither", "minecraft:warden"] {
        assert!(!leaves_body(boss, false), "{boss}");
        assert!(is_corpse_eligible_kind(boss), "a saved {boss} body stays one");
    }
    for other in ["minecraft:cow", "minecraft:zombie", "minecraft:elder_guardian", "minecraft:ravager"] {
        assert!(leaves_body(other, false), "{other}");
    }
    assert!(!leaves_body("minecraft:player", false));
}

#[test]
fn a_risen_colonist_leaves_no_mob_body_beside_their_own() {
    for kind in ["minecraft:zombie", "minecraft:husk", "minecraft:drowned"] {
        assert!(!leaves_body(kind, true), "{kind}");
        assert!(leaves_body(kind, false), "a wild {kind} still does");
    }
}

#[test]
fn fire_lava_void_and_kill_damage_pass_through_to_corpses() {
    let generic_kill = format!("minecraft:{}", "generic_kill");
    for passes in ["minecraft:on_fire", "minecraft:in_fire", "minecraft:lava", "minecraft:out_of_world", generic_kill.as_str()] {
        assert!(corpse_damage_passes(passes), "{passes}");
    }
    for blocked in ["minecraft:player_attack", "minecraft:mob_attack", "minecraft:arrow", "minecraft:fall"] {
        assert!(!corpse_damage_passes(blocked), "{blocked}");
    }
}

fn cow_body() -> CreatureBody {
    let text = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_health/body/quadruped.json"),
    )
    .expect("quadruped");
    let (data, problems) = HealthData::load([("foundry_settlements", "body/quadruped", text.as_str())]);
    assert!(problems.is_empty(), "{problems:?}");
    CreatureBody::from_plan(QUADRUPED, data.plan(QUADRUPED).expect("plan"), 1.5)
}

#[test]
fn corpse_damage_is_scaled_capped_at_remaining_hp_and_destroys_at_zero() {
    let mut c = fresh_with(0, false, 50.0, false, 0.0);
    c.damage_factor = 0.5;
    let first = apply_damage(&mut c, None, 40.0, "minecraft:player_attack", 1);
    assert!((first.applied - 20.0).abs() < 1e-4);
    assert!((c.hp - 30.0).abs() < 1e-4);
    assert!(!first.destroyed);

    let kill = apply_damage(&mut c, None, 200.0, "minecraft:arrow", 2);
    assert!((kill.applied - 30.0).abs() < 1e-4, "capped at remaining HP: {}", kill.applied);
    assert_eq!(c.hp, 0.0);
    assert!(kill.destroyed);
}

#[test]
fn corpse_hits_remove_body_parts_separately_from_rot() {
    let mut body = cow_body();
    let mut c = fresh_with(0, false, 150.0, false, 0.0);
    c.rot = 0.4;
    for i in 0..8 {
        let _ = apply_damage(&mut c, Some(&mut body), 15.0, "minecraft:player_attack", 10 + i);
    }
    assert!(c.missing_parts > 0.0, "hits should destroy body parts on the corpse");
    assert_eq!(c.rot, 0.4, "missing body parts are tracked separately from rot");
}

#[test]
fn missing_parts_reduce_butcher_yield_with_damaged_threshold() {
    assert!((parts_yield_factor(0.0) - 1.0).abs() < 1e-5);
    assert!((parts_yield_factor(0.10) - 0.90).abs() < 1e-5);
    assert!((parts_yield_factor(0.19) - 0.81).abs() < 1e-5);
    assert!((parts_yield_factor(0.20) - 0.80 * DAMAGED_YIELD_MULT).abs() < 1e-5);
    assert!((parts_yield_factor(0.50) - 0.50 * DAMAGED_YIELD_MULT).abs() < 1e-5);
    assert_eq!(parts_yield_factor(1.0), 0.0);
}

#[test]
fn deterioration_rates_depend_on_stage_shelter_and_temperature() {
    let mut indoors = fresh_with(0, false, 50.0, false, 0.0);
    indoors.rot = 1.5;
    assert!(!deteriorate(&mut indoors, DAY, true, 20.0, 1));
    assert_eq!(indoors.hp, 50.0, "sheltered corpse does not deteriorate");

    let mut frozen = fresh_with(0, false, 50.0, false, 0.0);
    frozen.rot = 1.5;
    assert!(!deteriorate(&mut frozen, DAY, false, -5.0, 1));
    assert_eq!(frozen.hp, 50.0, "frozen corpse does not deteriorate");

    let mut cold = fresh_with(0, false, 50.0, false, 0.0);
    cold.rot = 1.5;
    assert!(!deteriorate(&mut cold, DAY, false, 5.0, 1));
    assert!((cold.hp - (50.0 - ROT_DETERIORATE_PER_DAY * 0.5)).abs() < 1e-4, "cold slows deterioration");

    let mut outdoors = fresh_with(0, false, 50.0, false, 0.0);
    outdoors.rot = 1.5;
    assert!(!deteriorate(&mut outdoors, DAY, false, 20.0, 1));
    assert!((outdoors.hp - (50.0 - ROT_DETERIORATE_PER_DAY)).abs() < 1e-4, "rotting loses 2 HP/day");

    let mut lost = 0;
    for seed in 0..1000u64 {
        let mut skel = fresh_with(0, false, 10.0, false, 0.0);
        skel.rot = 2.5;
        let _ = deteriorate(&mut skel, DAY, false, 20.0, seed);
        if skel.hp < 10.0 {
            lost += 1;
        }
    }
    assert!((640..=760).contains(&lost), "desiccated ~70% chance/day to lose 1 HP: {lost}/1000");
}

#[test]
fn fire_destroys_flammable_corpse_but_not_mechanical_while_explosions_damage_both() {
    assert_eq!(classify_damage("minecraft:on_fire"), CorpseHitKind::Fire);
    assert_eq!(classify_damage("minecraft:explosion"), CorpseHitKind::Explosion);

    let mut flesh = fresh_with(0, false, 20.0, false, 0.0);
    let r1 = apply_damage(&mut flesh, None, 25.0, "minecraft:on_fire", 1);
    assert!(r1.destroyed && flesh.hp == 0.0);

    let mut golem = fresh_with(0, false, 100.0, true, 0.0);
    let fire = apply_damage(&mut golem, None, 50.0, "minecraft:in_fire", 2);
    assert_eq!(fire.applied, 0.0);
    assert!(!fire.destroyed);
    assert_eq!(golem.hp, 100.0, "mechanical corpse is immune to fire");

    let blast = apply_damage(&mut golem, None, 60.0, "minecraft:explosion", 3);
    assert!((blast.applied - 30.0).abs() < 1e-4, "mechanical corpse takes scaled explosion damage");
    assert!((golem.hp - 70.0).abs() < 1e-4);
}

#[test]
fn destroyed_corpse_drops_only_surviving_gear() {
    let stacks = [
        Stack { count: 4, equipment: false },
        Stack { count: 1, equipment: true },
        Stack { count: 2, equipment: false },
        Stack { count: 1, equipment: true },
    ];
    assert_eq!(scale_drops(&stacks, 0.0, 99), vec![0, 1, 0, 1]);
}

#[test]
fn the_body_of_a_frenzied_animal_rots_faster_and_old_bodies_do_not() {
    let mut calm = fresh(0, false);
    let mut frenzied = fresh(0, false);
    frenzied.frenzied = true;
    for c in [&mut calm, &mut frenzied] {
        advance(c, 1.0, days(FRESH_DAYS * 0.3));
    }
    assert!((frenzied.rot - 2.0 * calm.rot).abs() < 1e-3, "{} {}", frenzied.rot, calm.rot);
    for c in [&mut calm, &mut frenzied] {
        advance(c, 1.0, days(FRESH_DAYS * 0.6));
    }
    assert_eq!((stage(&calm), stage(&frenzied)), (Stage::Fresh, Stage::Rotting));
    let mut frozen = fresh(0, false);
    frozen.frenzied = true;
    advance(&mut frozen, 0.0, 100 * DAY);
    assert_eq!(frozen.rot, 0.0, "cold stops it too");
    let mut old = serde_json::to_value(frenzied).unwrap();
    assert!(old.as_object_mut().unwrap().remove("frenzied").is_some());
    let old: CorpseState = serde_json::from_value(old).unwrap();
    assert!(!old.frenzied);
}
