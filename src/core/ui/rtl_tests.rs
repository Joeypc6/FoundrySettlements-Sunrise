//! Arabic draws each line right-to-left unless it starts with a Latin letter, so bare "a / b" and "+n" flip.

use super::compose::{self, Cmd, Env, compose};
use super::view::{Body, Txt, View};
use crate::core::Line;
use crate::core::camp::Camp;
use crate::core::icebox::{IceBox, IceKind};
use crate::core::traders::{self, Caravan};
use crate::core::garments::{Garment, GarmentKind, Material, Quality};
use crate::core::prison::{Kind, Order, Prisoner};
use crate::line;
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

/// Signed values and ranges or ratios such as "a-b", "a..b" and "a / b" in any Arabic template draw in the order they are written.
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
            } else if matches!(c.get(end), Some('-' | '/' | '–' | '~' | '→')) && digit(end + 1) {
                end += 2;
            } else if c.get(end..end + 2) == Some(&['.', '.']) && digit(end + 2) {
                end += 3;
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

pub(crate) fn arabic(line: &Line) -> String {
    Txt::from(line).render(&lang(AR))
}

fn drawn_texts(view: &View) -> Vec<String> {
    let tr = lang(AR);
    let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
    compose(view, 0, &env).cmds.into_iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text) } else { None }).collect()
}

fn cold_colonist() -> (Camp, usize) {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(1, "Alda", 0).unwrap();
    camp.colonists[0].apparel.dress(Garment::new(1, GarmentKind::Parka, Material::Wool, Quality::Normal));
    camp.colonists[0].mood = -40;
    (camp, 0)
}

#[test]
fn arabic_comfort_and_temperature_ranges_read_from_low_to_high() {
    let (mut camp, i) = cold_colonist();
    let (lo, hi) = crate::core::garments::comfort_range(camp.colonists[i].apparel.worn());
    assert!(lo < 0.0, "{lo}");
    let range = format!("من ناقص {:.0} إلى {hi:.0}", -lo);
    let comfort = arabic(&crate::core::exposure::lines(&camp.colonists[i])[0]);
    assert_eq!(comfort, format!("الراحة {range} °م"));
    camp.colonists[i].exposure.seen = Some(-12.5);
    let temp = arabic(&crate::core::exposure::lines(&camp.colonists[i])[0]);
    assert_eq!(temp, format!("الحرارة ناقص 12.5 °م (الراحة {range} °م)"));
    for line in [comfort, temp] {
        let drawn = visual(&line);
        // Right to left the low bound comes first, so it sits to the right of the high one.
        let high = drawn.find(&format!("{hi:.0}")).unwrap();
        assert!(high < drawn.find(&format!("{:.0}", -lo)).unwrap(), "{drawn}");
    }
}

#[test]
fn negative_values_from_code_are_said_in_words() {
    let (camp, i) = cold_colonist();
    let c = &camp.colonists[i];
    let sheet = crate::core::people::sheet_head(c, Line::lit("x"));
    assert!(arabic(&sheet).contains("(ناقص 40)"), "{}", arabic(&sheet));

    let mut faction = crate::core::factions::Faction::new(crate::core::factions::FactionKind::ALL[0], "Kin".into(), "Lee".into(), Vec::new());
    faction.goodwill = -40.0;
    let row = faction.list_line();
    assert!(arabic(&row).contains("ناقص 40"), "{}", arabic(&row));
    assert_eq!(Txt::from(&row).render(&lang(EN)).matches("goodwill -40").count(), 1);

    let p = Prisoner { id: 1, kind: Kind::Innocent, resistance: 1.0, order: Order::ALL[0], mood: -40, food: 0.5, cot: [0, 64, 0], break_in: 0.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false };
    let row = crate::core::jail::prisoner_line("Wren", p.mood, &p);
    assert!(arabic(&row).contains("ناقص 40"), "{}", arabic(&row));
}

#[test]
fn a_caravans_bad_goodwill_and_an_ice_box_below_zero_are_said_in_words() {
    let car = Caravan { kind: traders::Kind::Slaver, sky: false, name: "Oswin".into(), uuid: 9, arrived: 0, leaves: 1, purse: 5, offers: Vec::new(), captives: Vec::new(), spot: [0, 64, 0], edge: [9, 64, 0], departing: false, met: true, missing: 0, faction: 0, pack_animals: Vec::new() };
    let mut sender = crate::core::factions::Faction::new(crate::core::factions::FactionKind::ALL[0], "Kin".into(), "Lee".into(), Vec::new());
    sender.goodwill = -40.0;
    let row = arabic(&car.list_line(Some(&sender)));
    assert!(row.contains("ناقص 40"), "{row}");

    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.freezer.boxes.push(IceBox { pos: [1, 64, 1], kind: Some(IceKind::Packed), left: 100, queued: 0 });
    let cold = arabic(&crate::core::icebox::jade_lines(&camp, [1, 64, 1])[0]);
    assert!(cold.starts_with("بارد: ناقص 4 °م"), "{cold}");
}

