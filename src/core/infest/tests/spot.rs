use super::super::spot::{CellProbe, Verdict, check, is_roof_block, temp_weight, weight};
use super::super::Settings;

fn eligible() -> CellProbe {
    CellProbe { air_2: true, sturdy_floor: true, wide_2x2: true, sky: false, roof_depth: 8, block_light: 0, temp_c: 20.0, near_structure: true, sealed_1x1x2: false, near_hall: false }
}

#[test]
fn each_eligibility_rule_rejects_independently() {
    let rules = Settings::default();
    let p = eligible();
    assert_eq!(check(&p, &rules), Verdict::Eligible);
    for (probe, expected) in [
        (CellProbe { air_2: false, ..p }, Verdict::NoFloor),
        (CellProbe { sturdy_floor: false, ..p }, Verdict::NoFloor),
        (CellProbe { sky: true, ..p }, Verdict::HasSky),
        (CellProbe { roof_depth: 7, ..p }, Verdict::RoofTooThin),
        (CellProbe { block_light: 8, ..p }, Verdict::TooBright),
        (CellProbe { temp_c: -17.0, ..p }, Verdict::TooCold),
        (CellProbe { near_structure: false, ..p }, Verdict::NoBuildingNear),
        (CellProbe { sealed_1x1x2: true, ..p }, Verdict::Sealed),
        (CellProbe { near_hall: true, ..p }, Verdict::NearHall),
    ] {
        assert_eq!(check(&probe, &rules), expected);
        assert_eq!(weight(&probe, &rules), 0.0);
    }
    assert_eq!(check(&CellProbe { wide_2x2: false, ..p }, &rules), Verdict::Eligible);
}

#[test]
fn cold_and_darkness_scale_weight() {
    for (temperature, expected) in [(-17.0, 0.0), (-12.5, 0.5), (-8.0, 1.0), (20.0, 1.0)] {
        assert_eq!(temp_weight(temperature), expected);
    }
    let p = CellProbe { temp_c: -12.5, block_light: 4, ..eligible() };
    assert_eq!(weight(&p, &Settings::default()), 0.25);
}

#[test]
fn roof_materials_exclude_construction_blocks() {
    for id in ["minecraft:stone", "minecraft:deepslate", "minecraft:iron_ore", "minecraft:deepslate_diamond_ore", "minecraft:dirt", "minecraft:gravel"] {
        assert!(is_roof_block(id), "{id}");
    }
    for id in ["minecraft:oak_planks", "minecraft:glass", "other:iron_ore"] {
        assert!(!is_roof_block(id), "{id}");
    }
}
