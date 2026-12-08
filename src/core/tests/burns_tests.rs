//! Unit tests for burn injuries from fire and lava contact (issue #87).

use super::*;
use crate::core::body::{Body, Damage, Kind, Medicine, Rest, Rng, Side};
use crate::core::camp::Camp;
use crate::core::fire_fighting::BURNS_QUIT;
use crate::core::world_file::{self, Loaded, VERSION, WorldFile};
use crate::core::{BlockView, ColonistId, Counts, Face, Hit, Pos, Reason, Vec3, Work, World};
use std::collections::BTreeMap;

#[test]
fn lava_deals_more_severe_burns_than_campfire_and_biases_feet() {
    let settings = Settings::default();
    let mut lava_total = 0.0f32;
    let mut camp_total = 0.0f32;
    let mut lava_lower_hits = 0u32;
    let mut lava_hits = 0u32;

    for seed in 1..=80u64 {
        let mut b_lava = Body::new();
        let mut rng_l = Rng::new(seed);
        let out_l = apply_colonist_burn(&mut b_lava, &mut rng_l, BurnSource::Lava, 2.0, None, 1.0, settings, false);
        lava_total += out_l.burn_points;
        assert_eq!(out_l.blows.len(), 2, "lava strikes multiple parts");
        for blow in &out_l.blows {
            lava_hits += 1;
            if matches!(b_lava.parts[blow.part].kind, Kind::Foot | Kind::Leg | Kind::Toe) {
                lava_lower_hits += 1;
            }
            assert!(!b_lava.parts[blow.part].inside, "burns strike outer parts only");
        }

        let mut b_camp = Body::new();
        let mut rng_c = Rng::new(seed);
        let out_c = apply_colonist_burn(&mut b_camp, &mut rng_c, BurnSource::Campfire, 2.0, None, 1.0, settings, false);
        camp_total += out_c.burn_points;
        assert_eq!(out_c.blows.len(), 1);
    }

    assert!(lava_total > camp_total * 2.0, "lava ({lava_total}) should be much more severe than campfire ({camp_total})");
    let lower_share = lava_lower_hits as f32 / lava_hits as f32;
    assert!(lower_share > 0.50, "lava burns should bias feet/legs/toes (got {lower_share:.2})");
}

#[test]
fn burn_pain_exceeds_cut_pain_per_hp() {
    let mut b_burn = Body::new();
    let mut b_cut = Body::new();
    let torso_b = b_burn.find(Kind::Torso, Side::Center).unwrap();
    let torso_c = b_cut.find(Kind::Torso, Side::Center).unwrap();
    b_burn.hurt(torso_b, 10.0, Damage::Burn);
    b_cut.hurt(torso_c, 10.0, Damage::Cut);
    assert!(
        b_burn.pain() > b_cut.pain() * 1.4,
        "burn pain ({}) should exceed cut pain ({}) by ~1.5x",
        b_burn.pain(),
        b_cut.pain()
    );
}

#[test]
fn severe_untended_burn_has_higher_scar_chance_than_tended() {
    let untended = burn_scar_chance(12.0, None);
    let tended_mid = burn_scar_chance(12.0, Some(0.5));
    let tended_high = burn_scar_chance(12.0, Some(1.0));
    assert!(untended > tended_mid, "untended ({untended}) > mid tended ({tended_mid})");
    assert!(tended_mid > tended_high, "mid tended ({tended_mid}) > high tended ({tended_high})");
    assert_eq!(burn_scar_chance(4.0, None), 0.0, "light burns do not scar");
    assert!(burn_scar_chance(16.0, None) >= 0.15, "severe untended burns reach 15-20% scar chance");

    // Verify Body::tick uses burn_scar_chance for healed burns.
    let mut untended_scars = 0u32;
    let mut tended_scars = 0u32;
    for seed in 1..=200u64 {
        let mut b1 = Body::new();
        let t = b1.find(Kind::Torso, Side::Center).unwrap();
        b1.hurt(t, 14.0, Damage::Burn);
        let mut rng1 = Rng::new(seed);
        b1.tick(&mut rng1, 240.0, Rest::Hospital);
        if b1.parts[t].scar > 0.0 {
            untended_scars += 1;
        }

        let mut b2 = Body::new();
        b2.hurt(t, 14.0, Damage::Burn);
        b2.parts[t].injuries[0].tended = Some(1.0);
        let mut rng2 = Rng::new(seed);
        b2.tick(&mut rng2, 240.0, Rest::Hospital);
        if b2.parts[t].scar > 0.0 {
            tended_scars += 1;
        }
    }
    assert!(untended_scars > tended_scars * 2, "untended scars ({untended_scars}) should exceed tended scars ({tended_scars})");
}