#[test]
fn a_negative_room_beauty_is_said_in_words() {
    let texts = drawn_texts(&super::lane_c_tests::sample_rooms(9, Some(4), false));
    assert!(texts.iter().any(|t| t == "ناقص 4.0"), "{texts:?}");
    assert!(texts.iter().all(|t| !t.starts_with('-')), "{texts:?}");
}

const AT: [i32; 3] = [-12, 64, -300];

/// The holes of an English template that take a position: the index of the first and how many (3 is x y z, 2 is x z).
fn position_holes(key: &str, en: &str) -> Option<(usize, usize)> {
    let parts: Vec<&str> = en.split("%s").collect();
    let holes = parts.len() - 1;
    let joins = |i: usize| matches!(parts[i + 1], " " | ", " | " ~ ");
    let mut i = 0;
    while i < holes {
        let mut n = 1;
        while i + n < holes && joins(i + n - 1) {
            n += 1;
        }
        let lead = parts[i].trim_end_matches(['(', '[']);
        let named = matches!(key, "ui.foundry_settlements.social_quest_at" | "message.foundry_settlements.captive_marker_at");
        if n >= 3 && !parts[i + n].starts_with('/') {
            return Some((i, 3));
        }
        if n == 2 && parts[i + 1] != ", " && (named || lead.ends_with("at ") || lead.ends_with("Location: ")) {
            return Some((i, 2));
        }
        i += n;
    }
    None
}

/// A position template draws "X x Y y Z z" (or "X x Z z") left to right inside the Arabic line, ready for /tp.
#[test]
fn every_arabic_position_template_keeps_its_axes_in_order() {
    let english: serde_json::Map<String, serde_json::Value> = serde_json::from_str(EN).unwrap();
    let tr = lang(AR);
    let (mut seen, mut broken) = (0, Vec::new());
    for (key, en) in &english {
        let Some((first, n)) = position_holes(key, en.as_str().unwrap()) else { continue };
        seen += 1;
        for at in [AT, [5, -59, 300]] {
            let values = if n == 3 { at.to_vec() } else { vec![at[0], at[2]] };
            let mut args: Vec<Txt> = (0..en.as_str().unwrap().matches("%s").count()).map(|i| Txt::lit(format!("w{i}"))).collect();
            for (i, v) in values.iter().enumerate() {
                args[first + i] = Txt::lit(v.to_string());
            }
            let line = Txt::Key { key: key.clone(), args }.render(&tr);
            let drawn = visual(&line);
            let gap = if drawn.contains(" ~ ") { " ~ " } else { " " };
            let want = if n == 3 { format!("X {} Y {} Z {}", at[0], at[1], at[2]) } else { format!("X {}{gap}Z {}", at[0], at[2]) };
            if !drawn.contains(&want) {
                broken.push(format!("{key}: {line} => {drawn}"));
            }
        }
    }
    assert!(seen >= 35, "{seen} position templates");
    assert!(broken.is_empty(), "{} of {seen}:\n{}", broken.len(), broken.join("\n"));
}

/// Positions the code puts into a line as one argument, through the functions that do it.
#[test]
fn arabic_positions_built_in_code_keep_their_axes_in_order() {
    use crate::core::camp::{Zone, ZoneKind};
    use crate::core::claims::{Claim, founding};
    use crate::core::jobs::{Detail, Job, JobKey};
    let mut camp = Camp::new(1, "Test", AT);
    let mut lines: Vec<(&str, String)> = Vec::new();

    let job = Job { key: JobKey::Extinguish { pos: AT, hand: 0 }, at: AT, urgent: false, detail: Detail::Till };
    lines.push(("job", arabic(&crate::core::camp::describe(&job))));
    lines.push(("hive site", arabic(&crate::core::infest::clear::describe(&job))));
    let zone = crate::core::placement::PlacementError::RestrictedZone(AT).line();
    lines.push(("restricted zone", arabic(&zone)));
    let mut claim = Claim::of(&camp);
    claim.hall = Some(AT);
    lines.push(("second hall", arabic(&founding(&[claim], camp.owner, AT, &Default::default()).unwrap_err())));

    let (view, _) = super::build::reactivate_view(AT, "Clearwater", "story.foundry_settlements.abandoned_1", false, 0);
    lines.extend(drawn_texts(&view).into_iter().filter(|t| t.contains("300")).map(|t| ("abandoned town hall", t)));
    camp.zones.push(Zone::new(1, ZoneKind::Stockpile, AT, [5, 64, 300]));
    let live = crate::core::screens::Live { storage_access: vec![(AT, false)], ..Default::default() };
    for (name, screen) in [("zones window", crate::core::screens::Screen::Orders), ("storage access", crate::core::screens::Screen::StockStorage(0))] {
        let (view, _) = super::build::view(&camp, screen, camp.owner, &live, 0).unwrap();
        lines.extend(drawn_texts(&view).into_iter().filter(|t| t.contains("300")).map(|t| (name, t)));
    }

    let broken: Vec<String> = lines.iter().filter(|(_, l)| !visual(l).contains("X -12 Y 64 Z -300")).map(|(n, l)| format!("{n}: {l} => {}", visual(l))).collect();
    assert!(broken.is_empty(), "{} of {}:\n{}", broken.len(), lines.len(), broken.join("\n"));
}
