//! Translation keys: every key the code passes to `tr!`, `trx!` or `line!` must be in `en_us.json`,
//! and every key in `en_us.json` must also be in `de_de.json`. The scan reads the source files,
//! skips `//` comments and `#[cfg(test)]` items, and reports each missing key with where it is used.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

const EN: &str = include_str!("../../assets/foundry_settlements/lang/en_us.json");
const DE: &str = include_str!("../../assets/foundry_settlements/lang/de_de.json");
const MACROS: [&str; 3] = ["tr!(", "trx!(", "line!("];

/// Every translation of en_us.json; add tr_tr here as one `("tr_tr.json", include_str!(..)),` line.
const LOCALES: &[(&str, &str)] = &[
    ("de_de.json", DE),
    ("ar_sa.json", include_str!("../../assets/foundry_settlements/lang/ar_sa.json")),
    ("tr_tr.json", include_str!("../../assets/foundry_settlements/lang/tr_tr.json")),
];

/// Intentional placeholder differences from en_us as (locale file, key, reason).
const ALLOWED_PLACEHOLDER_DIFFERENCES: &[(&str, &str, &str)] = &[];

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                rs_files(&path, out);
            }
        } else if path.extension().is_some_and(|x| x == "rs") {
            // Test-only modules (`*tests.rs`) are not shipped code.
            if !path.file_name().unwrap().to_string_lossy().ends_with("tests.rs") {
                out.push(path);
            }
        }
    }
}

/// The source with `//` comment lines blanked and every `#[cfg(test)]` item removed.
fn shipped_code(src: &str) -> String {
    let mut text: String = src.lines().map(|l| if l.trim_start().starts_with("//") { "" } else { l }).collect::<Vec<_>>().join("\n");
    while let Some(at) = text.find("#[cfg(test)]") {
        let after = at + "#[cfg(test)]".len();
        let end = match text[after..].find(['{', ';']).map(|i| after + i) {
            None => text.len(),
            Some(i) if text.as_bytes()[i] == b';' => i + 1,
            Some(i) => {
                let mut depth = 0usize;
                let mut end = text.len();
                for (j, b) in text.bytes().enumerate().skip(i) {
                    match b {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = j + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                end
            }
        };
        text.replace_range(at..end, "");
    }
    text
}

/// A string literal starting at `s[0] == '"'`: its raw contents and the rest after the closing quote.
fn string_literal(s: &str) -> Option<(&str, &str)> {
    let body = s.strip_prefix('"')?;
    let mut escaped = false;
    for (i, c) in body.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some((&body[..i], &body[i + 1..])),
            _ => {}
        }
    }
    None
}

/// Key -> (english fallback, "file:line" of each use), for every macro call with a literal key.
fn keys_in_code() -> BTreeMap<String, (Option<String>, Vec<String>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rs_files(&root.join("src"), &mut files);
    files.sort();
    let mut keys: BTreeMap<String, (Option<String>, Vec<String>)> = BTreeMap::new();
    for file in files {
        let text = shipped_code(&std::fs::read_to_string(&file).unwrap());
        let shown = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        for mac in MACROS {
            for (at, _) in text.match_indices(mac) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                    continue;
                }
                let rest = text[at + mac.len()..].trim_start();
                let Some((key, after_key)) = string_literal(rest) else { continue };
                if key.is_empty() {
                    continue;
                }
                let fallback = after_key
                    .trim_start()
                    .strip_prefix(',')
                    .and_then(|s| string_literal(s.trim_start()))
                    .map(|(f, _)| f.to_string());
                let line = text[..at].matches('\n').count() + 1;
                let entry = keys.entry(key.to_string()).or_insert((fallback.clone(), Vec::new()));
                if entry.0.is_none() {
                    entry.0 = fallback;
                }
                entry.1.push(format!("{shown}:{line}"));
            }
        }
    }
    keys
}

/// The keys of a flat lang file, rejecting duplicates.
fn lang_keys(name: &str, raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    for line in raw.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                let key = rest[..end].to_string();
                assert!(seen.insert(key.clone()), "{name}: duplicate key `{key}`");
                keys.push(key);
            }
        }
    }
    let parsed: serde_json::Map<String, serde_json::Value> = serde_json::from_str(raw).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(parsed.len(), keys.len(), "{name}: key count differs from the parsed JSON");
    keys
}

