//! Unit tests for exposure (TS1-comfort).

use super::*;
use crate::core::body::Body;
use crate::core::garments::{comfort_range, Garment, GarmentKind, Material, Quality};

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

fn caps() -> Capacities {
    Capacities { consciousness: 1.0, sight: 1.0, hearing: 1.0, moving: 1.0, manipulation: 1.0, breathing: 1.0, blood_pumping: 1.0, filtration: 1.0 }
}

const BARE: (f32, f32) = (16.0, 26.0);

#[test]
fn growth_hypo_values() {
    assert_eq!(growth_hypo(10.0), 0.0);
    assert!(close(growth_hypo(15.0), 0.00075));
    assert!(close(growth_hypo(40.0), 30.0 * 0.0000645));
    assert!(close(growth_hypo(100.0), 0.005805));
    // 100 C below the 10 C margin: the wiki's ~10336 ticks per 1.0 at 60 ticks per step.
    let ticks = 1.0 / growth_hypo(100.0) * 60.0;
    assert!((ticks - 10336.0).abs() / 10336.0 < 0.01, "{ticks}");
}

#[test]
fn curve_points() {
    for (x, y) in [(0.0, 0.0), (25.0, 25.0), (50.0, 40.0), (75.0, 50.0), (100.0, 60.0), (4000.0, 1000.0)] {
        assert!(close(curve(x), y), "{x}");
    }
    assert!(close(growth_heat(100.0 + MARGIN), 0.0000645 * 60.0));
    assert_eq!(growth_heat(5.0), 0.0);
    assert!(close(growth_heat(11.0), 0.000375));
}

#[test]
fn recovery_formula() {
    assert!(close(recovery(0.5), 0.0135));
    assert!(close(recovery(0.01), 0.0015));
    assert!(close(recovery(0.9), 0.015));
}

#[test]
fn pass_grows_five_steps() {
    let mut e = Exposure::default();
    e.pass(BARE.0 - 30.0, BARE, 120);
    assert!(close(e.hypo, 5.0 * 20.0 * 0.0000645), "{}", e.hypo);
    // two 60-tick calls add up to one pass; one alone adds nothing.
    let mut e = Exposure::default();
    e.pass(-14.0, BARE, 60);
    assert_eq!(e.hypo, 0.0);
    e.pass(-14.0, BARE, 60);
    assert!(e.hypo > 0.0);
}

#[test]
fn dead_zone_unchanged() {
    // 5 C below the minimum: hypothermia neither grows nor fades (heat, far from its limit, recovers).
    let mut e = Exposure { hypo: 0.3, ..Default::default() };
    e.pass(BARE.0 - 5.0, BARE, 1200);
    assert_eq!(e.hypo, 0.3);
    // 5 C over the maximum: heatstroke is unchanged.
    let mut e = Exposure { heat: 0.2, ..Default::default() };
    e.pass(BARE.1 + 5.0, BARE, 1200);
    assert_eq!(e.heat, 0.2);
}

#[test]
fn recovers_in_comfort() {
    let mut e = Exposure { hypo: 0.5, heat: 0.5, ..Default::default() };
    e.pass(20.0, BARE, 120);
    assert!(close(e.hypo, 0.5 - 5.0 * 0.0135));
    assert!(close(e.heat, 0.5 - 5.0 * 0.0135));
}

#[test]
fn stage_thresholds_and_apply() {
    assert_eq!(stage(0.039), Stage::None);
    assert_eq!(stage(0.041), Stage::Shivering);
    assert_eq!(stage(0.21), Stage::Minor);
    assert_eq!(stage(0.36), Stage::Serious);
    assert_eq!(stage(0.63), Stage::Extreme);

    let mut c = caps();
    let pain = apply(&mut c, &Exposure { hypo: 0.041, ..Default::default() });
    assert!(close(c.consciousness, 0.95) && close(c.manipulation, 0.92) && pain == 0.0);
    let mut c = caps();
    let pain = apply(&mut c, &Exposure { hypo: 0.36, ..Default::default() });
    assert!(close(c.manipulation, 0.5) && close(c.moving, 0.7) && close(pain, 0.15));
    let mut c = caps();
    let pain = apply(&mut c, &Exposure { hypo: 0.63, ..Default::default() });
    assert!(c.consciousness <= 0.10 && c.is_downed() && close(pain, 0.30));
    // heat has no manipulation penalty
    let mut c = caps();
    apply(&mut c, &Exposure { heat: 0.36, ..Default::default() });
    assert!(close(c.manipulation, 1.0) && close(c.moving, 0.7) && close(c.consciousness, 0.8));
    // the worse of the two wins per capacity
    let mut c = caps();
    apply(&mut c, &Exposure { hypo: 0.21, heat: 0.36, ..Default::default() });
    assert!(close(c.consciousness, 0.8) && close(c.manipulation, 0.8) && close(c.moving, 0.7));
}

