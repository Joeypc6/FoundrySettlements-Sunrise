use std::path::PathBuf;
use std::process::Command;

#[test]
fn shaped_power_models_have_no_overlapping_coplanar_faces() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/check_machine_models.py");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .arg("-I")
        .arg(&script)
        .output()
        .expect("Python is required to check the generated power models");
    assert!(
        output.status.success(),
        "machine model geometry checks failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Every face of a hut block names a texture its model has, and none points at a sheet the game no longer ships.
#[test]
fn hut_models_have_a_texture_on_every_face() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/models/block");
    let mut huts = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("hut_") {
            continue;
        }
        huts += 1;
        let model: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let empty = serde_json::Map::new();
        let textures = model["textures"].as_object().unwrap_or(&empty);
        for texture in textures.values().filter_map(|t| t.as_str()) {
            assert!(!texture.trim_start_matches("minecraft:").starts_with("models/"), "{name}: {texture}");
        }
        for face in model["elements"].as_array().into_iter().flatten().flat_map(|e| e["faces"].as_object().unwrap().values()) {
            let key = face["texture"].as_str().unwrap().trim_start_matches('#');
            assert!(textures.contains_key(key), "{name}: a face uses #{key}, which the model does not have");
        }
    }
    assert!(huts > 20, "found {huts} hut models");
}
