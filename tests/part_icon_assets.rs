//! File-level checks of the 33 part/bionic item icons (spec ART-part-icons): existence, 16x16 RGBA header here,
//! pixel checks (alpha, colours, no gore-red, category colours, blue light, gold) in `tools/check_part_icons.py`.
use std::path::PathBuf;
use std::process::Command;

const NATURAL: [&str; 15] = [
    "heart", "lung", "kidney", "liver", "stomach", "eye", "ear", "jaw", "arm", "hand", "leg", "foot", "finger", "toe", "nose",
];
const BIONICS: [&str; 18] = [
    "peg_leg", "wooden_hand", "simple_prosthetic_arm", "simple_prosthetic_leg", "cochlear_implant", "bionic_arm", "bionic_leg",
    "bionic_eye", "bionic_ear", "bionic_spine", "bionic_heart", "bionic_stomach", "advanced_bionic_arm", "advanced_bionic_leg",
    "advanced_bionic_eye", "relic_arm", "relic_leg", "relic_eye",
];

fn ids() -> Vec<String> {
    NATURAL.iter().map(|k| format!("part_{k}")).chain(BIONICS.iter().map(|s| s.to_string())).collect()
}

fn icon(id: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/textures/item").join(format!("{id}.png"))
}

#[test]
fn all_icons_exist() {
    assert_eq!(ids().len(), 33);
    for id in ids() {
        assert!(icon(&id).is_file(), "missing texture {id}.png");
        if id != "peg_leg" && id != "wooden_hand" {
            assert!(icon(&format!("{id}_clean")).is_file(), "missing censored texture {id}_clean.png");
        }
    }
}

#[test]
fn icons_are_16x16_rgba() {
    let split = ids().into_iter().filter(|i| i != "peg_leg" && i != "wooden_hand");
    for id in ids().into_iter().chain(split.map(|i| format!("{i}_clean"))) {
        let b = std::fs::read(icon(&id)).unwrap();
        assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n", "{id}: not a PNG");
        let (w, h) = (u32::from_be_bytes(b[16..20].try_into().unwrap()), u32::from_be_bytes(b[20..24].try_into().unwrap()));
        assert_eq!((w, h, b[24], b[25]), (16, 16, 8, 6), "{id}: want 16x16 RGBA 8-bit");
    }
}

#[test]
fn pixel_checks() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/check_part_icons.py");
    let out = match Command::new("python3").arg("-I").arg(&script).output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("python3 not available ({e}); pixel checks skipped");
            return;
        }
    };
    assert!(out.status.success(), "icon pixel checks failed:\n{}", String::from_utf8_lossy(&out.stdout));
}
