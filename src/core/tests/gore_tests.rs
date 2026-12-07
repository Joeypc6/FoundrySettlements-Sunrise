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
fn decal_sprite_swaps_only_blood() {
    assert_eq!(decal_sprite(GoreMode::On, "foundry_settlements:blood"), Some("blood"));
    assert_eq!(decal_sprite(GoreMode::Off, "foundry_settlements:blood"), Some("blood_clean"));
    for id in ["vomit", "filth"] {
        assert_eq!(decal_sprite(GoreMode::On, id), decal_sprite(GoreMode::Off, id));
        assert_eq!(decal_sprite(GoreMode::On, id), Some(id));
    }
    assert_eq!(decal_sprite(GoreMode::On, "minecraft:stone"), None);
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
    let (on, off) = select(&json("blockstates/blood.json")["variants"][""], "blood");
    for (apply, mode) in [(on, GoreMode::On), (off, GoreMode::Off)] {
        let sprite = decal_sprite(mode, "blood").expect("blood is a decal");
        let model = format!("foundry_settlements:block/{sprite}");
        assert_eq!(apply["model"], model, "{mode:?}");
        shipped_model(&model);
        assert_eq!(json(&format!("models/block/{sprite}.json"))["textures"]["decal"], model, "{mode:?}");
    }
    let vomit = json("blockstates/vomit.json")["variants"][""].clone();
    assert_eq!(vomit["model"], "foundry_settlements:block/vomit");
    // FILTH's one block (kind and level) selects by no property yet: its gore look is FL5's.
    let filth = json("blockstates/filth.json")["variants"].clone();
    assert!(filth.as_object().is_some_and(|v| !v.is_empty() && v.values().all(|e| e.get("sunrise:select").is_none())));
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
