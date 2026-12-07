//! H1-stable: medievaloak's stable, borrowed from the closest wooden style.

use crate::core::blueprint::Blueprint;
use serde_json::Value;
use std::path::PathBuf;

const FALLBACK: &str = "medievaloak";

fn dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_blueprints")
}

fn load(style: &str, level: u64) -> Option<Blueprint> {
    let text = std::fs::read_to_string(dir().join(style).join(format!("stable{level}.json"))).ok()?;
    Some(Blueprint::from_import(&format!("stable_hut_{level}"), style, &text).unwrap_or_else(|e| panic!("{style}/stable{level}: {e}")))
}

/// What `engine::buildings::styled` does: the style's own file, else the fallback style's.
fn styled(style: &str, level: u64) -> Option<Blueprint> {
    load(style, level).or_else(|| load(FALLBACK, level))
}

#[test]
fn medievaloak_has_a_stable_at_every_level() {
    for level in 1..=5 {
        let bp = styled(FALLBACK, level).unwrap_or_else(|| panic!("stable{level}"));
        assert!(!bp.parts.is_empty());
        assert_eq!(bp.style.as_deref(), Some(FALLBACK));
    }
    let text = std::fs::read_to_string(dir().join("styles.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["styles"][FALLBACK]["stable"], serde_json::json!([1, 2, 3, 4, 5]));
}

#[test]
fn the_stable_blueprint_has_a_hut_block_and_fences_and_hay_or_beds() {
    for level in 1..=5 {
        let bp = load(FALLBACK, level).unwrap();
        assert!(bp.parts.iter().any(|p| p.block == "foundry_settlements:hut_stable"), "stable{level} has its hut block");
        assert!(bp.parts.iter().any(|p| p.block.ends_with("_fence") || p.block.ends_with("_fence_gate")), "stable{level} has fences");
    }
    let one = load(FALLBACK, 1).unwrap();
    assert!(one.parts.iter().any(|p| p.block.contains("hay") || p.block.ends_with("_bed")), "stable1 has hay or beds");
    assert_eq!(one.workplace().map(|w| w.1), Some(1));
}

#[test]
fn styled_stable_prefers_the_style_own_one() {
    let own = load("nordic", 1).expect("nordic has its own stable");
    let borrowed = load(FALLBACK, 1).unwrap();
    let got = styled("nordic", 1).unwrap();
    assert_eq!(got.style.as_deref(), Some("nordic"));
    assert_eq!(got.parts.len(), own.parts.len());
    assert_ne!(own.parts.iter().map(|p| p.block.as_str()).collect::<Vec<_>>(), borrowed.parts.iter().map(|p| p.block.as_str()).collect::<Vec<_>>(), "nordic's is not the medievaloak copy");
    // A style without a stable of its own gets the borrowed one.
    assert!(load("pagoda", 1).is_none());
    assert_eq!(styled("pagoda", 1).unwrap().style.as_deref(), Some(FALLBACK));
}

#[test]
fn first_level_no_longer_says_missing_for_stable() {
    // `huts::first_level` is `styled(style, file_id("stable"), 1)`: the hut's id maps to the file stem, and it resolves everywhere.
    assert_eq!(crate::core::building::file_id("stable").unwrap_or_else(|| "stable".to_owned()), "stable");
    for style in ["medievaloak", "pagoda", "warped", "nordic", "original", "truedwarven"] {
        assert!(styled(style, 1).is_some(), "{style} resolves a stable");
    }
}
