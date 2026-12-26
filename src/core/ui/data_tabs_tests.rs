use super::build::{self, Targets};
use super::compose::{Env, Target, compose};
use super::data_tabs::{DataTabs, ICONS, MAX_PER_WINDOW, Stat};
use super::ids::{Act, Id};
use super::paper_tests::{camp, english, texts_of};
use super::registry::{self, TABS, TabId, Window};
use super::view::{Body, View};
use crate::core::screens::{Click, Live, Screen};

fn json(window: &str, order: u16, rows: &str) -> String {
    format!(r#"{{"window":"{window}","icon":"info","title":{{"literal":"Notes"}},"order":{order},"rows":[{rows}]}}"#)
}

const ROWS: &str = r#"{"source":"header","text":"screen.foundry_settlements.stock"},{"source":"text","text":{"literal":"hello"}},{"source":"stat","stat":"colonists"},{"source":"rule","rule":"raids_enabled"},{"source":"events"}"#;

fn load(files: &[(&str, String)]) -> (DataTabs, Vec<String>) {
    DataTabs::load(files.iter().map(|(id, json)| ((*id).to_owned(), json.clone())).collect())
}

fn live(window: &str, order: u16) -> Live {
    let (tabs, errors) = load(&[("pack:notes", json(window, order, ROWS))]);
    assert!(errors.is_empty(), "{errors:?}");
    Live { data_tabs: std::sync::Arc::new(tabs), ..Default::default() }
}

/// The rail's presses, top to bottom: (action, slot).
fn rail(view: &View) -> Vec<(Act, u16)> {
    let tr = english();
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    compose(view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None })
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Send(id) if matches!(id.act, Act::PaperTab | Act::SheetTab) && h.rect[0] < 20.0 => Some((id.act, id.row)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bad_file_is_rejected_and_the_rest_load() {
    let good = json("colony", 1, ROWS);
    let bad = [
        ("pack:icon", good.replace(r#""info""#, r#""nope""#)),
        ("pack:key", good.replace(r#"{"literal":"Notes"}"#, r#""Plain words""#)),
        ("pack:lang", good.replace(r#"{"literal":"Notes"}"#, r#""ui.foundry_settlements.not_there""#)),
        ("pack:window", good.replace(r#""colony""#, r#""build""#)),
        ("pack:rule", good.replace("raids_enabled", "no_such_rule")),
        ("pack:source", good.replace(r#""events""#, r#""secrets""#)),
    ];
    let mut files = vec![("pack:good", good.clone())];
    files.extend(bad);
    let (tabs, errors) = load(&files);
    assert_eq!(errors.len(), 6, "{errors:?}");
    assert_eq!(tabs.strip(Window::Colony).1, [TabId::data(0)]);
}

#[test]
fn ids_are_unique_capped_and_apart_from_the_registrys() {
    let files: Vec<(String, String)> = (0..=MAX_PER_WINDOW).map(|i| (format!("pack:{i}"), json("hut", 1, ""))).chain([("pack:0".to_owned(), json("colony", 1, ""))]).collect();
    let (tabs, errors) = DataTabs::load(files);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(tabs.strip(Window::Hut).1.len(), MAX_PER_WINDOW);
    assert!(TABS.iter().all(|t| registry::id_of(t).data_index().is_none()));
}

#[test]
fn a_data_tab_shows_in_its_window_opens_and_reads_its_sources() {
    let (camp, wp, worker) = camp();
    for (screen, name, window, target, act) in [
        (Screen::Stock, "colony", Window::Colony, 0, Act::SheetTab),
        (Screen::Hut(wp), "hut", Window::Hut, wp, Act::PaperTab),
        (Screen::Colonist(worker), "colonist", Window::Body, worker.0, Act::PaperTab),
    ] {
        let live = live(name, 1);
        let (view, t): (View, Targets) = build::view(&camp, screen, camp.owner, &live, 0).unwrap();
        let slot = registry::tabs(window).len() as u16;
        assert_eq!(rail(&view).last(), Some(&(act, slot)), "{name}: the datapack's tabs stand below the window's own");
        assert_eq!(View::decode(&view.encode()).as_ref(), Some(&view));
        let Some(Click::Open(opened)) = build::resolve(&t, Id::new(act, slot)) else { panic!("{name}: no tab click") };
        assert_eq!(opened, Screen::Tab { window, target, tab_id: TabId::data(0) });
        let (page, t) = build::view(&camp, opened, camp.owner, &live, 0).unwrap();
        let (Body::Zones(paper) | Body::Hut(paper) | Body::Colonist(paper)) = &page.body else { panic!("{name}: {:?}", page.body) };
        let shown = texts_of(paper);
        assert!(shown.iter().any(|s| s == "hello") && shown.iter().any(|s| s == "raids_enabled"), "{name}: {shown:?}");
        assert!(shown.iter().any(|s| s == "Colonists"), "{name}: {shown:?}");
        assert!(matches!((window, &page.body), (Window::Colony, Body::Zones(p)) | (Window::Hut, Body::Hut(p)) | (Window::Body, Body::Colonist(p)) if u16::from(p.tab) == slot), "{name}");
        assert_eq!(View::decode(&page.encode()).as_ref(), Some(&page));
        assert_eq!(build::resolve(&t, Id::new(act, slot)), Some(Click::Open(opened)));
        assert_eq!(build::resolve(&t, Id::new(act, slot + 1)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::Close, 0)), Some(Click::Close));
    }
}

#[test]
fn a_tab_gone_after_a_reload_has_no_window() {
    let (camp, ..) = camp();
    let screen = Screen::Tab { window: Window::Colony, target: 0, tab_id: TabId::data(0) };
    assert_eq!(build::view(&camp, screen, camp.owner, &Live::default(), 0), None);
}

#[test]
fn every_icon_ships_and_every_stat_label_is_translated() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements");
    for icon in ICONS {
        assert!(root.join(format!("textures/gui/window/{icon}.png")).is_file(), "{icon}");
    }
    for name in ["en_us", "de_de"] {
        let lang: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("lang/{name}.json"))).unwrap()).unwrap();
        for stat in Stat::ALL {
            assert!(lang.get(stat.label_key()).is_some(), "{name}: {}", stat.label_key());
        }
    }
}