#[derive(Default)]
struct DummyWorld {
    time: u64,
    pos: Vec3,
}

impl World for DummyWorld {
    fn time(&self) -> u64 { self.time }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> { Some(self.pos) }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, _p: Pos) -> BlockView { BlockView::Air }
    fn container(&self, _p: Pos) -> Option<Counts> { None }
    fn cargo(&self, _c: ColonistId) -> Counts { Counts::default() }
    fn take(&mut self, _c: ColonistId, _f: Pos, _fa: Face, _i: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _c: ColonistId, _t: Pos, _fa: Face, _i: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _c: ColonistId, _p: Pos, _i: &str, _y: Option<f32>, _pr: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _c: ColonistId, _p: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _c: ColonistId, _p: Pos, _i: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _c: ColonistId, _i: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _c: ColonistId, _b: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

#[test]
fn firefighter_burns_accumulate_and_trigger_burns_quit() {
    let mut camp = Camp::new(1, "FireTest", [0, 64, 0]);
    let cid = camp.enlist(0xF1AE, "Ada", 0);
    let idx = camp.index(cid).unwrap();
    camp.colonists[idx].priorities.set(Work::Firefight, 1);
    // Create an active fire incident so fight_tick runs pull_back().
    camp.fires.incidents.push(crate::core::fire::Incident { id: 1, started: 0, ..Default::default() });
    let mut w = DummyWorld { time: 100, pos: [0.5, 64.0, 0.5] };

    // Apply repeated fire hits until accumulated burns cross BURNS_QUIT (20.0).
    for step in 0..5u64 {
        let hit = Hit { raw: 2.0, fin: 2.0, source: "minecraft:in_fire".into(), weapon: None, attacker: None, part: None };
        camp.apply_hits(idx, &mut w, vec![hit], 100 + step * 20);
    }
    let acc = camp.fires.burns.get(&cid.0).copied().unwrap_or(0.0);
    assert!(acc >= BURNS_QUIT, "accumulated burns ({acc}) should reach BURNS_QUIT ({BURNS_QUIT})");

    camp.fight_tick(&mut w, 200);
    assert!(camp.rt.fight.quit.contains(&cid), "firefighter should pull back once burns reach BURNS_QUIT");
}

#[test]
fn player_burn_pain_applies_and_clears_transient_modifiers() {
    let settings = Settings::default();
    let mut pb = PlayerBurns::with_seed(7);
    assert_eq!(pb.modifiers(true), PlayerBurnModifiers::default());

    pb.record_contact(BurnSource::Lava, 4.0, 100, settings);
    pb.record_contact(BurnSource::Campfire, 3.0, 200, settings);
    let mods = pb.modifiers(true);
    assert!(mods.move_speed < 0.0 || mods.break_speed < 0.0, "active burns should apply negative modifiers: {mods:?}");

    // Tend so infection doesn't stall healing, then advance time until all burns heal.
    assert!(pb.self_tend(Medicine::Advanced).is_some());
    for _ in 0..200 {
        pb.tick(20, 1.0);
        // Re-tend if an infection ever took hold.
        let _ = pb.self_tend(Medicine::Advanced);
    }
    pb.scars = [0.0; 4];
    assert!(pb.wounds.is_empty(), "burns should heal over time");
    assert_eq!(pb.modifiers(true), PlayerBurnModifiers::default(), "modifiers clear once healed");
}

#[test]
fn player_burn_rolls_infection_and_tending_reduces_chance() {
    let settings = Settings::default();
    let mut untended_inf = 0u32;
    let mut tended_inf = 0u32;
    for seed in 1..=300u64 {
        let mut p1 = PlayerBurns::with_seed(seed);
        p1.record_contact(BurnSource::InFire, 3.0, 100, settings);
        let mut p2 = p1.clone();
        assert!(p2.self_tend(Medicine::Advanced).is_some());

        for _ in 0..20 {
            if p1.tick(20, 1.0).infection_started {
                untended_inf += 1;
            }
            if p2.tick(20, 1.0).infection_started {
                tended_inf += 1;
            }
        }
    }
    assert!(untended_inf > 40, "untended burns should roll ~30% infection (got {untended_inf}/300)");
    assert!(untended_inf > tended_inf * 3, "tending should strongly cut infection rate ({untended_inf} vs {tended_inf})");
}

#[test]
fn water_cooling_within_window_reduces_fresh_burn_severity() {
    let settings = Settings::default();
    let mut pb = PlayerBurns::with_seed(11);
    pb.record_contact(BurnSource::InFire, 4.0, 100, settings);
    let before = pb.wounds[0].severity;
    let trimmed = pb.cool_with_water();
    assert!(trimmed > 0.0, "fresh burn should cool in water");
    assert!(pb.wounds[0].severity < before * 0.70, "severity should drop by 35%");
    // Cooling twice on the same burn has no extra effect.
    assert_eq!(pb.cool_with_water(), 0.0);

    // After the cooling window expires, water does not cool the burn.
    let mut late = PlayerBurns::with_seed(11);
    late.record_contact(BurnSource::InFire, 4.0, 100, settings);
    late.tick(COOL_WINDOW_TICKS + 1, 0.0);
    assert!(!late.has_coolable_burn());
    assert_eq!(late.cool_with_water(), 0.0);
}

#[test]
fn player_burns_rule_off_spares_player_and_clears_modifiers() {
    let off = Settings { fire_burns: true, player_burns: false, severity_percent: 100 };
    let mut pb = PlayerBurns::with_seed(5);
    assert_eq!(pb.record_contact(BurnSource::Lava, 4.0, 100, off), None);
    assert!(pb.wounds.is_empty());

    // Existing burns also yield zero modifiers when player_burns is toggled off.
    pb.record_contact(BurnSource::Lava, 4.0, 100, Settings::default());
    assert!(pb.modifiers(true).move_speed < 0.0 || pb.modifiers(true).break_speed < 0.0);
    assert_eq!(pb.modifiers(false), PlayerBurnModifiers::default());
}

#[test]
fn player_burns_survive_save_reload() {
    let mut pb = PlayerBurns::with_seed(99);
    pb.record_contact(BurnSource::Lava, 4.0, 500, Settings::default());
    pb.scars[BurnZone::Feet.index()] = 0.05;

    let mut map = BTreeMap::new();
    map.insert("00000000000000000000000000000042".to_owned(), pb.clone());
    let file = WorldFile { version: VERSION, player_burns: map, ..Default::default() };

    let dir = std::env::temp_dir().join(format!("fs_burns_save_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    world_file::write(&dir, &file.encode()).unwrap();
    let loaded = match world_file::read(&dir).unwrap() {
        Loaded::Found(f) => f,
        other => panic!("expected Found, got {other:?}"),
    };
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(loaded.player_burns.get("00000000000000000000000000000042"), Some(&pb));

    // Old world.json without player_burns still loads cleanly.
    let legacy: WorldFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(legacy.player_burns.is_empty());
}
