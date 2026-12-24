//! BN2: missing parts and bionics on the model, and which armour fits what is left (pure, no renderer).

use super::*;
use crate::core::body::{Body, Kind, Side, State};
use crate::core::bionics::Tier;
use crate::core::body_armour;
use crate::core::garments::GarmentKind;

const R: Side = Side::Right;
const L: Side = Side::Left;

fn legs_and_boots() -> body_armour::Armour {
    let registry = crate::core::armour_data::ArmourRegistry::shipped();
    ["minecraft:iron_leggings", "minecraft:iron_boots"].iter().map(|id| registry.get(id).unwrap()).collect()
}

fn set(b: &mut Body, kind: Kind, side: Side, state: State) {
    let i = b.find(kind, side).unwrap();
    b.parts[i].state = state;
}

fn fitted(id: &str) -> State {
    let d = bionics::def(&format!("foundry_settlements:{id}")).unwrap();
    State::Fitted { item: d.id.to_owned(), efficiency: crate::core::bionics::efficiency_of(d.id).unwrap() }
}

fn sorted(mut v: Vec<&'static str>) -> Vec<&'static str> {
    v.sort_unstable();
    v
}

/// The arm states of the 49-case table: name, how to set the right arm, the length, the OFF overlay ids.
type ArmCase = (&'static str, fn(&mut Body), Len, &'static [&'static str]);
const ARMS: [ArmCase; 7] = [
    ("natural", |_| {}, Len::Px(12), &[]),
    ("missing", |b| set(b, Kind::Arm, R, State::Missing), Len::Hidden, &["shoulder_cap_r"]),
    ("hand missing", |b| set(b, Kind::Hand, R, State::Missing), Len::Px(9), &["wrist_cap_r"]),
    ("wooden hand", |b| set(b, Kind::Hand, R, fitted("wooden_hand")), Len::Px(9), &["wooden_hand_r"]),
    ("simple", |b| set(b, Kind::Arm, R, fitted("simple_prosthetic_arm")), Len::Px(12), &["plate_arm_simple_r"]),
    ("bionic", |b| set(b, Kind::Arm, R, fitted("bionic_arm")), Len::Px(12), &["plate_arm_bionic_r"]),
    ("advanced", |b| set(b, Kind::Arm, R, fitted("advanced_bionic_arm")), Len::Px(12), &["plate_arm_advanced_r"]),
];
const LEGS: [ArmCase; 7] = [
    ("natural", |_| {}, Len::Px(12), &[]),
    ("missing", |b| set(b, Kind::Leg, R, State::Missing), Len::Hidden, &["hip_cap_r"]),
    ("foot missing", |b| set(b, Kind::Foot, R, State::Missing), Len::Px(10), &["ankle_cap_r"]),
    ("peg", |b| set(b, Kind::Leg, R, fitted("peg_leg")), Len::Px(6), &["peg_r"]),
    ("simple", |b| set(b, Kind::Leg, R, fitted("simple_prosthetic_leg")), Len::Px(12), &["plate_leg_simple_r"]),
    ("bionic", |b| set(b, Kind::Leg, R, fitted("bionic_leg")), Len::Px(12), &["plate_leg_bionic_r"]),
    ("advanced", |b| set(b, Kind::Leg, R, fitted("advanced_bionic_leg")), Len::Px(12), &["plate_leg_advanced_r"]),
];

fn body_with(arm: usize, leg: usize) -> Body {
    let mut b = Body::new();
    ARMS[arm].1(&mut b);
    LEGS[leg].1(&mut b);
    b
}

#[test]
fn limb_states_from_body() {
    let sig = limb_states(&Body::new());
    assert!(sig.is_natural());
    let mut b = Body::new();
    set(&mut b, Kind::Arm, R, State::Missing);
    let s = limb_states(&b);
    // A missing arm takes its hand with it.
    assert_eq!((s.slot(Kind::Arm, R), s.slot(Kind::Hand, R)), (LimbState::Missing, LimbState::Missing));
    assert_eq!(s.slot(Kind::Arm, L), LimbState::Natural);
    set(&mut b, Kind::Leg, L, fitted("peg_leg"));
    assert_eq!(limb_states(&b).slot(Kind::Leg, L), LimbState::Fitted(Tier::Wooden));
    set(&mut b, Kind::Eye, R, fitted("bionic_eye"));
    set(&mut b, Kind::Jaw, Side::Center, State::Missing);
    set(&mut b, Kind::Nose, Side::Center, State::Missing);
    let s = limb_states(&b);
    assert_eq!(s.slot(Kind::Eye, R), LimbState::Fitted(Tier::Bionic));
    assert_eq!(s.slot(Kind::Jaw, Side::Center), LimbState::Missing);
    assert_eq!(s.slot(Kind::Nose, Side::Center), LimbState::Missing);
    // Fingers and toes have no visual.
    let mut b = Body::new();
    let finger = b.all(Kind::Finger)[0];
    b.parts[finger].state = State::Missing;
    assert!(limb_states(&b).is_natural());
    // Under a fitted arm the hand reads natural (the prosthetic covers it).
    let mut b = Body::new();
    set(&mut b, Kind::Arm, L, fitted("bionic_arm"));
    assert_eq!(limb_states(&b).slot(Kind::Hand, L), LimbState::Natural);
}

#[test]
fn a_body_without_a_nose_is_still_natural() {
    let mut b = Body::new();
    let nose = b.find(Kind::Nose, Side::Center).unwrap();
    let neck = b.find(Kind::Neck, Side::Center).unwrap();
    assert_eq!(neck, b.parts.len() - 1, "the neck is the last part, older indexes are unchanged");
    assert_eq!(nose, b.parts.len() - 2, "the nose stays ahead of the neck, older indexes are unchanged");
    b.parts.truncate(nose);
    assert!(limb_states(&b).is_natural());
}

#[test]
fn parts_table_arm_by_leg() {
    // 49 cases, generated from the compact table above.
    for (a, arm) in ARMS.iter().enumerate() {
        for (l, leg) in LEGS.iter().enumerate() {
            let sig = limb_states(&body_with(a, l));
            let d = dims(&sig);
            assert_eq!((d.arm[0], d.leg[0]), (arm.2, leg.2), "{} / {}", arm.0, leg.0);
            assert_eq!((d.arm[1], d.leg[1]), (Len::Px(12), Len::Px(12)), "the other side is untouched");
            let want: Vec<&str> = sorted(arm.3.iter().chain(leg.3.iter()).copied().collect());
            assert_eq!(sorted(overlay_ids(&sig, GoreMode::Off)), want, "{} / {} (OFF)", arm.0, leg.0);
            // The peg's cuff follows the peg.
            let shown = overlay_ids(&sig, GoreMode::Off);
            for p in parts() {
                assert_eq!(part_shown(p, &shown), shown.contains(&p.id.as_str()) || p.with.as_deref().is_some_and(|w| shown.contains(&w)), "{}", p.id);
            }
            // Gore ON swaps only the missing ones; fitted lists are identical.
            let on = overlay_ids(&sig, GoreMode::On);
            let raw = |ids: &[&str]| ids.iter().filter(|i| !i.starts_with("plate") && !i.starts_with("peg") && !i.starts_with("wooden")).count();
            assert_eq!(raw(&on), raw(&shown), "{} / {}", arm.0, leg.0);
            assert_eq!(on.iter().filter(|i| i.starts_with("plate") || i.starts_with("peg") || i.starts_with("wooden")).count(), shown.iter().filter(|i| i.starts_with("plate") || i.starts_with("peg") || i.starts_with("wooden")).count());
            assert!(!on.iter().any(|i| i.starts_with("shoulder_cap") || i.starts_with("wrist_cap") || i.starts_with("hip_cap") || i.starts_with("ankle_cap")));
        }
    }
}

#[test]
fn face_overlays_per_mode() {
    let mut b = Body::new();
    set(&mut b, Kind::Eye, R, State::Missing);
    set(&mut b, Kind::Ear, L, State::Missing);
    set(&mut b, Kind::Jaw, Side::Center, State::Missing);
    set(&mut b, Kind::Nose, Side::Center, State::Missing);
    let sig = limb_states(&b);
    assert_eq!(sorted(overlay_ids(&sig, GoreMode::Off)), vec!["ear_patch_l", "eyepatch_r", "jaw_bandage", "nose_patch", "strap"]);
    assert_eq!(sorted(overlay_ids(&sig, GoreMode::On)), vec!["ear_raw_l", "jaw_raw", "nose_raw", "socket_raw_r"], "no strap with gore ON");
    assert_eq!(dims(&sig), dims(&LimbSig::default()), "lengths are identical in both modes and unchanged by the face");
    // Both eyes: two patches and one strap.
    set(&mut b, Kind::Eye, L, State::Missing);
    let off = overlay_ids(&limb_states(&b), GoreMode::Off);
    assert_eq!(off.iter().filter(|i| i.starts_with("eyepatch")).count(), 2);
    assert_eq!(off.iter().filter(|i| **i == "strap").count(), 1);
    // Bionic eyes, ears.
    let mut b = Body::new();
    set(&mut b, Kind::Eye, R, fitted("bionic_eye"));
    set(&mut b, Kind::Eye, L, fitted("advanced_bionic_eye"));
    set(&mut b, Kind::Ear, R, fitted("cochlear_implant"));
    set(&mut b, Kind::Ear, L, fitted("bionic_ear"));
    let sig = limb_states(&b);
    let want = vec!["ear_bionic_l", "ear_simple_r", "eye_advanced_l", "eye_bionic_r"];
    assert_eq!(sorted(overlay_ids(&sig, GoreMode::Off)), want);
    assert_eq!(sorted(overlay_ids(&sig, GoreMode::On)), want, "fitted parts are identical in both modes");
}

#[test]
fn organ_cue_parts() {
    let mut b = Body::new();
    assert!(overlay_ids(&limb_states(&b), GoreMode::Off).is_empty());
    set(&mut b, Kind::Heart, Side::Center, fitted("bionic_heart"));
    set(&mut b, Kind::Stomach, Side::Center, fitted("bionic_stomach"));
    set(&mut b, Kind::Spine, Side::Center, fitted("bionic_spine"));
    let sig = limb_states(&b);
    for mode in [GoreMode::On, GoreMode::Off] {
        assert_eq!(sorted(overlay_ids(&sig, mode)), vec!["belly_port", "chest_port", "spine_strip"]);
    }
    assert!(sig.is_natural() == false);
    assert_eq!(dims(&sig), dims(&LimbSig::default()), "organ cues change no length");
    // A natural or removed organ has no cue.
    let mut b = Body::new();
    set(&mut b, Kind::Heart, Side::Center, State::Missing);
    set(&mut b, Kind::Liver, Side::Center, State::Missing);
    assert!(limb_states(&b).is_natural());
    // Hidden under a chest garment or chest armour, shown on a bare torso.
    assert!(torso_cues_visible(false, false));
    assert!(!torso_cues_visible(true, false));
    assert!(!torso_cues_visible(false, true));
    assert!(is_torso_cue("chest_port") && !is_torso_cue("plate_arm_simple_r"));
}

#[test]
fn armour_part_list() {
    use Len::*;
    let names = |v: Vec<(&'static str, Len)>| v;
    let s = |arm: usize, leg: usize| limb_states(&body_with(arm, leg));
    // Missing right arm: the chest piece has no right sleeve.
    assert_eq!(names(armour_parts(&s(1, 0), 1)), vec![("body", Px(12)), ("left_arm", Px(12))]);
    // Hand missing or wooden: a short sleeve; fitted arm: full.
    assert_eq!(names(armour_parts(&s(2, 0), 1)), vec![("body", Px(12)), ("right_arm", Px(9)), ("left_arm", Px(12))]);
    assert_eq!(armour_parts(&s(3, 0), 1)[1], ("right_arm", Px(9)));
    for fitted_arm in 4..7 {
        assert_eq!(armour_parts(&s(fitted_arm, 0), 1)[1], ("right_arm", Px(12)));
    }
    // Leggings: hidden, 10, 6, full. Boots: only on a leg with a foot.
    assert_eq!(names(armour_parts(&s(0, 1), 2)), vec![("body", Px(12)), ("left_leg", Px(12))]);
    assert_eq!(armour_parts(&s(0, 2), 2)[1], ("right_leg", Px(10)));
    assert_eq!(names(armour_parts(&s(0, 3), 2)), vec![("body", Px(12)), ("left_leg", Px(12))], "a peg hides its leggings leg");
    for fitted_leg in 4..7 {
        assert_eq!(armour_parts(&s(0, fitted_leg), 2)[1], ("right_leg", Px(12)));
    }
    let boots = |leg: usize| armour_parts(&s(0, leg), 3).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    assert_eq!(boots(0), vec!["right_leg", "left_leg"]);
    assert_eq!(boots(1), vec!["left_leg"], "no boot on a missing leg");
    assert_eq!(boots(2), vec!["left_leg"], "no boot without a foot");
    assert_eq!(boots(3), vec!["left_leg"], "a peg has no foot to wear a boot");
    for fitted_leg in 4..7 {
        assert_eq!(boots(fitted_leg), vec!["right_leg", "left_leg"], "the plate has a foot");
    }
    // The helmet always draws, over a missing eye.
    let mut b = Body::new();
    set(&mut b, Kind::Eye, R, State::Missing);
    assert_eq!(armour_parts(&limb_states(&b), 0), vec![("head", Px(12)), ("hat", Px(12))]);
    // The eyepatch sits under the helmet (grow 0.25 against the helmet's 1.0).
    let patch = parts().iter().find(|p| p.id == "eyepatch_r").unwrap();
    assert!(patch.grow < 1.0 && patch.parent == "head");
}

#[test]
fn clothing_parts_follow_the_same_rules() {
    use Len::*;
    let shirt = ["body", "right_arm", "left_arm"];
    let trousers = ["right_leg", "left_leg"];
    let sig = |a, l| limb_states(&body_with(a, l));
    assert_eq!(garment_lens(&sig(1, 0), &shirt), vec![("body", Px(12)), ("left_arm", Px(12))], "no sleeve on a missing arm");
    assert_eq!(garment_lens(&sig(2, 0), &shirt)[1], ("right_arm", Px(9)));
    assert_eq!(garment_lens(&sig(4, 0), &shirt)[1], ("right_arm", Px(12)));
    assert_eq!(garment_lens(&sig(0, 3), &trousers), vec![("right_leg", Px(6)), ("left_leg", Px(12))]);
    assert_eq!(garment_lens(&sig(0, 2), &trousers)[0], ("right_leg", Px(10)));
    assert_eq!(garment_lens(&sig(0, 1), &trousers), vec![("left_leg", Px(12))]);
    // Garment kinds map their coverage onto the same parts.
    assert!(GarmentKind::ALL.len() >= 8);
}

#[test]
fn can_wear_by_body() {
    use crate::core::Slot;
    let all = |b: &Body| [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet].map(|s| can_wear(b, s));
    assert_eq!(all(&Body::new()), [true; 4]);
    let mut b = Body::new();
    set(&mut b, Kind::Leg, R, State::Missing);
    set(&mut b, Kind::Leg, L, State::Missing);
    assert_eq!(all(&b), [true, true, false, false], "legless: no leggings, no boots");
    set(&mut b, Kind::Leg, L, State::Natural);
    assert_eq!(all(&b), [true; 4], "one leg is enough");
    // A peg and a natural leg: boots on the natural one; two pegs: none.
    let mut b = Body::new();
    set(&mut b, Kind::Leg, R, fitted("peg_leg"));
    assert_eq!(all(&b), [true; 4]);
    set(&mut b, Kind::Leg, L, fitted("peg_leg"));
    assert_eq!(all(&b), [true, true, true, false]);
}

#[test]
fn armour_cover_matches_visual() {
    // Where the model hides the leggings piece, the armour does not count either.
    for (leg, hidden) in [(0, false), (1, true), (2, false), (3, false), (4, false)] {
        // A peg's leggings leg is hidden in the render only; the item stays equipped (the slot still counts).
        let drawn_hidden = hidden || leg == 3;
        let b = body_with(0, leg);
        let hides = armour_parts(&limb_states(&b), 2).iter().all(|(n, _)| *n != "right_leg");
        assert_eq!(hides, drawn_hidden, "{}", LEGS[leg].0);
        let i = b.find(Kind::Leg, R).unwrap();
        assert_eq!(body_armour::guards(&legs_and_boots(), Kind::Leg, &b.parts[i].state).next().is_none(), hidden, "{}", LEGS[leg].0);
    }
    // No boot on a missing leg or a peg; the armour slot is gone for a peg's foot too.
    for leg in [1usize, 3] {
        let b = body_with(0, leg);
        assert!(!armour_parts(&limb_states(&b), 3).iter().any(|(n, _)| *n == "right_leg"), "{}", LEGS[leg].0);
    }
    let peg = body_with(0, 3);
    let leg_i = peg.find(Kind::Leg, R).unwrap();
    assert!(body_armour::guards(&legs_and_boots(), Kind::Foot, &peg.parts[leg_i].state).next().is_none(), "a wooden leg's foot never counts the boots");
}

#[test]
fn held_item_hidden_when_arm_or_hand_missing() {
    assert!(holds_item(&limb_states(&Body::new())));
    assert!(!holds_item(&limb_states(&body_with(1, 0))), "arm missing");
    assert!(!holds_item(&limb_states(&body_with(2, 0))), "hand missing");
    assert!(holds_item(&limb_states(&body_with(3, 0))), "a wooden hand holds");
    assert!(holds_item(&limb_states(&body_with(5, 0))));
    // The left arm does not matter: only the working hand holds.
    let mut b = Body::new();
    set(&mut b, Kind::Arm, L, State::Missing);
    assert!(holds_item(&limb_states(&b)));
}

#[test]
fn wire_roundtrip_and_old_clients() {
    for a in 0..ARMS.len() {
        for l in 0..LEGS.len() {
            let sig = limb_states(&body_with(a, l));
            let bytes = encode(&sig);
            assert_eq!(bytes.len(), SLOT_COUNT);
            assert_eq!(decode(&bytes), sig);
        }
    }
    assert_eq!(SLOT_COUNT, 17);
    assert!(decode(&[]).is_natural(), "an empty vector is all natural");
    // A shorter (older) vector reads natural past its end; unknown bytes read natural.
    let sig = decode(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(sig.slot(Kind::Arm, R), LimbState::Missing);
    assert_eq!(sig.slot(Kind::Nose, Side::Center), LimbState::Natural);
    assert!(decode(&[99; 17]).is_natural());
    assert_eq!(limb_states(&body_with(1, 0)).key(), "10100000000000000", "a missing arm takes the hand with it");
}

fn png_size(path: &std::path::Path) -> (u32, u32) {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n");
    (u32::from_be_bytes(b[16..20].try_into().unwrap()), u32::from_be_bytes(b[20..24].try_into().unwrap()))
}

#[test]
fn atlases_exist_and_every_uv_fits() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/textures/entity/citizen");
    for n in ["limbs", "limbs_gore", "limbs_glow"] {
        assert_eq!(png_size(&dir.join(format!("{n}.png"))), (64, 64), "{n}");
    }
    let mut ids = std::collections::HashSet::new();
    for p in parts() {
        assert!(ids.insert(p.id.clone()), "duplicate id {}", p.id);
        if let Some(on) = &p.on {
            assert!(ids.insert(on.clone()), "duplicate id {on}");
        }
        let [w, h, d] = p.size;
        assert!(p.uv[0] >= 0 && p.uv[1] >= 0, "{}", p.id);
        assert!(p.uv[0] as f32 + 2.0 * (d + w) <= 64.0 && p.uv[1] as f32 + d + h <= 64.0, "{} uv leaves the atlas", p.id);
        assert!(["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"].contains(&p.parent.as_str()), "{}", p.id);
        if let Some(w) = &p.with {
            assert!(parts().iter().any(|q| &q.id == w), "{}: {w}", p.id);
        }
    }
    // Every id the game can ask for exists in the table.
    for mode in [GoreMode::On, GoreMode::Off] {
        let mut b = Body::new();
        for (k, s) in [(Kind::Arm, R), (Kind::Arm, L), (Kind::Leg, R), (Kind::Leg, L), (Kind::Eye, R), (Kind::Eye, L), (Kind::Ear, R), (Kind::Ear, L), (Kind::Jaw, Side::Center), (Kind::Nose, Side::Center)] {
            set(&mut b, k, s, State::Missing);
        }
        let got = overlay_ids(&limb_states(&b), mode);
        assert!(got.len() >= 9, "{got:?}");
        assert!(got.iter().all(|i| ids.contains(*i)), "{got:?}");
    }
}

#[test]
fn the_clean_atlas_has_no_red_dominant_pixel() {
    // The raw (gore ON) atlas is exempt; the clean one must never read as blood. Checked by the generator too.
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/make_limbs.py");
    match std::process::Command::new("python3").arg("-I").arg(&script).arg("--check").output() {
        Ok(out) => assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout)),
        Err(e) => eprintln!("python3 not available ({e}); palette check skipped"),
    }
}

#[test]
fn body_look_never_reads_the_look_armour_for_clothing() {
    let src = include_str!("../body_look.rs");
    let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    assert!(!code.contains("Look.armour") && !code.contains("look.armour"));
}

#[test]
fn armour_hidden_parts_per_side() {
    let hidden = |arm: usize, leg: usize| armour_hidden_parts(&limb_states(&body_with(arm, leg)));
    assert_eq!(hidden(1, 0), vec![(1, "right_arm")], "missing right arm hides the chest right sleeve");
    assert_eq!(hidden(0, 3), vec![(2, "right_leg"), (3, "right_leg")], "a peg hides its leggings leg and boot");
    assert!(hidden(5, 5).is_empty(), "advanced limbs show armour");
    assert!(hidden(4, 4).is_empty(), "bionic limbs show armour");
    assert!(hidden(0, 0).is_empty());
    let mut b = Body::new();
    set(&mut b, Kind::Leg, L, State::Missing);
    set(&mut b, Kind::Leg, R, State::Missing);
    assert_eq!(armour_hidden_parts(&limb_states(&b)).len(), 4, "both legs gone hides both pairs and is harmless");
    let mut p = Body::new();
    set(&mut p, Kind::Leg, L, fitted("peg_leg"));
    assert_eq!(armour_hidden_parts(&limb_states(&p)), vec![(2, "left_leg"), (3, "left_leg")]);
}

#[test]
fn model_drop_only_without_both_legs() {
    let both = |l: fn(&mut Body), r: fn(&mut Body)| {
        let mut b = Body::new();
        l(&mut b);
        r(&mut b);
        model_drop(&b)
    };
    let miss_l: fn(&mut Body) = |b| set(b, Kind::Leg, L, State::Missing);
    let miss_r: fn(&mut Body) = |b| set(b, Kind::Leg, R, State::Missing);
    assert_eq!(both(miss_l, miss_r), FULL as f32, "both missing drops the leg height");
    assert_eq!(both(miss_r, |_| {}), 0.0, "one missing");
    assert_eq!(both(|b| set(b, Kind::Leg, L, fitted("peg_leg")), |b| set(b, Kind::Leg, R, fitted("peg_leg"))), 0.0, "both peg");
    assert_eq!(both(miss_l, |b| set(b, Kind::Leg, R, fitted("bionic_leg"))), 0.0, "missing plus bionic");
    assert_eq!(model_drop(&Body::new()), 0.0, "natural");
}
