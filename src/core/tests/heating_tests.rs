use super::*;

#[test]
fn fuel_values() {
    assert_eq!(fuel_ticks("minecraft:coal"), Some(12_000));
    assert_eq!(fuel_ticks("minecraft:charcoal"), Some(12_000));
    assert_eq!(fuel_ticks("minecraft:oak_log"), Some(6_000));
    assert_eq!(fuel_ticks("minecraft:birch_planks"), Some(6_000));
    assert_eq!(fuel_ticks("foundry_settlements:volatile_oil"), Some(24_000));
    assert_eq!(fuel_ticks("other:volatile_oil"), None);
    assert_eq!(fuel_ticks("minecraft:stone"), None);
}

#[test]
fn fireplace_burns_one_coal_per_12000_ticks_only_below_21() {
    let mut h = Heating::default();
    let p = [1, 2, 3];
    assert!(!h.is_on(p, Source::Fireplace, 0));
    assert!(h.add_fuel(p, "minecraft:coal", 1));
    assert!(!h.add_fuel(p, "minecraft:stone", 1));
    assert!(h.is_on(p, Source::Fireplace, 0));
    assert!(!h.burn(p, 21.0, 120), "thermostat: off at 21");
    assert_eq!(h.fuel_left(p), 12_000);
    for _ in 0..100 {
        assert!(h.burn(p, 10.0, 120));
    }
    assert_eq!(h.fuel_left(p), 0);
    assert!(!h.is_on(p, Source::Fireplace, 0));
    assert!(!h.burn(p, 10.0, 120));
}

#[test]
fn fuel_line_reads_hours() {
    assert_eq!(fuel_line(3000), "Burning: 3 h of fuel left");
    assert_eq!(fuel_line(2500), "Burning: 3 h of fuel left");
    assert_eq!(fuel_line(0), "Out of fuel");
}

#[test]
fn ice_cooler_melts() {
    let mut h = Heating::default();
    let p = [0, 0, 0];
    h.see_cooler(p, Source::PackedIce, 1000);
    h.see_cooler(p, Source::PackedIce, 5000); // seen again: born stays
    h.see_cooler([1, 0, 0], Source::Campfire, 1000); // not a cooler
    assert_eq!(h.coolers.len(), 1);
    assert_eq!(h.expire_coolers(1000 + 119_999), 0);
    assert!(h.melted.is_empty());
    assert_eq!(h.expire_coolers(1000 + 120_000), 1);
    assert_eq!(h.melted, vec![p]);
    assert!(h.coolers.is_empty());
    assert_eq!(cooler_life(Source::Ice), 60_000);
    assert_eq!(cooler_life(Source::BlueIce), 240_000);
    h.see_cooler(p, Source::Ice, 0);
    h.forget_cooler(p);
    assert!(h.coolers.is_empty());
}

#[test]
fn campfire_ice_and_furnace_on_rules() {
    let mut h = Heating::default();
    let p = [5, 5, 5];
    assert!(h.is_on(p, Source::Campfire, 0));
    assert!(h.is_on(p, Source::BlueIce, 0));
    assert!(!h.is_on(p, Source::Furnace, 100));
    h.note_activity(p, 100);
    assert!(h.is_on(p, Source::Furnace, 299));
    assert!(!h.is_on(p, Source::Furnace, 300));
}

#[test]
fn saves_and_loads() {
    let mut h = Heating::default();
    h.see_cooler([1, 1, 1], Source::Ice, 7);
    h.add_fuel([2, 2, 2], "minecraft:oak_log", 2);
    let s = serde_json::to_string(&h).unwrap();
    let back: Heating = serde_json::from_str(&s).unwrap();
    assert_eq!(back.coolers, h.coolers);
    assert_eq!(back.fuel, h.fuel);
}
