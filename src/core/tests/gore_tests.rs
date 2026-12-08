//! GORE-setting unit tests 1-9: the two looks as pure data, and that no gameplay rule knows the mode.

use super::*;
use crate::core::break_visual::BreakVisual;

#[test]
fn mode_default_is_on() {
    assert_eq!(GoreMode::default(), GoreMode::On);
}

#[test]
fn setting_missing_reads_on() {
    assert_eq!(GoreMode::from_setting(None), GoreMode::On);
    assert_eq!(GoreMode::from_setting(Some(true)), GoreMode::On);
    assert_eq!(GoreMode::from_setting(Some(false)), GoreMode::Off);
}

#[test]
fn fallback_file_parse() {
    assert_eq!(parse_fallback("gore = false"), GoreMode::Off);
    assert_eq!(parse_fallback("# comment\n gore=FALSE \n"), GoreMode::Off);
    assert_eq!(parse_fallback("gore = true"), GoreMode::On);
    assert_eq!(parse_fallback("gore = maybe"), GoreMode::On);
    assert_eq!(parse_fallback(""), GoreMode::On);
    assert_eq!(parse_fallback("other = false"), GoreMode::On);
}

#[test]
fn hit_fx_on_nonempty_off_empty() {
    // Counts: clamp(amount / 2, 3, 14).
    for (amount, count) in [(2.0, 3), (6.0, 3), (14.0, 7), (40.0, 14)] {
        let fx = hit_fx(GoreMode::On, amount, Damage::Cut);
        assert_eq!(fx.len(), 1);
        assert_eq!(fx[0].count, count, "amount {amount}");
        assert_eq!(fx[0].id, "minecraft:dust");
        assert!(fx[0].tint.is_some());
        assert!(hit_fx(GoreMode::Off, amount, Damage::Cut).is_empty());
    }
    // Bigger hits make bigger drops.
    let size = |a| hit_fx(GoreMode::On, a, Damage::Stab)[0].tint.unwrap()[3];
    assert!(size(40.0) > size(2.0));
    assert!(hit_fx(GoreMode::On, f32::NAN, Damage::Cut).is_empty());
}

#[test]
fn bleed_fx_one_drip_per_wound_capped() {
    assert!(bleed_fx(GoreMode::On, 0).is_empty());
    for (wounds, drips) in [(1, 1), (3, 3), (4, 4), (9, 4)] {
        let fx = bleed_fx(GoreMode::On, wounds);
        assert_eq!(fx.len(), 1);
        assert_eq!(fx[0].count, drips);
        assert_eq!(fx[0].every, 20);
        assert!(bleed_fx(GoreMode::Off, wounds).is_empty());
    }
}

#[test]
fn visual_part_list_per_mode() {
    // cut 3, bite 5, burn 2; blood 2.
    let wounds = [0x03, 0x15, 0x22];
    assert_eq!(wound_overlay(GoreMode::On, &wounds, 2), ["wound_cut_3", "wound_bite_5", "wound_burn_2", "stain_2"]);
    assert!(wound_overlay(GoreMode::Off, &wounds, 2).is_empty());
    for mode in [GoreMode::On, GoreMode::Off] {
        assert!(wound_overlay(mode, &[], 0).is_empty(), "unhurt");
    }
    // Up to six wounds are visible; a zero-severity or unknown kind is skipped; bruises have their own id.
    let many = [0x31u8; 9];
    assert_eq!(wound_overlay(GoreMode::On, &many, 0).len(), MAX_WOUNDS);
    assert_eq!(wound_overlay(GoreMode::On, &[0x30, 0x91, 0x31], 0), ["wound_bruise_1"]);
}

