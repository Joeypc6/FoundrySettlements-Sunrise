//! `/foundry guide [page]`: the in-game guide as short, clickable chat pages (Back / Contents / Next run
//! the guide command). Every line is a lang key
//! (assets/foundry_settlements/lang), so the guide is translated with the rest of the mod.

/// Pages in reading order, with how many lines each has.
pub const PAGES: [(&str, usize); 67] = [
    ("start", 4),
    ("tutorial", 4),
    ("zones", 4),
    ("areas", 4),
    ("building", 5),
    ("build_orders", 4),
    ("professions", 4),
    ("hiring", 3),
    ("people", 6),
    ("pasts", 5),
    ("inspirations", 4),
    ("food", 7),
    ("gear", 3),
    ("bionics", 5),
    ("medicine", 6),
    ("tonics", 4),
    ("burns", 4),
    ("filth", 4),
    ("research", 3),
    ("sites", 3),
    ("events", 6),
    ("quests", 4),
    ("raids", 6),
    ("defences", 4),
    ("devices", 4),
    ("pvp", 5),
    ("captives", 6),
    ("villages", 5),
    ("animals", 5),
    ("taming", 4),
    ("butchering", 4),
    ("handler", 5),
    ("feeding", 5),
    ("mobrules", 4),
    ("modded", 4),
    ("bonding", 4),
    ("pens", 5),
    ("training", 5),
    ("allies", 5),
    ("hostile", 5),
    ("creepers", 5),
    ("volatile_oil", 5),
    ("animal_tab", 5),
    ("animal_window", 5),
    ("infestation", 4),
    ("hives", 5),
    ("clearing", 5),
    ("hive_jelly", 3),
    ("pack_animals", 5),
    ("pets", 5),
    ("wild_animals", 5),
    ("farm_extras", 5),
    ("the_dead", 5),
    ("night_visitors", 5),
    ("golems", 5),
    ("mob_events", 5),
    ("nether_trade", 5),
    ("illagers", 5),
    ("great_beasts", 5),
    ("caravans", 9),
    ("power", 4),
    ("lights", 4),
    ("network", 10),
    ("materials", 5),
    ("mine_building", 5),
    ("quarry", 5),
    ("ark", 5),
];

use mod_api::text::{TextClick, TextHover, TextStyle};
use mod_api::*;

/// A link: yellow, underlined, running `/foundry guide <page>` when clicked (the command shows on hover).
fn link(label: Text, page: &str) -> Text {
    let command = if page.is_empty() { "/foundry guide".to_owned() } else { format!("/foundry guide {page}") };
    let mut style = TextStyle::default();
    style.color = Some("yellow".into());
    style.underlined = Some(true);
    style.click = Some(TextClick::RunCommand(command.clone()));
    style.hover = Some(TextHover::Text(Box::new(Text::literal(command))));
    label.with_style(style)
}

/// A page title, gold and bold.
fn title(label: Text) -> Text {
    let mut style = TextStyle::default();
    style.color = Some("gold".into());
    style.bold = Some(true);
    Text::literal("== ").append(label).append(Text::literal(" ==")).with_style(style)
}

/// The lines of a guide page: a title, its lines, and where to go next.
pub fn page(name: &str) -> Vec<Text> {
    let key = |k: &str| format!("guide.foundry_settlements.{k}");
    let Some(i) = PAGES.iter().position(|p| p.0 == name) else {
        let names: Vec<&str> = PAGES.iter().map(|p| p.0).collect();
        return vec![Text::translate(key("unknown"), vec![Text::literal(names.join(", "))])];
    };
    let (name, lines) = PAGES[i];
    let mut out = vec![title(Text::translate(key(name), vec![]))];
    for n in 0..lines {
        out.push(Text::translate(key(&format!("{name}.{n}")), vec![]));
    }
    let mut nav = Text::literal("");
    if i > 0 {
        let prev = PAGES[i - 1].0;
        nav = nav.append(link(Text::translate(key("back"), vec![Text::translate(key(prev), vec![])]), prev)).append(Text::literal("  "));
    }
    nav = nav.append(link(Text::translate(key("contents"), vec![]), ""));
    if let Some(next) = PAGES.get(i + 1) {
        nav = nav.append(Text::literal("  ")).append(link(Text::translate(key("next"), vec![Text::translate(key(next.0), vec![])]), next.0));
    }
    out.push(nav);
    out
}