#[test]
fn healthy_body_stays_unchanged_without_exposure() {
    let mut c = Body::default().capacities();
    let before = c;
    assert_eq!(apply(&mut c, &Exposure::default()), 0.0);
    assert_eq!(c, before);
}

#[test]
fn parka_moves_comfort() {
    let parka = [Garment::new(1, GarmentKind::Parka, Material::Wool, Quality::Normal)];
    let worn = comfort_range(&parka);
    let mut e = Exposure::default();
    e.pass(-20.0, worn, 12_000);
    assert_eq!(e.hypo, 0.0);
    let mut e = Exposure::default();
    e.pass(-20.0, comfort_range(&[]), 120);
    assert!(e.hypo > 0.0);
}

#[test]
fn death_at_one() {
    let mut e = Exposure { hypo: 0.9999, ..Default::default() };
    assert_eq!(e.pass(-60.0, BARE, 120), Event::Died(Cause::Hypothermia));
    let mut e = Exposure { heat: 0.9999, ..Default::default() };
    assert_eq!(e.pass(90.0, BARE, 120), Event::Died(Cause::Heatstroke));
}

#[test]
fn thoughts_table() {
    let e = Exposure::default();
    // 4 C beyond: raw -(1+1) = -2, x2 mood = -4
    assert_eq!(e.feel(BARE.0 - 4.0, BARE), vec![("cold", -2)]);
    // 40 C beyond is capped at raw -10
    assert_eq!(e.feel(BARE.0 - 40.0, BARE), vec![("cold", -10)]);
    let e = Exposure { hypo: 0.1, heat: 0.1, ..Default::default() };
    let got = e.feel(BARE.0 - 40.0, BARE);
    assert!(got.contains(&("cold", -10)) && got.contains(&("freezing", -10)) && got.contains(&("overheated", -10)));
    assert!(Exposure::default().feel(20.0, BARE).is_empty());
}

#[test]
fn sleeping_thoughts_on_waking() {
    let mut e = Exposure::default();
    assert_eq!(e.sleep_watch(true, 10.0, BARE), (0, 0));
    e.sleep_watch(true, -5.0, BARE);
    e.sleep_watch(true, 30.0, BARE);
    // worst cold 21 below -> raw -(1+7) capped -6; worst heat 4 over -> -2
    assert_eq!(e.sleep_watch(false, 20.0, BARE), (-6, -2));
    assert_eq!(e.sleep_watch(false, 20.0, BARE), (0, 0));
}

#[test]
fn offline_cap() {
    let mut e = Exposure::default();
    e.pass(-10.0, BARE, 24_000);
    let mut f = Exposure::default();
    f.pass(-10.0, BARE, 12_000);
    assert_eq!(e.hypo, f.hypo);
    assert!(close(f.hypo, 100.0 * 5.0 * growth_hypo(26.0)));
}

#[test]
fn shelter_beyond_five() {
    let e = Exposure::default();
    assert!(!e.seeks_shelter(12.0, BARE));
    assert!(e.seeks_shelter(10.0, BARE));
    assert!(e.seeks_shelter(32.0, BARE));
}

#[test]
fn the_colonist_sheet_shows_the_comfort_range_before_the_first_temperature_reading() {
    // apparel-quality 105: /foundry info right after dressing showed no insulation/comfort line.
    let mut camp = crate::core::camp::Camp::new(1, "T", [0, 64, 0]);
    let id = camp.recruit(5, "Ada", 0).expect("room for a colonist");
    let c = camp.colonists.iter().find(|c| c.id == id).unwrap();
    assert!(c.exposure.seen.is_none());
    let lines = lines(c);
    assert!(lines.iter().any(|l| l.to_english() == "Comfort 16..26 C"), "{:?}", lines.iter().map(|l| l.to_english()).collect::<Vec<_>>());
}