#[test]
fn decal_tint_changes_only_blood_insect_blood_and_bile() {
    use crate::core::filth::Kind as F;
    for kind in [F::Blood, F::InsectBlood, F::Bile] {
        let on = decal_tint(GoreMode::On, kind);
        let off = decal_tint(GoreMode::Off, kind);
        assert_eq!(off, GORE_OFF_TINT, "{kind:?} OFF must be neutral grey");
        assert_ne!(on, off, "{kind:?} must differ between ON and OFF");
        assert_ne!(on, NO_TINT, "{kind:?} ON must be tinted");
    }
    let blood_on = decal_tint(GoreMode::On, F::Blood);
    let (r, g, b) = ((blood_on >> 16) & 0xFF, (blood_on >> 8) & 0xFF, blood_on & 0xFF);
    assert!(r > g * 2 && r > b * 2, "blood ON must be red-dominant: {blood_on:#010x}");
    for kind in F::ALL {
        if matches!(kind, F::Blood | F::InsectBlood | F::Bile) {
            continue;
        }
        assert_eq!(decal_tint(GoreMode::On, kind), NO_TINT, "{kind:?} ON");
        assert_eq!(decal_tint(GoreMode::Off, kind), NO_TINT, "{kind:?} OFF");
    }
}

#[test]
fn corpse_look_per_stage() {
    let look = |stage| corpse_look(GoreMode::On, stage);
    assert!(look(CorpseStage::Fresh).blood_pool);
    assert!(!look(CorpseStage::Fresh).cover && look(CorpseStage::Fresh).tint.is_none());
    let [r, g, b] = look(CorpseStage::Bloated).tint.expect("bloated is tinted");
    assert!(g > r && g > b, "greenish");
    assert!(look(CorpseStage::Rotting).tint.is_some());
    assert!(look(CorpseStage::Rotting).fx.iter().any(|f| f.tint.is_some_and(|t| t[1] > t[0])), "green fx");
    assert!(look(CorpseStage::Desiccated).skeleton);
    for stage in CorpseStage::ALL {
        assert!(!look(stage).cover);
        let off = corpse_look(GoreMode::Off, stage);
        assert!(off.cover && off.tint.is_none() && off.fx.is_empty() && !off.skeleton && !off.blood_pool, "{stage:?}");
    }
    assert_eq!(CorpseStage::from_index(0), Some(CorpseStage::Fresh));
    assert_eq!(CorpseStage::from_index(3), Some(CorpseStage::Desiccated));
    assert_eq!(CorpseStage::from_index(4), None);
    // Butchering.
    let on = butcher_look(GoreMode::On);
    assert!(on.chunks && on.fx.iter().any(|f| f.id == "minecraft:dust"));
    let off = butcher_look(GoreMode::Off);
    assert!(!off.chunks && off.fx.len() == 1 && off.fx[0].id == "minecraft:poof");
}

/// Gameplay cannot depend on the mode: no rule module names it, so no `Camp` method can take it.
#[test]
fn gameplay_unchanged_by_mode() {
    let rules = [
        ("camp.rs", include_str!("../camp.rs")),
        ("body.rs", include_str!("../body.rs")),
        ("beauty.rs", include_str!("../beauty.rs")),
        ("mind.rs", include_str!("../mind.rs")),
        ("thoughts.rs", include_str!("../thoughts.rs")),
        ("rooms.rs", include_str!("../rooms.rs")),
        ("filth.rs", include_str!("../filth.rs")),
    ];
    for (name, src) in rules {
        assert!(!src.contains("GoreMode"), "{name} must not know the gore mode");
        assert!(!src.contains("gore::"), "{name} must not call the gore module");
    }
}

#[test]
fn break_fx_has_no_blood_particle() {
    for b in BreakVisual::ALL {
        for fx in b.fx() {
            if let Some([r, g, bl, _]) = fx.tint {
                assert!(!(r > 1.5 * g && r > 1.5 * bl), "{b:?} has a blood-red particle");
            }
        }
    }
}

#[test]
fn gore_fx_are_blood_red_only_when_on() {
    let red = |fx: &Fx| fx.tint.is_some_and(|[r, g, b, _]| r > 1.5 * g && r > 1.5 * b);
    assert!(hit_fx(GoreMode::On, 10.0, Damage::Blunt).iter().all(red));
    assert!(bleed_fx(GoreMode::On, 2).iter().all(red));
    assert!(butcher_look(GoreMode::On).fx.iter().all(red));
    assert!(butcher_look(GoreMode::Off).fx.iter().all(|f| !red(f)));
}

