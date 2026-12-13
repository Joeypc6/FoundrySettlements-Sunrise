//! Arabic draws each line right-to-left unless it starts with a Latin letter, so bare "a / b" and "+n" flip.

use super::compose::{self, Cmd, Env, compose};
use super::view::{Body, Txt};
use unicode_bidi::{Direction, Level, ParagraphBidiInfo, get_base_direction};

/// The engine's `Language.getVisualOrder` for a right-to-left language, without letter shaping.
fn visual(s: &str) -> String {
    let level = (get_base_direction(s) == Direction::Mixed).then(Level::rtl);
    let levels = ParagraphBidiInfo::new(s, level).reordered_levels_per_char(0..s.len());
    let chars: Vec<char> = s.chars().collect();
    ParagraphBidiInfo::reorder_visual(&levels).into_iter().map(|i| chars[i]).collect()
}

fn lang(json: &str) -> impl Fn(&str) -> Option<String> {
    let map: serde_json::Value = serde_json::from_str(json).unwrap();
    move |k| map.get(k).and_then(|v| v.as_str()).map(str::to_owned)
}

const EN: &str = include_str!("../../../assets/foundry_settlements/lang/en_us.json");
const DE: &str = include_str!("../../../assets/foundry_settlements/lang/de_de.json");
const TR: &str = include_str!("../../../assets/foundry_settlements/lang/tr_tr.json");
const AR: &str = include_str!("../../../assets/foundry_settlements/lang/ar_sa.json");

fn samples() -> [(Txt, &'static str); 4] {
    let training = Txt::Key { key: "screen.foundry_settlements.herd_training_values".into(), args: ["1", "2", "3", "4"].map(Txt::lit).to_vec() };
    [(Txt::ratio(3, 25), "3 / 25"), (Txt::signed("+5"), "+5"), (Txt::signed("-2"), "-2"), (training, "1 / 2 / 3 / 4")]
}

#[test]
fn left_to_right_locales_draw_numbers_as_before() {
    for json in [EN, DE, TR] {
        let tr = lang(json);
        for (text, want) in samples() {
            assert_eq!(text.render(&tr), want);
        }
        assert_eq!(Txt::signed("0").render(&tr), "0");
    }
}

#[test]
fn arabic_numbers_keep_their_logical_order() {
    let tr = lang(AR);
    let want = [("3 من 25", "25 نم 3"), ("زائد 5", "5 دئاز"), ("ناقص 2", "2 صقان"), ("1/2/3/4", "1/2/3/4")];
    for ((text, _), (logical, drawn)) in samples().into_iter().zip(want) {
        assert_eq!(text.render(&tr), logical);
        assert_eq!(visual(logical), drawn);
    }
    assert_eq!(visual("3 / 25"), "25 / 3", "the engine order this guards against");
    assert_eq!(visual("+5"), "5+", "the engine order this guards against");
}

#[test]
fn the_arabic_town_hall_counts_say_which_number_is_which() {
    let mut view = super::tests::sample_overview();
    let Body::Overview(o) = &mut view.body else { panic!("an overview") };
    (o.colonists, o.cap, o.beds) = (3, 25, 0);
    let tr = lang(AR);
    let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
    let frame: compose::Frame = compose(&view, 0, &env);
    let texts: Vec<&str> = frame.cmds.iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text.as_str()) } else { None }).collect();
    assert!(texts.contains(&"3 من 25") && texts.contains(&"0 من 3"), "{texts:?}");
}

/// Signed values, "a-b", "a/b" and "a / b" in any Arabic template draw in the order they are written.
#[test]
fn no_arabic_template_mirrors_a_value() {
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(AR).unwrap();
    let mut broken = Vec::new();
    for (key, value) in &map {
        let mut n = 30;
        let mut text = value.as_str().unwrap().replace("%%", "\u{1}");
        for hole in ["%s", "%1$s", "%2$s", "%3$s", "%4$s"] {
            while text.contains(hole) {
                n += 1;
                text = text.replacen(hole, &n.to_string(), 1);
            }
        }
        for line in text.replace('\u{1}', "%").split('\n') {
            let drawn = visual(line);
            broken.extend(values(line).into_iter().filter(|v| !drawn.contains(v)).map(|v| format!("{key}: {v}")));
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

fn values(line: &str) -> Vec<String> {
    let c: Vec<char> = line.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let sign = matches!(c[i], '+' | '-') && digit(i + 1) && (i == 0 || !c[i - 1].is_alphanumeric());
        if !sign && !digit(i) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        loop {
            if digit(end) {
                end += 1;
            } else if matches!(c.get(end), Some('-' | '/')) && digit(end + 1) {
                end += 2;
            } else if c.get(end..end + 3) == Some(&[' ', '/', ' ']) && digit(end + 3) {
                end += 4;
            } else {
                break;
            }
        }
        let value: String = c[i..end].iter().collect();
        if !value.chars().all(|x| x.is_ascii_digit()) {
            out.push(value);
        }
        i = end;
    }
    out
}
