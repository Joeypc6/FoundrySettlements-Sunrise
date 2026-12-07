//! H1-styles: the other styles' huts (`styles.json`, `foundry_blueprints/<style>/<building><level>.json`).

use crate::core::blueprint::Blueprint;
use serde_json::Value;
use std::path::PathBuf;

const FALLBACK: &str = "medievaloak";

fn dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_blueprints")
}

fn styles() -> serde_json::Map<String, Value> {
    let text = std::fs::read_to_string(dir().join("styles.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["styles"].as_object().unwrap().clone()
}

/// The building id -> levels of a style: the arrays of levels (`authors`, `desc`, ... are the style's own info).
fn buildings(style: &Value) -> Vec<(String, Vec<u64>)> {
    style
        .as_object()
        .unwrap()
        .iter()
        .filter_map(|(k, v)| v.as_array().and_then(|a| a.iter().map(|l| l.as_u64()).collect::<Option<Vec<u64>>>()).map(|l| (k.clone(), l)))
        .collect()
}

fn load(style: &str, id: &str, level: u64) -> Option<Blueprint> {
    let text = std::fs::read_to_string(dir().join(style).join(format!("{id}{level}.json"))).ok()?;
    Some(Blueprint::from_import(&format!("{id}_{level}"), style, &text).unwrap_or_else(|e| panic!("{style}/{id}{level}: {e}")))
}

/// What `engine::buildings::styled` does: the style's own file, else the fallback style's.
fn styled(style: &str, id: &str, level: u64) -> Option<Blueprint> {
    load(style, id, level).or_else(|| load(FALLBACK, id, level))
}

#[test]
fn every_style_with_h1_true_resolves_each_new_id_it_lists() {
    let styles = styles();
    assert_eq!(styles.len(), 23);
    let mut checked = 0;
    for (name, style) in &styles {
        if style["h1"] != Value::Bool(true) {
            continue;
        }
        for (id, levels) in buildings(style) {
            assert!(!levels.is_empty(), "{name}/{id}");
            for level in levels {
                let bp = styled(name, &id, level).unwrap_or_else(|| panic!("{name}/{id}{level} does not resolve"));
                assert!(!bp.parts.is_empty(), "{name}/{id}{level}");
                assert!(load(name, &id, level).is_some(), "{name}/{id}{level} is listed but its file is missing");
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn an_id_missing_in_a_style_falls_back_to_medievaloak() {
    let styles = styles();
    let oak = buildings(&styles[FALLBACK]);
    let mut found = 0;
    for (name, style) in &styles {
        if name == FALLBACK {
            continue;
        }
        let own = buildings(style);
        for (id, levels) in &oak {
            if own.iter().any(|(i, _)| i == id) {
                continue;
            }
            let level = levels[0];
            assert!(load(name, id, level).is_none(), "{name}/{id}{level} exists but is not listed");
            let bp = styled(name, id, level).unwrap_or_else(|| panic!("{name}: {id}{level} has no fallback"));
            assert_eq!(bp.style.as_deref(), Some(FALLBACK), "{name}/{id}{level}");
            found += 1;
        }
    }
    assert!(found > 0, "no style lacks an id medievaloak has");
}

#[test]
fn styles_json_has_authors_desc_icon_for_every_style() {
    let styles = styles();
    assert_eq!(styles.len(), 23);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/textures");
    for (name, style) in &styles {
        let authors = style["authors"].as_array().unwrap_or_else(|| panic!("{name}: authors"));
        assert!(!authors.is_empty() && authors.iter().all(|a| !a.as_str().unwrap_or("").is_empty()), "{name}: authors");
        assert!(!style["desc"].as_str().unwrap_or("").is_empty(), "{name}: desc");
        assert!(style["item"].as_str().unwrap_or("").contains(':'), "{name}: item");
        assert!(style["h1"].is_boolean(), "{name}: h1");
        let icon = style["icon"].as_str().unwrap_or_else(|| panic!("{name}: icon"));
        assert!(assets.join(icon).exists(), "{name}: {icon}");
    }
    assert_eq!(styles["medievaloak"]["authors"][0], "Carlansor");
    assert_eq!(styles["nordic"]["authors"][1], "John Reiher");
}

#[test]
fn no_h1_file_is_orphaned() {
    let styles = styles();
    let mut files = 0;
    for entry in std::fs::read_dir(dir()).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let style = entry.file_name().to_string_lossy().into_owned();
        let listed = buildings(styles.get(&style).unwrap_or_else(|| panic!("folder {style} is not in styles.json")));
        for f in std::fs::read_dir(entry.path()).unwrap() {
            let name = f.unwrap().file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json").unwrap_or_else(|| panic!("{style}/{name}"));
            let (id, level) = stem.split_at(stem.len() - 1);
            let level: u64 = level.parse().unwrap_or_else(|_| panic!("{style}/{name}"));
            assert!(listed.iter().any(|(i, l)| i == id && l.contains(&level)), "{style}/{name} is not listed in styles.json");
            files += 1;
        }
    }
    assert!(files > 1000);
}