#[test]
fn a_placed_part_is_raw_with_gore_and_a_sealed_case_without() {
    let b = "foundry_settlements:placed_part_heart";
    assert_eq!(part_block_look(GoreMode::On, b, "fresh", false), "foundry_settlements:block/placed_part_heart_raw_fresh");
    assert_eq!(part_block_look(GoreMode::Off, b, "fresh", false), "foundry_settlements:block/placed_part_heart_fresh");
    assert_eq!(part_block_look(GoreMode::On, "placed_part_arm", "rotten", true), "foundry_settlements:block/placed_part_arm_raw_rotten_f");
    assert_eq!(part_block_look(GoreMode::Off, "placed_part_arm", "rotten", true), "foundry_settlements:block/placed_part_arm_rotten_f");
}

#[test]
fn the_blocks_are_asked_again_only_when_the_mode_moved() {
    assert_eq!(block_value(GoreMode::On), "on");
    assert_eq!(block_value(GoreMode::Off), "off");
    assert!(blocks_stale(None, GoreMode::On) && blocks_stale(None, GoreMode::Off));
    assert!(!blocks_stale(Some(GoreMode::On), GoreMode::On));
    assert!(blocks_stale(Some(GoreMode::On), GoreMode::Off) && blocks_stale(Some(GoreMode::Off), GoreMode::On));
}

fn asset(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements").join(rel)
}

