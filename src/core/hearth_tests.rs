use super::*;
use serde_json::Value;

const FACINGS: [(&str, i64); 4] = [("north", 0), ("east", 90), ("south", 180), ("west", 270)];

fn asset(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements").join(rel)
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(asset(rel)).unwrap()).unwrap()
}

fn point(v: &Value) -> [f64; 3] {
    std::array::from_fn(|i| v[i].as_f64().unwrap())
}

fn inside(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| p[i] >= a[i].min(b[i]) - 1e-9 && p[i] <= a[i].max(b[i]) + 1e-9)
}

#[test]
fn flames_and_sparks_stay_in_the_cavity_and_smoke_leaves_the_top_for_every_facing() {
    for (facing, _) in FACINGS {
        let (lo, hi) = (turned(facing, CAVITY.0.map(|c| c / 16.0)), turned(facing, CAVITY.1.map(|c| c / 16.0)));
        for value in [0.0f32, 0.05, 0.15, 0.5, 0.999] {
            for puff in burn(facing, &mut || value).puffs {
                if puff.effect == Effect::Smoke {
                    assert!(puff.at[1] >= 1.0 && inside([puff.at[0], 0.0, puff.at[2]], [5.0 / 16.0, 0.0, 5.0 / 16.0], [11.0 / 16.0, 0.0, 11.0 / 16.0]), "{facing} {puff:?}");
                } else {
                    assert!(inside(puff.at, lo, hi), "{facing} {puff:?}");
                }
            }
        }
    }
}

#[test]
fn the_cavity_opens_on_the_facing_side() {
    let mouth = [0.5, 0.4, 0.0];
    assert_eq!(turned("north", mouth), [0.5, 0.4, 0.0]);
    assert_eq!(turned("east", mouth), [1.0, 0.4, 0.5]);
    assert_eq!(turned("south", mouth), [0.5, 0.4, 1.0]);
    assert_eq!(turned("west", mouth), [0.0, 0.4, 0.5]);
}

#[test]
fn sparks_and_crackles_are_occasional() {
    let quiet = burn("north", &mut || 0.5);
    assert!(quiet.crackle.is_none() && quiet.puffs.iter().all(|p| p.effect != Effect::Spark));
    let loud = burn("north", &mut || 0.05);
    assert!(loud.crackle.is_some() && loud.puffs.iter().any(|p| p.effect == Effect::Spark));
}

#[test]
fn the_blockstate_names_a_turned_model_for_every_facing_and_lit() {
    let states = json("blockstates/fireplace.json");
    let variants = states["variants"].as_object().unwrap();
    assert_eq!(variants.len(), 8);
    for (facing, y) in FACINGS {
        for (lit, model) in [("true", "fireplace"), ("false", "fireplace_off")] {
            let v = &variants[&format!("facing={facing},lit={lit}")];
            assert_eq!(v["model"], format!("foundry_settlements:block/{model}"));
            assert_eq!(v["y"].as_i64().unwrap_or(0), y);
        }
    }
}

#[test]
fn the_models_are_hollow_hearths_with_logs_and_only_the_lit_one_burns() {
    for (name, lit) in [("fireplace", true), ("fireplace_off", false)] {
        let model = json(&format!("models/block/{name}.json"));
        let textures = model["textures"].as_object().unwrap();
        for id in textures.values().filter_map(|t| t.as_str()?.strip_prefix("foundry_settlements:")) {
            assert!(asset(&format!("textures/{id}.png")).is_file(), "{name}: {id}");
        }
        let (mut logs, mut flames) = (0, 0);
        for e in model["elements"].as_array().unwrap() {
            let (from, to) = (point(&e["from"]), point(&e["to"]));
            let faces = e["faces"].as_object().unwrap();
            for f in faces.values() {
                assert!(textures.contains_key(f["texture"].as_str().unwrap().trim_start_matches('#')), "{name}: {f}");
            }
            let uses = |key: &str| faces.values().any(|f| f["texture"] == key);
            if uses("#fire") {
                flames += 1;
                assert_eq!(e["light_emission"], 15);
                assert!(inside(from, CAVITY.0, CAVITY.1) && inside(to, CAVITY.0, CAVITY.1));
            } else if uses("#log") && (0..3).all(|i| to[i] > from[i]) && inside(from, CAVITY.0, CAVITY.1) && inside(to, CAVITY.0, CAVITY.1) {
                logs += 1;
            } else {
                // Nothing else but the two small arch corners reaches into the opening.
                let overlaps = (0..3).all(|i| from[i] < CAVITY.1[i] && to[i] > CAVITY.0[i]);
                assert!(!overlaps || (from[1] == 11.0 && to[0] - from[0] == 1.0), "{name}: {e}");
            }
        }
        assert_eq!((logs, flames), (3, if lit { 2 } else { 0 }), "{name}");
    }
}
