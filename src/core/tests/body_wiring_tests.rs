//! BP1: the body drives colonist health, work and death (the wiring, the damage table and the colony-sim
//! alignment numbers).

use super::*;
use crate::core::armour_data::ArmourEntry;
use crate::core::damage_types::ArmourCategory;
use crate::core::garments::{ArmourRating, Coverage};
use crate::core::body::{self, Body, Damage, Death, HitKind, Kind, Medicine, Rest, Rng, Side, TendCtx, WorkClass, damage_kind};
use crate::core::body_armour::{self, apply_hit};

fn worn(items: &[&str]) -> body_armour::Armour {
    let registry = crate::core::armour_data::ArmourRegistry::shipped();
    items.iter().map(|id| registry.get(id).unwrap()).collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn profile_spread_splits_fractional_damage_and_respects_parent_capacity() {
    let profiles = crate::core::damage_types::Registry::shipped();
    let sources = crate::core::damage_types::SourceRegistry::shipped();
    let kind = sources.classify("minecraft:fall", None, None, &profiles);
    let mut body = Body::new();
    let foot = body.find(Kind::Foot, Side::Left).unwrap();
    let parent = body.parts[foot].parent.unwrap();
    let mut hit = blow("minecraft:fall", None, 6.5);
    hit.part = Some((Kind::Foot, Side::Left));
    let result = body_armour::apply_hit_kind(&mut body, &mut Rng::new(7), &hit, None, 1.0, kind, 0.0);
    assert_eq!(result.blows.len(), 2);
    assert!(near(result.dealt, 6.5));
    assert!(near(result.blows[1].damage / body::DAMAGE_SCALE, 1.3));
    assert_eq!(result.blows[1].part, parent);
    assert_eq!(body.parts[parent].injuries.last().unwrap().kind, Damage::Blunt);
    assert_eq!(body.parts[parent].injuries.last().unwrap().rate, 0.0);

    let mut limited = Body::new();
    let prior = limited.parts[parent].max_hp - 3.6;
    limited.parts[parent].injuries.push(body::Injury::new(Damage::Blunt, prior, 0.0));
    let result = body_armour::apply_hit_kind(&mut limited, &mut Rng::new(7), &hit, None, 1.0, kind, 0.0);
    assert!(near(result.dealt, 6.5));
    assert!(near(result.blows[1].damage, 3.6));

    let mut limited = Body::new();
    let prior = limited.parts[parent].max_hp - 2.9;
    limited.parts[parent].injuries.push(body::Injury::new(Damage::Blunt, prior, 0.0));
    let result = body_armour::apply_hit_kind(&mut limited, &mut Rng::new(7), &hit, None, 1.0, kind, 0.0);
    assert_eq!(result.blows.len(), 1);
    assert!(near(result.dealt, 6.5));
}

#[test]
fn profile_spread_requires_parent_and_one_post_armour_hp() {
    let profiles = crate::core::damage_types::Registry::shipped();
    let sources = crate::core::damage_types::SourceRegistry::shipped();
    let kind = sources.classify("minecraft:fall", None, None, &profiles);
    for (part, amount, missing, count) in [(Kind::Foot, 4.99, false, 1), (Kind::Foot, 5.0, false, 2), (Kind::Torso, 5.0, false, 1), (Kind::Foot, 5.0, true, 1)] {
        let mut body = Body::new();
        let side = if part == Kind::Torso { Side::Center } else { Side::Left };
        let idx = body.find(part, side).unwrap();
        if missing { let parent = body.parts[idx].parent.unwrap(); body.parts[parent].state = body::State::Missing; }
        let mut hit = blow("minecraft:fall", None, amount);
        hit.part = Some((part, side));
        let result = body_armour::apply_hit_kind(&mut body, &mut Rng::new(7), &hit, None, 1.0, kind, 0.0);
        assert_eq!(result.blows.len(), count);
    }
}

#[test]
fn profile_spread_override_is_applied_without_changing_omitted_default() {
    let mut profiles = crate::core::damage_types::Registry::shipped();
    profiles.insert_json("other:cut", r#"{"armour":"sharp","injury":"cut","spread":0.5}"#).unwrap();
    let mut sources = crate::core::damage_types::SourceRegistry::shipped();
    sources.insert_json("other:hit", r#"{"profile":"other:cut"}"#, &profiles).unwrap();
    let mut body = Body::new();
    let mut hit = blow("other:hit", None, 3.0);
    hit.part = Some((Kind::Hand, Side::Left));
    let kind = sources.classify(&hit.source, None, None, &profiles);
    let result = body_armour::apply_hit_kind(&mut body, &mut Rng::new(7), &hit, None, 1.0, kind, 0.0);
    assert!(near(result.blows[1].damage / body::DAMAGE_SCALE, 1.5));
    assert_eq!(profiles.get("foundry_settlements:cut").unwrap().spread, 0.0);
}

#[test]
fn damage_profile_modifiers_reach_wound_and_survive_save() {
    let mut profiles = crate::core::damage_types::Registry::shipped();
    profiles.insert_json("other:cut", r#"{"armour":"sharp","injury":"cut","bleed":2.0,"pain":0.5,"organ_reach":false}"#).unwrap();
    let mut sources = crate::core::damage_types::SourceRegistry::shipped();
    sources.insert_json("other:hit", r#"{"profile":"other:cut"}"#, &profiles).unwrap();
    let mut body = Body::new();
    let mut hit = blow("other:hit", None, 1.0);
    hit.part = Some((Kind::Torso, Side::Center));
    let kind = sources.classify(&hit.source, None, None, &profiles);
    body_armour::apply_hit_kind(&mut body, &mut Rng::new(1), &hit, None, 1.0, kind, 0.0);
    let mut control = Body::new();
    body_armour::apply_hit_kind(&mut control, &mut Rng::new(1), &hit, None, 1.0, HitKind::Wound(Damage::Cut), 0.0);
    assert!(near(body.bleed_rate(), control.bleed_rate() * 2.0));
    assert!(near(body.pain(), control.pain() * 0.5));
    let saved = serde_json::to_string(&body).unwrap();
    assert!(near(serde_json::from_str::<Body>(&saved).unwrap().pain(), body.pain()));
}

#[test]
fn organ_reach_false_prevents_random_internal_targeting() {
    let body = Body::new();
    let mut saw_organ = false;
    for seed in 0..1000 {
        let mut normal = Rng::new(seed);
        let mut blocked = Rng::new(seed);
        let normal_part = body.pick(&mut normal, Damage::Stab);
        let blocked_part = body.pick_with_organ_reach(&mut blocked, Damage::Stab, Some(false));
        saw_organ |= body.parts[normal_part].inside;
        assert!(!body.parts[blocked_part].inside);
    }
    assert!(saw_organ);
}

fn blow(source: &str, weapon: Option<&str>, raw: f32) -> Hit {
    Hit { raw, fin: raw, source: source.into(), weapon: weapon.map(str::to_owned), attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None }
}

#[test]
fn a_profile_free_freeze_stays_diffuse_and_marks_only_new_wounds() {
    for seed in 0..100 {
        let mut cold = Body::new();
        let mut control = cold.clone();
        let mut cold_rng = Rng::new(seed);
        let mut control_rng = cold_rng.clone();
        let hit = blow("minecraft:freeze", None, 1.0);
        let actual = body_armour::apply_hit_kind(&mut cold, &mut cold_rng, &hit, None, 1.0, HitKind::Diffuse, 0.0);
        let expected = apply_hit(&mut control, &mut control_rng, &blow("minecraft:drown", None, 1.0), None);
        assert_eq!(actual, expected);
        assert_eq!(cold_rng, control_rng);
        let mut marked = 0;
        for part in &mut cold.parts {
            for injury in &mut part.injuries {
                assert_eq!(injury.cold_visual, injury.stump_of.is_none());
                injury.cold_visual = false;
                marked += 1;
            }
        }
        assert!(marked > 0);
        assert_eq!(cold, control);
    }
}

#[test]
fn cold_visual_survives_save_and_old_injuries_default_to_unmarked() {
    let mut injury = body::Injury::new(Damage::Blunt, 1.0, 0.0);
    let old = serde_json::to_string(&injury).unwrap();
    assert!(!old.contains("cold_visual"));
    assert!(!serde_json::from_str::<body::Injury>(&old).unwrap().cold_visual);
    injury.cold_visual = true;
    let saved = serde_json::to_string(&injury).unwrap();
    assert_eq!(serde_json::from_str::<body::Injury>(&saved).unwrap(), injury);
}

#[test]
fn hit_maps_damage_type() {
    let k = |s: &str, w: Option<&str>, a: Option<&str>| damage_kind(s, w, a);
    assert_eq!(k("minecraft:mob_attack", Some("minecraft:iron_sword"), None), HitKind::Wound(Damage::Cut));
    assert_eq!(k("minecraft:player_attack", Some("minecraft:diamond_axe"), None), HitKind::Wound(Damage::Cut));
    assert_eq!(k("minecraft:mob_attack", Some("minecraft:iron_pickaxe"), None), HitKind::Wound(Damage::Stab));
    assert_eq!(k("minecraft:mob_attack", Some("minecraft:trident"), None), HitKind::Wound(Damage::Stab));
    assert_eq!(k("minecraft:mob_attack", None, Some("minecraft:zombie")), HitKind::Wound(Damage::Blunt));
    assert_eq!(k("minecraft:mob_attack", Some("minecraft:stick"), None), HitKind::Wound(Damage::Blunt));
    assert_eq!(k("minecraft:arrow", None, None), HitKind::Wound(Damage::Stab));
    assert_eq!(k("minecraft:lava", None, None), HitKind::Wound(Damage::Burn));
    assert_eq!(k("minecraft:on_fire", None, None), HitKind::Wound(Damage::Burn));
    assert_eq!(k("minecraft:fall", None, None), HitKind::Wound(Damage::Blunt));
    assert_eq!(k("minecraft:explosion", None, None), HitKind::Wound(Damage::Bomb));
    assert_eq!(k("minecraft:lightning_bolt", None, None), HitKind::Wound(Damage::Electric));
    assert_eq!(k("minecraft:freeze", None, None), HitKind::Wound(Damage::Frostbite));
    assert_eq!(k("minecraft:mob_attack", None, Some("minecraft:wolf")), HitKind::Wound(Damage::Bite));
    assert_eq!(k("minecraft:mob_attack", None, Some("minecraft:spider")), HitKind::Wound(Damage::Bite));
    assert_eq!(k("minecraft:drown", None, None), HitKind::Diffuse);
    assert_eq!(k("minecraft:starve", None, None), HitKind::Diffuse);
    assert_eq!(k("minecraft:out_of_world", None, None), HitKind::Instant);
    assert_eq!(k("minecraft:generic", None, None), HitKind::Wound(Damage::Blunt));
}

#[test]
fn mapped_hit_keeps_the_precise_part_and_final_damage() {
    let profiles = crate::core::damage_types::Registry::shipped();
    let mut sources = crate::core::damage_types::SourceRegistry::shipped();
    sources.insert_json("other:hit", r#"{"profile":"foundry_settlements:cut"}"#, &profiles).unwrap();
    let mut body = Body::new();
    let torso = body.find(Kind::Torso, Side::Center).unwrap();
    let mut hit = blow("other:hit", None, 6.0);
    hit.fin = 2.0;
    hit.part = Some((Kind::Torso, Side::Center));
    let kind = sources.classify(&hit.source, None, None, &profiles);
    let landed = body_armour::apply_hit_kind(&mut body, &mut Rng::new(1), &hit, None, 1.0, kind, 0.0);
    assert!(near(landed.dealt, 2.0));
    assert!(body.parts[torso].injuries.iter().any(|injury| injury.kind == Damage::Cut));
    assert!(body.parts.iter().enumerate().all(|(i, part)| i == torso || part.injuries.is_empty()));
}

#[test]
fn hit_lowers_health_fraction_and_entity() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    m.hits.insert(id, vec![blow("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0)]);
    camp.tick(&mut m);
    let frac = camp.colonists[0].body.health_fraction();
    assert!(frac < 1.0, "{frac}");
    let (who, set) = *m.set_hp.last().expect("the entity's health was set");
    assert_eq!(who, id);
    assert!(near(set, frac * 20.0), "{set} vs {frac}");
    // The roster reads the body's share, not the entity's.
    camp.social(&m, 1000);
    let (h, max) = camp.colonists[0].health.unwrap();
    assert!(near(h / max, frac));
    // A hit makes a wound the doctor can find.
    assert!(!camp.colonists[0].body.needing_tend().is_empty() || camp.colonists[0].body.parts.iter().any(|p| matches!(p.state, body::State::Missing)));
}

#[test]
fn camp_uses_native_resolved_damage_for_targeted_wounds() {
    for (armour, fin) in [
        (Some(Vec::new()), 2.0),
        (None, 6.0),
        (Some(Vec::new()), 0.0),
    ] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        m.armour = armour;
        let torso = camp.colonists[0].body.find(Kind::Torso, Side::Center).unwrap();
        let mut hit = blow("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0);
        hit.fin = fin;
        hit.part = Some((Kind::Torso, Side::Center));
        camp.apply_hits(0, &mut m, vec![hit], 100);
        let body = &camp.colonists[0].body;
        let damage: f32 = body.parts[torso].injuries.iter().map(|injury| injury.hp).sum();
        assert!(near(damage, fin * body::DAMAGE_SCALE), "{damage} vs {fin}");
        assert!(body.parts.iter().enumerate().all(|(i, part)| i == torso || part.injuries.is_empty()));
    }
}

#[test]
fn hits_scale_vanilla_damage_to_body_points() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    let blow = b.hurt(torso, 6.0 * body::DAMAGE_SCALE, Damage::Cut);
    assert!(near(blow.damage, 18.0));
    assert!(near(b.health_fraction(), 1.0 - 18.0 / 60.0));
}

#[test]
fn missing_arm_no_armour_credit() {
    let mut b = Body::new();
    let arm = b.find(Kind::Arm, Side::Left).unwrap();
    b.hurt(arm, 1000.0, Damage::Cut);
    assert!(b.is_missing(arm));
    let full = worn(&["minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots"]);
    let guarded = |kind, state: &body::State| body_armour::guards(&full, kind, state).next().is_some();
    // Nothing guards a missing part, hands or the neck; organs share their region's piece.
    assert!(!guarded(Kind::Arm, &b.parts[arm].state));
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    assert!(guarded(Kind::Torso, &b.parts[torso].state));
    assert!(!guarded(Kind::Hand, &body::State::Natural) && !guarded(Kind::Neck, &body::State::Natural));
    assert!(guarded(Kind::Brain, &body::State::Natural) && guarded(Kind::Leg, &body::State::Natural) && guarded(Kind::Toe, &body::State::Natural));
}

fn layer(sharp: f32) -> ArmourEntry {
    ArmourEntry { rating: ArmourRating { sharp, blunt: 0.0, heat: 0.0 }, coverage: Coverage::TORSO }
}

fn roll(seed: u64, armour: &body_armour::Armour, penetration: f32) -> (f32, ArmourCategory) {
    body_armour::armour_roll(&mut Rng::new(seed), armour, (Kind::Torso, &body::State::Natural), ArmourCategory::Sharp, 8.0, penetration)
}

#[test]
fn armour_roll_deflects_halves_or_passes_after_penetration() {
    let first = Rng::new(11).f32();
    // The same roll against three ratings: under half deflects, under the rating halves, above passes.
    assert_eq!(roll(11, &vec![layer(first * 2.5)], 0.0), (0.0, ArmourCategory::Sharp));
    assert_eq!(roll(11, &vec![layer(first * 1.5)], 0.0), (4.0, ArmourCategory::Blunt));
    assert_eq!(roll(11, &vec![layer(first * 0.5)], 0.0), (8.0, ArmourCategory::Sharp));
    // Penetration lowers the rating; a rating it removes consumes no roll.
    assert_eq!(roll(11, &vec![layer((first * 2.5).min(1.0))], 1.0), (8.0, ArmourCategory::Sharp));
    let mut rng = Rng::new(11);
    body_armour::armour_roll(&mut rng, &vec![layer(0.2)], (Kind::Torso, &body::State::Natural), ArmourCategory::Sharp, 8.0, 0.5);
    assert_eq!(rng, Rng::new(11));
    // A halved blow is checked as blunt by the layers under it.
    assert_eq!(roll(11, &vec![layer(first * 1.5), layer(2.0)], 0.0), (4.0, ArmourCategory::Blunt));
}

#[test]
fn a_halved_sharp_blow_bruises_and_bypassing_sources_ignore_armour() {
    let first = Rng::new(11).f32();
    let armour = vec![layer(first * 1.5)];
    let mut hit = blow("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0);
    hit.part = Some((Kind::Torso, Side::Center));
    let mut body = Body::new();
    let landed = apply_hit(&mut body, &mut Rng::new(11), &hit, Some(&armour));
    assert!(near(landed.dealt, 3.0));
    assert_eq!(body.parts[landed.blows[0].part].injuries[0].kind, Damage::Blunt);
    hit.source = "minecraft:fall".into();
    let landed = apply_hit(&mut Body::new(), &mut Rng::new(11), &hit, Some(&vec![layer(2.0)]));
    assert!(near(landed.dealt, 6.0), "{}", landed.dealt);
}

#[test]
fn capacity_slows_work() {
    let healthy = Body::new();
    let mut lame = Body::new();
    let leg = lame.find(Kind::Leg, Side::Left).unwrap();
    lame.hurt(leg, 1000.0, Damage::Cut);
    assert!(lame.work_speed_for(WorkClass::Hauling) < healthy.work_speed_for(WorkClass::Hauling));
    assert!(lame.move_speed_factor() < 1.0);
    // Careful work needs hands and eyes: blind hands are slower at it than hauling.
    let mut blind = Body::new();
    for e in blind.all(Kind::Eye) {
        blind.hurt(e, 1000.0, Damage::Cut);
    }
    assert!(blind.work_speed_for(WorkClass::Careful) < healthy.work_speed_for(WorkClass::Careful));
    // Downed: no work at all.
    let mut down = Body::new();
    for _ in 0..8 {
        down.hurt(down.find(Kind::Torso, Side::Center).unwrap(), 5.0, Damage::Blunt);
    }
    down.blood = 0.2;
    assert!(down.capacities().is_downed());
    assert_eq!(down.work_speed_for(WorkClass::General), 0.0);
    assert_eq!(body::work_class(Work::Smith), WorkClass::Careful);
    assert_eq!(body::work_class(Work::Haul), WorkClass::Hauling);
    assert_eq!(body::work_class(Work::Farm), WorkClass::General);
}

#[test]
fn a_hurt_body_slows_the_job_and_the_walk() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let leg = camp.colonists[0].body.find(Kind::Leg, Side::Right).unwrap();
    camp.colonists[0].body.hurt(leg, 1000.0, Damage::Cut);
    camp.body_speeds(&mut m);
    assert!(m.speeds[&id] < 1.0, "{:?}", m.speeds);
}

#[test]
fn death_kills_entity() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    let heart = camp.colonists[0].body.find(Kind::Heart, Side::Center).unwrap();
    camp.colonists[0].body.hurt(heart, 1000.0, Damage::Cut);
    assert_eq!(camp.colonists[0].body.death(), Some(Death::Heart));
    m.hits.insert(id, vec![blow("minecraft:mob_attack", None, 1.0)]);
    camp.tick(&mut m);
    assert_eq!(m.killed.len(), 1, "{:?}", m.killed);
    assert!(m.killed[0].1.contains("died of heart failure"), "{:?}", m.killed);
    // Only once.
    m.hits.insert(id, vec![blow("minecraft:mob_attack", None, 1.0)]);
    camp.tick(&mut m);
    assert_eq!(m.killed.len(), 1);
}

#[test]
fn the_memorial_keeps_what_the_body_died_of_not_the_kill_that_ended_the_entity() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    let heart = camp.colonists[0].body.find(Kind::Heart, Side::Center).unwrap();
    camp.colonists[0].body.hurt(heart, 1000.0, Damage::Cut);
    m.hits.insert(id, vec![blow("minecraft:mob_attack", None, 1.0)]);
    camp.tick(&mut m);
    camp.died(id, "minecraft:generic_kill", [0, 64, 0], m.time);
    let cause = &camp.memorials[0].cause;
    assert_eq!(crate::core::people::cause_line(cause).map(|l| l.to_english()).as_deref(), Some("heart failure"), "{cause}");
    // A save written before this names the kill itself.
    let old = crate::core::people::cause_line("minecraft:generic_kill").map(|l| l.to_english());
    assert_eq!(old.as_deref(), Some("unknown causes"));
    assert!(crate::core::people::cause_line("minecraft:fall").is_none());
}

#[test]
fn an_instant_killer_slays_without_a_wound() {
    let mut b = Body::new();
    let landed = apply_hit(&mut b, &mut Rng::new(1), &blow("minecraft:out_of_world", None, 4.0), None);
    assert_eq!(landed.death, Some(Death::Other));
    assert_eq!(Death::Other.line().to_english(), "unknown causes");
}

#[test]
fn drowning_spreads_without_bleeding() {
    let mut b = Body::new();
    apply_hit(&mut b, &mut Rng::new(5), &blow("minecraft:drown", None, 2.0), None);
    assert!(b.bleed_rate() == 0.0);
    assert!(b.health_fraction() < 1.0);
}

#[test]
fn the_heart_bleeds_five_times_as_much() {
    let mut a = Body::new();
    let mut b = Body::new();
    let heart = a.find(Kind::Heart, Side::Center).unwrap();
    let liver = b.find(Kind::Liver, Side::Center).unwrap();
    a.hurt(heart, 5.0, Damage::Cut);
    b.hurt(liver, 5.0, Damage::Cut);
    assert!(near(a.bleed_rate(), 5.0 * b.bleed_rate()));
    assert!(near(Kind::Heart.bleed_mult(), 5.0));
}

// ---- the colony sim alignment (the table in specs/BP1-wiring.md)

fn heal_one(rest: Rest, tended: Option<f32>) -> f32 {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.hurt(torso, 30.0, Damage::Blunt);
    b.parts[torso].injuries[0].tended = tended;
    b.tick(&mut Rng::new(1), 24.0, rest);
    30.0 - b.parts[torso].injuries.first().map_or(0.0, |i| i.hp)
}

#[test]
fn healing_hospital_tended_34() {
    assert!(near(body::heal_per_day(Rest::Hospital, Some(1.0)), 34.0));
    assert!(near(heal_one(Rest::Hospital, Some(1.0)), 30.0f32.min(34.0)));
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.parts[torso].max_hp = 100.0;
    b.hurt(torso, 60.0, Damage::Blunt);
    b.parts[torso].injuries[0].tended = Some(1.0);
    b.tick(&mut Rng::new(1), 24.0, Rest::Hospital);
    assert!(near(60.0 - b.parts[torso].injuries[0].hp, 34.0));
}

#[test]
fn healing_bed_untended_16() {
    assert!(near(body::heal_per_day(Rest::Bed, None), 16.0));
    assert!(near(body::heal_per_day(Rest::Active, None), 8.0));
    assert!(near(body::heal_per_day(Rest::Ground, None), 12.0));
}

#[test]
fn healing_bed_tended40_23_2() {
    assert!(near(body::heal_per_day(Rest::Bed, Some(0.4)), 23.2));
}

#[test]
fn tend_quality_clamped_to_medicine_max() {
    for (m, max) in [(Medicine::None, 0.7), (Medicine::Herbal, 1.0), (Medicine::Medicine, 1.3), (Medicine::Advanced, 1.5)] {
        assert!(near(m.max_q(), max));
        let mut rng = Rng::new(9);
        for _ in 0..50 {
            let mut b = Body::new();
            let torso = b.find(Kind::Torso, Side::Center).unwrap();
            b.hurt(torso, 5.0, Damage::Cut);
            let q = b.tend(&mut rng, torso, 0, 10, m, TendCtx { bed_bonus: 0.17, ..Default::default() }).unwrap();
            assert!(q <= max + 1e-4 && q >= 0.0, "{m:?} {q}");
        }
    }
    assert!(near(Medicine::None.potency(), 0.3) && near(Medicine::Herbal.potency(), 0.6) && near(Medicine::Advanced.potency(), 1.6));
    // Healing oneself is worse.
    let q = |self_tend| {
        let mut b = Body::new();
        let torso = b.find(Kind::Torso, Side::Center).unwrap();
        b.hurt(torso, 5.0, Damage::Cut);
        b.tend(&mut Rng::new(4), torso, 0, 5, Medicine::Medicine, TendCtx { self_tend, ..Default::default() }).unwrap()
    };
    assert!(q(true) < q(false));
}

#[test]
fn scar_chance_is_zero_under_5hp_and_2pct_at_14() {
    assert_eq!(body::scar_chance(4.9), 0.0);
    assert!(near(body::scar_chance(14.0), 0.02));
    assert!(near(body::scar_chance(40.0), 0.02));
    assert!(body::scar_chance(9.0) > 0.0 && body::scar_chance(9.0) < 0.02);
}

#[test]
fn brain_wounds_always_scar() {
    let mut b = Body::new();
    let brain = b.find(Kind::Brain, Side::Center).unwrap();
    b.hurt(brain, 2.0, Damage::Blunt);
    b.tick(&mut Rng::new(1), 48.0, Rest::Hospital);
    assert!(b.parts[brain].scar > 0.0);
}

#[test]
fn only_successful_healed_cut_scar_rolls_leave_a_visual_mark() {
    let mut scarred = None;
    for seed in 0..10_000 {
        let mut b = Body::new();
        let part = b.find(Kind::Torso, Side::Center).unwrap();
        b.hurt(part, 40.0, Damage::Cut);
        b.tick(&mut Rng::new(seed), 48.0, Rest::Hospital);
        if b.parts[part].scar > 0.0 {
            scarred = Some(b);
            break;
        }
    }
    let scarred = scarred.expect("a successful scar roll among deterministic seeds");
    let torso = scarred.find(Kind::Torso, Side::Center).unwrap();
    assert_eq!(scarred.parts[torso].scar_marks & 1, 1);

    let mut healed = Body::new();
    let torso = healed.find(Kind::Torso, Side::Center).unwrap();
    healed.hurt(torso, 4.0, Damage::Cut);
    healed.tick(&mut Rng::new(1), 48.0, Rest::Hospital);
    assert_eq!(healed.parts[torso].injuries.len(), 0);
    assert_eq!(healed.parts[torso].scar, 0.0);
    assert_eq!(healed.parts[torso].scar_marks, 0);
}

#[test]
fn a_healed_scar_stays_in_its_wounds_slot_through_save_load() {
    use crate::engine::wound_wire::{WireKind, WoundWire, encode_body};
    for (damage, bit, slot) in [(Damage::Cut, 1, 0), (Damage::Burn, 2, 1)] {
        let scarred = (0..10_000)
            .find_map(|seed| {
                let mut b = Body::new();
                let torso = b.find(Kind::Torso, Side::Center).unwrap();
                b.hurt(torso, 20.0, damage);
                b.parts[torso].injuries[0].visual_seed = Some(9);
                b.tick(&mut Rng::new(seed), 2000.0, Rest::Hospital);
                (b.parts[torso].scar_marks == bit && b.parts[torso].injuries.is_empty()).then_some(b)
            })
            .expect("a successful scar roll among deterministic seeds");
        let torso = scarred.find(Kind::Torso, Side::Center).unwrap();
        assert_eq!(scarred.parts[torso].scar_seeds[slot], 9);
        let loaded: Body = serde_json::from_value(serde_json::to_value(&scarred).unwrap()).unwrap();
        let wire = WoundWire::decode(encode_body(&loaded)[0]).unwrap();
        assert_eq!((wire.kind, wire.seed), (WireKind::Scar, 9));
    }
}

#[test]
fn old_scar_saves_keep_the_slots_they_were_drawn_in() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.parts[torso].scar_marks = 3;
    let mut value = serde_json::to_value(&b).unwrap();
    for part in value["parts"].as_array_mut().unwrap() {
        part.as_object_mut().unwrap().remove("scar_seeds");
    }
    let old: Body = serde_json::from_value(value).unwrap();
    assert_eq!(old.parts[torso].scar_seeds, [0, 1]);
}

#[test]
fn removed_part_clears_its_scar_visual_mark() {
    let mut b = Body::new();
    let arm = b.find(Kind::Arm, Side::Left).unwrap();
    b.parts[arm].scar_marks = 3;
    b.force_state(arm, body::State::Missing);
    assert_eq!(b.parts[arm].scar_marks, 0);
}

#[test]
fn old_part_saves_keep_scalar_scars_without_inventing_visual_marks() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.parts[torso].scar = 0.2;
    let mut value = serde_json::to_value(&b).unwrap();
    for part in value["parts"].as_array_mut().unwrap() {
        part.as_object_mut().unwrap().remove("scar_marks");
    }
    let old: Body = serde_json::from_value(value).unwrap();
    assert_eq!(old.parts[torso].scar, 0.2);
    assert_eq!(old.parts[torso].scar_marks, 0);
}

#[test]
fn equal_wounds_get_distinct_legacy_fallbacks_and_keep_them_after_selective_healing() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    b.parts[torso].injuries.push(body::Injury::new(Damage::Cut, 4.0, 0.0));
    b.parts[torso].injuries.push(body::Injury::new(Damage::Cut, 4.0, 0.0));
    let before = crate::engine::wound_wire::encode_body(&b);
    let seeds: Vec<_> = before.iter().map(|raw| crate::engine::wound_wire::WoundWire::decode(*raw).unwrap().seed).collect();
    assert_eq!(seeds, [0, 1]);
    let mut normalized = b.clone();
    normalized.parts[torso].normalize_visual_seeds();
    let loaded: Body = serde_json::from_value(serde_json::to_value(&normalized).unwrap()).unwrap();
    assert_eq!(loaded.parts[torso].injuries.iter().map(|injury| injury.visual_seed.unwrap()).collect::<Vec<_>>(), seeds);
    assert_eq!(crate::engine::wound_wire::encode_body(&loaded), before);

    b.parts[torso].injuries[0].hp = 0.0;
    b.tick(&mut Rng::new(2), 0.0, Rest::Active);
    assert_eq!(b.parts[torso].injuries.len(), 1);
    assert_eq!(b.parts[torso].injuries[0].visual_seed, Some(seeds[1]));
    assert_eq!(crate::engine::wound_wire::WoundWire::decode(crate::engine::wound_wire::encode_body(&b)[0]).unwrap().seed, seeds[1]);
}

#[test]
fn new_equal_wounds_keep_unique_seed_values_through_save_load() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    for _ in 0..crate::core::gore::MAX_WOUNDS {
        b.hurt(torso, 1.0, Damage::Cut);
    }
    let seeds: Vec<_> = b.parts[torso].injuries.iter().map(|injury| injury.visual_seed.unwrap()).collect();
    assert_eq!(seeds, (0..crate::core::gore::MAX_WOUNDS as u8).collect::<Vec<_>>());
    let visible: Vec<_> = crate::engine::wound_wire::encode_body(&b).iter().map(|raw| crate::engine::wound_wire::WoundWire::decode(*raw).unwrap().seed).collect();
    assert_eq!(visible, seeds);
    let loaded: Body = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
    assert_eq!(loaded.parts[torso].injuries.iter().map(|injury| injury.visual_seed.unwrap()).collect::<Vec<_>>(), seeds);
}

#[test]
fn stump_removal_preserves_surviving_injury_seed() {
    let mut b = Body::new();
    let torso = b.find(Kind::Torso, Side::Center).unwrap();
    let mut stump = body::Injury::new(Damage::Cut, 2.0, 0.0);
    stump.stump_of = Some(123);
    b.parts[torso].injuries.push(stump);
    b.parts[torso].injuries.push(body::Injury::new(Damage::Cut, 2.0, 0.0));
    let before = b.parts[torso].visual_seeds();
    b.close_stump(123);
    assert_eq!(b.parts[torso].injuries.len(), 1);
    assert_eq!(b.parts[torso].injuries[0].visual_seed, Some(before[1]));
}

#[test]
fn liver_hp_is_20() {
    assert!(near(Kind::Liver.base_hp(), 20.0));
    assert!(near(Kind::Stomach.base_hp(), 20.0));
    assert!(near(Kind::Spine.base_hp(), 25.0));
}

#[test]
fn old_save_loads() {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let mut json = serde_json::to_value(&camp.colonists[0]).unwrap();
    let obj = json.as_object_mut().unwrap();
    assert!(obj.remove("body").is_some() && obj.remove("body_rng").is_some());
    let old: crate::core::camp::Colonist = serde_json::from_value(json).unwrap();
    assert!(old.body.is_unhurt());
    assert_eq!(old.body.health_fraction(), 1.0);
    // The generator is the placeholder; the camp seeds it from the uuid at the next tick.
    let mut camp = camp;
    camp.colonists[0] = old;
    camp.tick(&mut m);
    assert_ne!(camp.colonists[0].body_rng.0, 0x5eed);
}

#[test]
fn debug_set_part_updates_move_speed_for_peg_healthy_and_bionic_legs() {
    use crate::core::body_debug::Want;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.body_speeds(&mut m);
    let healthy = m.speeds[&id];
    assert!(near(healthy, 1.0));
    camp.debug_set_part(0, &mut m, Kind::Leg, Some(Side::Left), Want::Fitted(crate::core::bionics::Tier::Wooden), 10).unwrap();
    camp.debug_set_part(0, &mut m, Kind::Leg, Some(Side::Right), Want::Missing, 10).unwrap();
    let peg_missing = m.speeds[&id];
    camp.debug_set_part(0, &mut m, Kind::Leg, None, Want::Fitted(crate::core::bionics::Tier::Bionic), 20).unwrap();
    let bionic = m.speeds[&id];
    assert!(peg_missing < healthy && healthy < bionic, "{peg_missing} < {healthy} < {bionic}");
}

#[test]
fn a_hit_wears_only_the_gear_over_the_struck_part() {
    use crate::core::garments::{Garment, GarmentKind, Material, Quality};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    // A rating of 2 always deflects, so the whole blow is absorbed.
    let rating = crate::core::garments::ArmourRating { sharp: 2.0, blunt: 2.0, heat: 2.0 };
    m.armour = Some(vec![ArmourEntry { rating, coverage: Coverage::TORSO }]);
    let id = camp.colonists[0].id;
    for (n, kind) in [GarmentKind::Shirt, GarmentKind::Jacket, GarmentKind::Trousers].into_iter().enumerate() {
        camp.colonists[0].apparel.dress(Garment::new(900 + n as u32, kind, Material::Cloth, Quality::Normal));
    }
    let mut hit = blow("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0);
    hit.part = Some((Kind::Torso, Side::Center));
    camp.apply_hits(0, &mut m, vec![hit], 100);
    for g in camp.colonists[0].apparel.worn() {
        assert_eq!(g.hp < g.max_hp, g.kind == GarmentKind::Jacket, "{:?}", g.kind);
    }
    assert_eq!(m.armour_wear, vec![(id, Kind::Torso, 6.0)]);
}

#[test]
fn wear_follows_absorbed_damage_and_penetration() {
    let kind = HitKind::Wound(Damage::Cut);
    let mut hit = blow("minecraft:mob_attack", None, 6.0);
    hit.part = Some((Kind::Torso, Side::Center));
    let wear = |hit: &Hit, penetration: f32| body_armour::apply_hit_kind(&mut Body::new(), &mut Rng::new(1), hit, None, 1.0, kind, penetration).wear;
    assert_eq!(wear(&hit, 0.0), None);
    let pierced = wear(&hit, 0.5).unwrap();
    assert_eq!((pierced.kind, pierced.damage), (Kind::Torso, 3.0));
    hit.source = "minecraft:fall".into();
    assert_eq!(wear(&hit, 0.5), None);
}

#[test]
fn burn_hits_and_fire_on_a_colonist_wear_its_armour() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    // A rating of 2 always deflects.
    let rating = crate::core::garments::ArmourRating { sharp: 0.0, blunt: 0.0, heat: 2.0 };
    m.armour = Some([Coverage::TORSO, Coverage::LEGS, Coverage::FEET, Coverage::ARMS].map(|coverage| ArmourEntry { rating, coverage }).to_vec());
    let id = camp.colonists[0].id;
    for step in 0..8u64 {
        let hit = Hit { raw: 4.0, fin: 4.0, source: "minecraft:lava".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
        camp.apply_hits(0, &mut m, vec![hit], 100 + step * 20);
    }
    assert!(m.armour_wear.iter().any(|w| w.0 == id), "lava wore nothing");
    m.armour_wear.clear();
    for step in 0..40u64 {
        camp.colonists[0].burning = Some(crate::core::fire::Attached { size: 4.0, next: 0 });
        camp.fire_tick(&mut m, 1000 + step);
    }
    assert!(!m.armour_wear.is_empty(), "standing in flames wore nothing");
}