/// The contents page: every page and the command that opens it.
pub fn contents() -> Vec<Text> {
    let mut out = vec![title(Text::translate("guide.foundry_settlements.title", vec![]))];
    for (name, _) in PAGES {
        out.push(Text::literal("- ").append(link(Text::translate(format!("guide.foundry_settlements.{name}"), vec![]), name)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn existing_page_ids_keep_their_order() {
        let old = [
            "start",
            "zones",
            "building",
            "professions",
            "hiring",
            "people",
            "food",
            "gear",
            "bionics",
            "burns",
            "filth",
            "research",
            "sites",
            "raids",
            "captives",
            "villages",
        ];
        assert_eq!(
            PAGES.iter().map(|p| p.0).filter(|p| old.contains(p)).collect::<Vec<_>>(),
            old
        );
    }

    #[test]
    fn build_menu_pages_are_complete_in_every_locale() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json", "ar_sa.json", "tr_tr.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            for name in ["building", "build_orders"] {
                let lines = PAGES.iter().find(|p| p.0 == name).expect(name).1;
                assert!(map[format!("guide.foundry_settlements.{name}")].is_string(), "{lang} {name} title");
                for n in 0..lines {
                    assert!(map[format!("guide.foundry_settlements.{name}.{n}")].is_string(), "{lang} {name} line {n}");
                }
                assert!(map[format!("guide.foundry_settlements.{name}.{lines}")].is_null(), "{lang} {name} has an unlisted line");
            }
        }
    }

    #[test]
    fn medicine_guide_page_is_complete_in_every_locale() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        let lines = PAGES.iter().find(|p| p.0 == "medicine").expect("medicine page").1;
        for lang in ["en_us.json", "de_de.json", "ar_sa.json", "tr_tr.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.medicine"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.medicine.{n}")].is_string(), "{lang} line {n}");
            }
            assert!(map[format!("guide.foundry_settlements.medicine.{lines}")].is_null(), "{lang} has an unlisted line");
        }
    }

    #[test]
    fn events_guide_page_is_complete_and_names_real_rules_in_every_locale() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        let lines = PAGES.iter().find(|p| p.0 == "events").expect("events page").1;
        let rules = [
            ("events_enabled", "false"),
            ("events_difficulty", "hard"),
            ("events_min_gap_days", "3"),
            ("events_narrator", "rising"),
            ("events_threat_big", "false"),
            ("events_threat_small", "false"),
            ("events_good", "false"),
            ("events_neutral", "false"),
            ("events_weather", "false"),
        ];
        for lang in ["en_us.json", "de_de.json", "ar_sa.json", "tr_tr.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.events"].is_string(), "{lang} title");
            let text: String = (0..lines)
                .map(|n| map[format!("guide.foundry_settlements.events.{n}")].as_str().unwrap_or_else(|| panic!("{lang} line {n}")))
                .collect();
            assert!(map[format!("guide.foundry_settlements.events.{lines}")].is_null(), "{lang} has an unlisted line");
            for (key, value) in rules {
                assert!(crate::core::rules::Rules::default().set(key, value).is_ok(), "{key} is not a rule");
                assert!(text.contains(key), "{lang} does not name {key}");
            }
            for style in crate::core::narrator_styles::CHOICES {
                assert!(text.contains(style), "{lang} does not name {style}");
            }
        }
    }

    #[test]
    fn burns_guide_page_has_en_and_de_lines() {
        let lines = PAGES.iter().find(|p| p.0 == "burns").expect("burns page").1;
        assert!(lines >= 4);
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.burns"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.burns.{n}")].is_string(), "{lang} line {n}");
            }
        }
    }

    #[test]
    fn filth_guide_page_has_en_and_de_lines() {
        let lines = PAGES.iter().find(|p| p.0 == "filth").expect("filth page").1;
        assert!(lines >= 3);
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.filth"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.filth.{n}")].is_string(), "{lang} line {n}");
            }
        }
    }

    #[test]
    fn people_guide_page_has_en_and_de_lines() {
        let lines = PAGES.iter().find(|p| p.0 == "people").expect("people page").1;
        assert!(lines >= 5);
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.people"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.people.{n}")].is_string(), "{lang} line {n}");
            }
        }
    }

    #[test]
    fn food_guide_page_has_en_and_de_lines() {
        let lines = PAGES.iter().find(|p| p.0 == "food").expect("food page").1;
        assert!(lines >= 5);
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.food"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.food.{n}")].is_string(), "{lang} line {n}");
            }
        }
    }

    #[test]
    fn captives_guide_page_has_en_and_de_lines() {
        let lines = PAGES.iter().find(|p| p.0 == "captives").expect("captives page").1;
        assert!(lines >= 5);
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            assert!(map["guide.foundry_settlements.captives"].is_string(), "{lang} title");
            for n in 0..lines {
                assert!(map[format!("guide.foundry_settlements.captives.{n}")].is_string(), "{lang} line {n}");
            }
        }
    }

    #[test]
    fn later_animal_pages_have_every_line_in_every_locale() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json", "ar_sa.json", "tr_tr.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            for name in ["allies", "hostile", "creepers", "volatile_oil", "animal_tab", "animal_window", "pens", "training"] {
                let lines = PAGES.iter().find(|p| p.0 == name).expect(name).1;
                assert!(lines <= 5, "{name} is too long");
                assert!(map[format!("guide.foundry_settlements.{name}")].is_string(), "{lang} {name} title");
                for n in 0..lines {
                    assert!(map[format!("guide.foundry_settlements.{name}.{n}")].is_string(), "{lang} {name} line {n}");
                }
                assert!(map[format!("guide.foundry_settlements.{name}.{lines}")].is_null(), "{lang} {name} has an unlisted line");
            }
        }
    }

    #[test]
    fn infestation_and_mob_pages_have_every_line_in_every_locale() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang");
        for lang in ["en_us.json", "de_de.json", "ar_sa.json", "tr_tr.json"] {
            let map: Value = serde_json::from_str(&std::fs::read_to_string(root.join(lang)).unwrap()).unwrap();
            for name in ["infestation", "hives", "clearing", "hive_jelly", "pack_animals", "pets", "wild_animals", "farm_extras", "the_dead", "night_visitors", "golems", "mob_events", "nether_trade", "illagers", "great_beasts", "mine_building", "quarry", "lights", "pasts", "inspirations"] {
                let lines = PAGES.iter().find(|p| p.0 == name).expect(name).1;
                assert!(lines <= 5, "{name} is too long");
                assert!(map[format!("guide.foundry_settlements.{name}")].is_string(), "{lang} {name} title");
                for n in 0..lines {
                    assert!(map[format!("guide.foundry_settlements.{name}.{n}")].is_string(), "{lang} {name} line {n}");
                }
                assert!(map[format!("guide.foundry_settlements.{name}.{lines}")].is_null(), "{lang} {name} has an unlisted line");
            }
        }
    }
}