fn json(rel: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(asset(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// A `foundry_settlements:block/<name>` model exists, and every texture it (or its parent) names is shipped.
fn shipped_model(id: &str) {
    let name = id.strip_prefix("foundry_settlements:block/").unwrap_or_else(|| panic!("{id}: not our block model"));
    let model = json(&format!("models/block/{name}.json"));
    if let Some(parent) = model["parent"].as_str() {
        let parent = parent.strip_prefix("foundry_settlements:block/").unwrap_or_else(|| panic!("{id}: parent {parent}"));
        assert!(asset(&format!("models/block/{parent}.json")).is_file(), "{id}: missing parent {parent}");
    }
    for texture in model["textures"].as_object().into_iter().flat_map(|t| t.values()).filter_map(|t| t.as_str()) {
        if let Some(path) = texture.strip_prefix("foundry_settlements:") {
            assert!(asset(&format!("textures/{path}.png")).is_file(), "{id}: missing texture {path}");
        }
    }
}

/// The `sunrise:select` of one variant: (the `on` case's apply, the fallback).
fn select(entry: &serde_json::Value, what: &str) -> (serde_json::Value, serde_json::Value) {
    let s = &entry["sunrise:select"];
    assert_eq!(s["property"], PROPERTY, "{what}");
    let cases = s["cases"].as_array().unwrap_or_else(|| panic!("{what}: no cases"));
    assert_eq!(cases.len(), 1, "{what}");
    assert_eq!(cases[0]["when"], block_value(GoreMode::On), "{what}");
    assert!(s["fallback"].is_object(), "{what}: the fallback (the clean model) is required");
    (cases[0]["apply"].clone(), s["fallback"].clone())
}

#[test]
fn every_placed_part_blockstate_selects_by_the_players_gore_option() {
    use crate::core::part_spoil;
    let kinds: Vec<String> = crate::core::body::natural_part_items().into_iter().filter_map(part_spoil::block_of_item).collect();
    assert_eq!(kinds.len(), 15);
    for block in kinds {
        let name = block.rsplit(':').next().unwrap_or(&block).to_owned();
        let variants = json(&format!("blockstates/{name}.json"))["variants"].as_object().cloned().unwrap_or_default();
        assert_eq!(variants.len(), 24, "{name}");
        for (facing, y) in [("north", 0), ("east", 90), ("south", 180), ("west", 270)] {
            for stage in ["fresh", "stale", "rotten"] {
                for frozen in [false, true] {
                    let key = format!("facing={facing},frozen={frozen},stage={stage}");
                    let (on, off) = select(&variants[&key], &format!("{name} {key}"));
                    for (apply, mode) in [(on, GoreMode::On), (off, GoreMode::Off)] {
                        let model = part_block_look(mode, &block, stage, frozen);
                        assert_eq!(apply["model"], model, "{name} {key} {mode:?}");
                        assert_eq!(apply["y"].as_i64().unwrap_or(0), y, "{name} {key} {mode:?}");
                        shipped_model(&model);
                    }
                }
            }
        }
    }
}

#[test]
fn the_blood_decal_selects_and_vomit_and_filth_do_not() {
    use crate::core::filth::Kind as F;
    let (on, off) = select(&json("blockstates/blood.json")["variants"][""], "blood");
    for (apply, sprite) in [(on, "blood"), (off, "blood_clean")] {
        let model = format!("foundry_settlements:block/{sprite}");
        assert_eq!(apply["model"], model, "{sprite}");
        shipped_model(&model);
        assert_eq!(json(&format!("models/block/{sprite}.json"))["textures"]["decal"], model, "{sprite}");
    }
    let vomit = json("blockstates/vomit.json")["variants"][""].clone();
    assert_eq!(vomit["model"], "foundry_settlements:block/vomit");
    let filth = json("blockstates/filth.json")["variants"].clone();
    assert!(filth.as_object().is_some_and(|v| !v.is_empty() && v.values().all(|e| e.get("sunrise:select").is_none())));
    // FL5: only blood, insect_blood and bile carry tintindex 0 on their faces.
    for kind in F::ALL {
        let tinted = matches!(kind, F::Blood | F::InsectBlood | F::Bile);
        for level in 1..=5 {
            let model = json(&format!("models/block/filth_{}_{level}.json", kind.key()));
            let faces = &model["elements"][0]["faces"];
            for face in ["up", "down"] {
                if tinted {
                    assert_eq!(faces[face]["tintindex"], 0, "{} {level} {face}", kind.key());
                } else {
                    assert!(faces[face].get("tintindex").is_none(), "{} {level} {face}", kind.key());
                }
            }
        }
    }
}

/// A blockstate naming a property no mod registered is refused whole by the game: only [`PROPERTY`] may appear.
#[test]
fn no_blockstate_selects_by_another_property() {
    let mut selecting = 0;
    for entry in std::fs::read_dir(asset("blockstates")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut rest = text.as_str();
        let mut here = false;
        while let Some(i) = rest.find("\"property\"") {
            rest = &rest[i + "\"property\"".len()..];
            let value = rest.split('"').nth(1).unwrap_or_default();
            assert_eq!(value, PROPERTY, "{}", path.display());
            here = true;
        }
        selecting += usize::from(here);
    }
    assert_eq!(selecting, 16, "15 placed parts and the blood decal");
}

/// The clean looks (the sealed cases and the grey-brown smudge) never read as blood or flesh, and the gory ones do.
#[test]
fn the_clean_block_textures_have_no_red_dominant_pixel() {
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/check_gore_blocks.py");
    match std::process::Command::new("python3").arg("-I").arg(&script).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(e) => eprintln!("python3 not available ({e}); palette check skipped"),
    }
}

/// NEW-BLOOD2: every quad in every `filth_blood_*` model shares `filth_blood_1`, carries `tintindex: 0`,
/// and uses strictly distinct micro-Y offsets to prevent Z-fighting.
#[test]
fn stacked_blood_pool_models_use_single_texture_tintindex_and_distinct_micro_y() {
    let expected_layers = [(1, 1usize), (2, 2), (3, 4), (4, 6), (5, 8)];
    for (level, layers) in expected_layers {
        for suffix in ["", "_v1", "_v2"] {
            let name = format!("filth_blood_{level}{suffix}");
            let model = json(&format!("models/block/{name}.json"));
            assert_eq!(model["textures"]["decal"], "foundry_settlements:block/filth_blood_1", "{name}");
            let elems = model["elements"].as_array().expect("elements");
            assert_eq!(elems.len(), layers, "{name} layer count");
            let mut ys = std::collections::BTreeSet::new();
            for (idx, elem) in elems.iter().enumerate() {
                let y_top = elem["to"][1].as_f64().expect("y_top");
                assert!(y_top > 0.0 && y_top < 1.0, "{name} elem {idx} y_top {y_top} out of range");
                let key = (y_top * 1000.0).round() as i64;
                assert!(ys.insert(key), "{name} elem {idx} duplicate micro-Y {y_top}");
                for (fname, face) in elem["faces"].as_object().expect("faces") {
                    assert_eq!(face["tintindex"], 0, "{name} elem {idx} face {fname} missing tintindex 0");
                }
            }
        }
    }
}