#[test]
fn every_key_used_in_code_is_in_en_us() {
    let used = keys_in_code();
    assert!(used.len() > 500, "the scan found only {} keys; the scanner is broken", used.len());
    let en: HashSet<String> = lang_keys("en_us.json", EN).into_iter().collect();
    let missing: Vec<String> = used
        .iter()
        .filter(|(k, _)| !en.contains(*k))
        .map(|(k, (fallback, uses))| format!("  {k} = {:?} (used at {})", fallback.as_deref().unwrap_or(""), uses.join(", ")))
        .collect();
    assert!(missing.is_empty(), "{} key(s) used in code are missing from en_us.json:\n{}", missing.len(), missing.join("\n"));
}

#[test]
fn every_en_us_key_is_in_de_de() {
    let en = lang_keys("en_us.json", EN);
    let de: HashSet<String> = lang_keys("de_de.json", DE).into_iter().collect();
    let missing: Vec<&String> = en.iter().filter(|k| !de.contains(*k)).collect();
    assert!(missing.is_empty(), "{} key(s) in en_us.json are missing from de_de.json:\n{}", missing.len(), missing.iter().map(|k| format!("  {k}")).collect::<Vec<_>>().join("\n"));
}

/// Words that are the same in German and English (cognates, names), so a de_de value made only of
/// them (plus placeholders and punctuation) may equal its en_us value.
const SAME_IN_GERMAN: &[&str] = &[
    "Foundry", "Settlements", "Veteran", "neutral", "Neutral", "Mine", "Optimist", "Pessimist", "Psychopath",
    "Arm", "Hand", "Finger", "normal", "Gore", "In", "in", "x", "s", "Jarl", "Sand", "N", "S", "W", "SW", "NW", "Spawner", "Nest", "Guano", "Illager", "Piglins", "Golems", "Normal", "Winter",
    "Aaaiooooiooo", "Bachelor", "Gargamel", "Ivermectin", "Malaria", "Wimoweh", "Asthma", "Hunger",
];

#[test]
fn de_de_values_are_not_english_copies() {
    let en: serde_json::Map<String, serde_json::Value> = serde_json::from_str(EN).unwrap();
    let de: serde_json::Map<String, serde_json::Value> = serde_json::from_str(DE).unwrap();
    let copies: Vec<String> = en
        .iter()
        .filter_map(|(k, v)| {
            let (e, d) = (v.as_str()?, de.get(k)?.as_str()?);
            let foreign = e
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty())
                .any(|w| !SAME_IN_GERMAN.contains(&w));
            (e == d && foreign).then(|| format!("  {k} = {e:?}"))
        })
        .collect();
    assert!(copies.is_empty(), "{} de_de value(s) are untranslated English copies:\n{}", copies.len(), copies.join("\n"));
}

#[test]
fn lang_complete() {
    let en: serde_json::Map<String, serde_json::Value> = serde_json::from_str(EN).unwrap();
    let de: serde_json::Map<String, serde_json::Value> = serde_json::from_str(DE).unwrap();

    // Every code key is present in both en_us and de_de.
    for (k, _) in keys_in_code() {
        assert!(en.contains_key(&k), "en_us.json missing key used in code: {k}");
        assert!(de.contains_key(&k), "de_de.json missing key used in code: {k}");
    }

    // Every guide page (including "captives") has title + lines in both languages and is translated in de_de.
    for (name, lines) in crate::engine::guide_pages::PAGES {
        let title_key = format!("guide.foundry_settlements.{name}");
        let en_title = en.get(&title_key).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("en_us.json missing {title_key}"));
        let de_title = de.get(&title_key).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("de_de.json missing {title_key}"));
        assert_ne!(en_title, de_title, "de_de.json guide title is untranslated: {title_key}");
        for n in 0..lines {
            let line_key = format!("guide.foundry_settlements.{name}.{n}");
            let en_line = en.get(&line_key).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("en_us.json missing {line_key}"));
            let de_line = de.get(&line_key).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("de_de.json missing {line_key}"));
            assert_ne!(en_line, de_line, "de_de.json guide line is untranslated: {line_key}");
        }
    }

    // Every kidnap/captive/kin/social/letter/quest/birth/turned key in en_us.json is present and translated in de_de.json.
    let kidnap_tokens = [
        "captive", "kidnap", "ransom", "rumour", "letter_", "social_", "body_tab_social",
        "kin_", "quest_", "turned_", "home_colonist", "home_friend", "home_family", "home_lover",
        "rescued_from_captivity", "my_lover_died", "my_family_died", "broke_up", "child_", "birth_",
    ];
    let mut checked = 0usize;
    for (k, v) in &en {
        if !kidnap_tokens.iter().any(|t| k.contains(t)) {
            continue;
        }
        let Some(en_str) = v.as_str() else { continue };
        let de_str = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("de_de.json missing kidnap key: {k}"));
        let has_words = en_str
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .any(|w| !SAME_IN_GERMAN.contains(&w));
        if has_words {
            assert_ne!(en_str, de_str, "de_de.json kidnap key is untranslated English: {k} = {en_str:?}");
        }
        checked += 1;
    }
    assert!(checked >= 90, "expected >= 90 kidnap lang keys, checked only {checked}");
}

