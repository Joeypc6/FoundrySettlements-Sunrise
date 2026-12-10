use std::path::PathBuf;
use std::process::Command;

#[test]
fn shaped_power_models_have_no_overlapping_parts_or_duplicate_faces() {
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
