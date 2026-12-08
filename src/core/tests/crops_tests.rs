//! FOOD2 unit tests: retuned vanilla crop growth (temperature, light, fertility, growth_percent)
//! and harvest yield scaling (`crop_yield_percent`).

use crate::core::crops::{
    self, CROP_DEFS, FERTILITY_DRY, FERTILITY_ENRICHED, FERTILITY_HYDRATED, RANDOM_TICKS_PER_DAY,
    allow_growth_step, farmland_fertility, fertility_factor, growth_chance, growth_rate, roll_seeds,
    roll_yield, temp_factor,
};
use crate::core::rules::Rules;

#[test]
fn crop_growth_stops_below_min_temp_and_scales_with_fertility_and_light() {
    let wheat = crops::def("minecraft:wheat").expect("wheat def");
    let beetroot = crops::def("minecraft:beetroots").expect("beetroot def");
    let potato = crops::def("minecraft:potatoes").expect("potato def");

    // Below min_temp_c or above max_temp_c -> 0.0 growth.
    assert_eq!(temp_factor(wheat, wheat.min_temp_c), 0.0);
    assert_eq!(temp_factor(wheat, wheat.min_temp_c - 5.0), 0.0);
    assert_eq!(temp_factor(wheat, wheat.max_temp_c), 0.0);
    assert_eq!(growth_rate(wheat, -5.0, 15, FERTILITY_HYDRATED, 100), 0.0);
    assert!(!allow_growth_step(wheat, -5.0, 15, FERTILITY_HYDRATED, 100, 0.0));

    // Beetroot and potato tolerate cold better than wheat.
    assert!(temp_factor(beetroot, 0.0) > 0.0, "beetroot grows at 0 C");
    assert!(temp_factor(potato, 0.0) > 0.0, "potato grows at 0 C");
    assert_eq!(temp_factor(wheat, 0.0), 0.0, "wheat halts at 0 C");

    // Optimal band gives 1.0 temperature factor.
    assert_eq!(temp_factor(wheat, 20.0), 1.0);

    // Light below min_light halts growth completely.
    assert_eq!(growth_rate(wheat, 20.0, wheat.min_light - 1, FERTILITY_HYDRATED, 100), 0.0);
    assert!(growth_rate(wheat, 20.0, wheat.min_light, FERTILITY_HYDRATED, 100) > 0.0);

    // Dry farmland grows slower than hydrated; enriched grows faster; low-sensitivity crops (beetroot/potato)
    // lose less speed on dry soil than higher-sensitivity crops (wheat).
    assert_eq!(farmland_fertility(0), FERTILITY_DRY);
    assert_eq!(farmland_fertility(7), FERTILITY_HYDRATED);
    let dry_wheat = fertility_factor(wheat, FERTILITY_DRY);
    let hyd_wheat = fertility_factor(wheat, FERTILITY_HYDRATED);
    let enr_wheat = fertility_factor(wheat, FERTILITY_ENRICHED);
    assert!(dry_wheat < hyd_wheat && hyd_wheat < enr_wheat);
    assert!(
        fertility_factor(beetroot, FERTILITY_DRY) > dry_wheat,
        "beetroot is less fertility-sensitive than wheat"
    );

    // Expected days to mature at optimal conditions matches `growth_days`.
    let p = growth_chance(wheat, 20.0, 15, FERTILITY_HYDRATED, 100);
    let expected_days = f32::from(wheat.max_age) / (p * RANDOM_TICKS_PER_DAY);
    assert!((expected_days - wheat.growth_days).abs() < 0.05, "expected {expected_days} vs {}", wheat.growth_days);

    // crop_growth_percent scales growth rate proportionally.
    let slow = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 50);
    let normal = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 100);
    let fast = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 200);
    assert!((slow - normal * 0.5).abs() < 1e-4);
    assert!((fast - normal * 2.0).abs() < 1e-4);
}

#[test]
fn retuned_vanilla_crop_yields_respect_bounds_and_config_percent() {
    assert_eq!(CROP_DEFS.len(), 4);
    let potato = crops::def("minecraft:potatoes").unwrap();
    let wheat = crops::def("minecraft:wheat").unwrap();

    // Potato yield is nerfed to 1..=2 at 100% (down from vanilla 1..=5).
    assert_eq!(roll_yield(potato, 100, 0.0), 1);
    assert_eq!(roll_yield(potato, 100, 0.99), 2);
    assert_eq!(roll_seeds(potato, 0.5), 0);

    // Scaling yield_percent to 200% doubles the rolled yield; 25% floors at 1.
    assert_eq!(roll_yield(potato, 200, 0.99), 4);
    assert_eq!(roll_yield(potato, 25, 0.0), 1);

    // Wheat drops both grain and separate seeds.
    assert!((1..=2).contains(&roll_yield(wheat, 100, 0.5)));
    assert!((1..=2).contains(&roll_seeds(wheat, 0.5)));

    // Config rules enforce 25..=300 range.
    let mut r = Rules::default();
    assert!(r.set("crop_yield_percent", "25").is_ok());
    assert!(r.set("crop_yield_percent", "300").is_ok());
    assert!(r.set("crop_yield_percent", "10").is_err());
    assert!(r.set("crop_growth_percent", "301").is_err());
    assert_eq!(crops::by_seed("minecraft:wheat_seeds").map(|c| c.id), Some("minecraft:wheat"));
}