#[test]
fn every_locale_is_complete_and_clean() {
    let en: HashSet<String> = lang_keys("en_us.json", EN).into_iter().collect();
    let mut problems = Vec::new();
    for &(name, raw) in LOCALES {
        assert!(!raw.starts_with('\u{feff}'), "{name}: starts with a byte order mark");
        let keys: HashSet<String> = lang_keys(name, raw).into_iter().collect();
        problems.extend(en.difference(&keys).map(|k| format!("  {name}: missing key {k}")));
        problems.extend(keys.difference(&en).map(|k| format!("  {name}: extra key {k}")));
        let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(raw).unwrap();
        for (k, v) in &map {
            let Some(text) = v.as_str().filter(|s| !s.trim().is_empty()) else {
                problems.push(format!("  {name}: empty or non-string value for {k}"));
                continue;
            };
            // Bidi controls reorder what the player sees and hide what the file says.
            if text.chars().any(|c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
                problems.push(format!("  {name}: bidi control character in {k}"));
            }
        }
    }
    problems.sort();
    assert!(problems.is_empty(), "{} locale problem(s):\n{}", problems.len(), problems.join("\n"));
}

/// The argument numbers a template reads, sorted: `%N$s` is 1-based and leaves the `%s` counter alone.
fn placeholder_args(template: &str) -> Vec<usize> {
    let mut args = Vec::new();
    let mut next = 0;
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('%') {
            rest = after;
            continue;
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 && rest.starts_with('s') {
            next += 1;
            args.push(next);
        } else if digits > 0 && rest[digits..].starts_with("$s") {
            args.push(rest[..digits].parse().unwrap());
        }
    }
    args.sort_unstable();
    args
}

#[test]
fn an_animal_handler_is_named_as_a_person_in_every_language() {
    for (file, raw) in [("en_us.json", EN)].into_iter().chain(LOCALES.iter().copied()) {
        let map: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(map["work.foundry_settlements.ranch"], map["profession.foundry_settlements.animal_handler"], "{file}");
    }
}

#[test]
fn placeholder_args_follow_the_formatter_rules() {
    assert_ne!(placeholder_args("%1$s %1$s"), placeholder_args("%s %s"));
    assert_eq!(placeholder_args("%2$s %1$s"), placeholder_args("%s %s"));
    assert_eq!(placeholder_args("%2$s %s %s"), [1, 2, 2]);
    assert_eq!(placeholder_args("100%% %s"), [1]);
    assert_eq!(placeholder_args("%%s %%1$s"), Vec::<usize>::new());
}

#[test]
fn every_locale_uses_the_en_us_placeholders() {
    let en: serde_json::Map<String, serde_json::Value> = serde_json::from_str(EN).unwrap();
    let mut problems = Vec::new();
    let mut allowed_used = HashSet::new();
    for &(name, raw) in LOCALES {
        let other: serde_json::Map<String, serde_json::Value> = serde_json::from_str(raw).unwrap();
        for (k, v) in &en {
            let (Some(e), Some(t)) = (v.as_str(), other.get(k).and_then(|v| v.as_str())) else { continue };
            if placeholder_args(e) == placeholder_args(t) {
                continue;
            }
            if ALLOWED_PLACEHOLDER_DIFFERENCES.iter().any(|&(l, key, _)| l == name && key == k) {
                allowed_used.insert((name, k.as_str()));
            } else {
                problems.push(format!("  {name}: {k}: en_us {e:?} vs {t:?}"));
            }
        }
    }
    for &(l, key, reason) in ALLOWED_PLACEHOLDER_DIFFERENCES {
        if !allowed_used.contains(&(l, key)) {
            problems.push(format!("  stale allowlist entry: {l}: {key} ({reason})"));
        }
    }
    assert!(problems.is_empty(), "{} placeholder difference(s):\n{}", problems.len(), problems.join("\n"));
}
