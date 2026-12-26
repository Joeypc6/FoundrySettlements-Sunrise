use std::collections::BTreeMap;

use super::{fill, Txt, MAX_RENDERED};

const EN_US: &str = include_str!("../../../assets/foundry_settlements/lang/en_us.json");
const DE_DE: &str = include_str!("../../../assets/foundry_settlements/lang/de_de.json");

fn no_tr(_: &str) -> Option<String> {
    None
}

fn run(template: &str, args: &[&str]) -> String {
    let args: Vec<Txt> = args.iter().map(|a| Txt::lit(*a)).collect();
    fill(template, &args, &no_tr)
}

#[test]
fn positional_reorders_and_repeats() {
    assert_eq!(run("%2$s %1$s", &["a", "b"]), "b a");
    assert_eq!(run("%1$s %1$s", &["a"]), "a a");
    assert_eq!(
        run("%8$s%1$s", &["1", "2", "3", "4", "5", "6", "7", "8"]),
        "81"
    );
    let many: Vec<String> = (1..=12).map(|i| i.to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(run("%12$s %10$s %01$s", &many), "12 10 1");
}

#[test]
fn sequential_counts_apart_from_positional() {
    assert_eq!(run("%2$s %s %s", &["a", "b"]), "b a b");
    assert_eq!(run("%s %1$s %s %s", &["a", "b"]), "a a b %s");
}

#[test]
fn missing_and_malformed_tokens_stay_literal() {
    for token in [
        "%3$s",
        "%99999999999999999999999999$s",
        "%0$s",
        "%$s",
        "%1$",
        "%1$d",
        "%+1$s",
        "%-1$s",
        "%1",
        "%1s",
        "%",
        "%d",
        "% s",
        "%é",
        "%١$s",
    ] {
        assert_eq!(run(token, &["a", "b"]), token, "{token}");
        assert_eq!(
            run(&format!("x{token}"), &["a", "b"]),
            format!("x{token}"),
            "{token}"
        );
    }
    assert_eq!(run("%s %s", &["a"]), "a %s");
    assert_eq!(run("%1$s", &[]), "%1$s");
}

#[test]
fn escaped_percent_is_not_a_token() {
    assert_eq!(run("%%1$s %%s %% %%%1$s", &["a"]), "%1$s %s % %a");
}

#[test]
fn text_around_tokens_may_be_any_script() {
    assert_eq!(
        run("تم حذف %1$s من %2$s", &["المخزن", "القرية"]),
        "تم حذف المخزن من القرية"
    );
    assert_eq!(run("تم حذف %2$s من %1$s", &["a", "b"]), "تم حذف b من a");
    assert_eq!(run("%1$s İstanbul'da", &["Ayşe"]), "Ayşe İstanbul'da");
    assert_eq!(run("ğ%sş%1$sı", &["ü"]), "ğüşüı");
}

#[test]
fn arguments_render_their_own_keys() {
    let tr = |key: &str| (key == "k").then(|| "<%2$s|%1$s>".to_owned());
    let inner = Txt::Key {
        key: "k".into(),
        args: vec![Txt::lit("a"), Txt::lit("b")],
    };
    assert_eq!(fill("%1$s%s", &[inner], &tr), "<b|a><b|a>");
}

#[test]
fn nested_repeats_stay_bounded() {
    let mut text = Txt::lit("é".repeat(200));
    for _ in 0..6 {
        text = Txt::Template {
            en: "%1$s".repeat(100),
            args: vec![text],
        };
    }
    let out = text.render(&no_tr);
    assert!(
        out.len() <= MAX_RENDERED && out.len() > MAX_RENDERED - 4,
        "{}",
        out.len()
    );
}

/// The sequential-only `fill` this replaced.
fn old_fill(template: &str, args: &[Txt], tr: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('s') {
            match args.next() {
                Some(a) => out.push_str(&a.render(tr)),
                None => out.push_str("%s"),
            }
            rest = after;
        } else {
            out.push('%');
            rest = rest.strip_prefix('%').unwrap_or(rest);
        }
    }
    out.push_str(rest);
    out
}

fn lang(json: &str) -> BTreeMap<String, String> {
    serde_json::from_str(json).unwrap()
}

#[test]
fn lang_strings_render_as_before() {
    let args: Vec<Txt> = (1..=8).map(|i| Txt::lit(format!("<{i}>"))).collect();
    let mut positional = Vec::new();
    for (locale, json) in [("en_us", EN_US), ("de_de", DE_DE)] {
        for (key, text) in lang(json) {
            let new = fill(&text, &args, &no_tr);
            if (1..=8).any(|i| text.contains(&format!("%{i}$s"))) {
                // The old `fill` left these tokens as they were; only the game itself filled them.
                let expected = (1..=8).fold(text.clone(), |t, i| {
                    t.replace(&format!("%{i}$s"), &format!("<{i}>"))
                })
                .replace("%%", "%");
                assert_eq!(new, expected, "{locale} {key}");
                if !key.starts_with("research.foundry_settlements.effect.") {
                    positional.push(format!("{locale} {key}"));
                }
            } else {
                assert_eq!(new, old_fill(&text, &args, &no_tr), "{locale} {key}");
            }
        }
    }
    assert_eq!(
        positional,
        [
            "en_us death.attack.foundry_settlements.creeper_burst",
            "en_us death.attack.foundry_settlements.defence_blast",
            "en_us death.attack.foundry_settlements.spike_trap",
            "en_us death.attack.foundry_settlements.static_surge",
            "en_us death.attack.foundry_settlements.turret_round",
            "en_us death.attack.foundry_settlements.turret_slug",
            "de_de death.attack.foundry_settlements.creeper_burst",
            "de_de death.attack.foundry_settlements.defence_blast",
            "de_de death.attack.foundry_settlements.spike_trap",
            "de_de death.attack.foundry_settlements.static_surge",
            "de_de death.attack.foundry_settlements.turret_round",
            "de_de death.attack.foundry_settlements.turret_slug",
            "de_de message.foundry_settlements.traveller_came",
        ]
    );
}

fn placeholders(text: &str) -> usize {
    text.split("%%")
        .map(|part| {
            part.matches("%s").count()
                + (1..=8)
                    .map(|i| part.matches(&format!("%{i}$s")).count())
                    .sum::<usize>()
        })
        .sum()
}

#[test]
fn de_has_the_placeholders_of_en() {
    let de = lang(DE_DE);
    let mismatches: Vec<String> = lang(EN_US)
        .into_iter()
        .filter_map(|(key, en)| match de.get(&key) {
            Some(text) if placeholders(text) == placeholders(&en) => None,
            Some(text) => Some(format!(
                "{key}: en {} de {}",
                placeholders(&en),
                placeholders(text)
            )),
            None => Some(format!("{key}: missing in de_de")),
        })
        .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn the_cap_cuts_on_a_char_boundary() {
    // One ASCII byte first makes the cap fall inside a two-byte character.
    let out = fill("x%1$s", &[Txt::lit("é".repeat(20_000))], &no_tr);
    assert_eq!(out.len(), MAX_RENDERED - 1);
    assert_eq!(out, format!("x{}", "é".repeat((MAX_RENDERED - 2) / 2)));
}

#[test]
fn nothing_is_appended_after_the_cap_cuts() {
    let out = fill(
        "x%1$s%2$s tail",
        &[Txt::lit("é".repeat(20_000)), Txt::lit("a")],
        &no_tr,
    );
    assert_eq!(out.len(), MAX_RENDERED - 1);
    assert!(out.ends_with('é'), "{:?}", &out[out.len() - 4..]);
}
