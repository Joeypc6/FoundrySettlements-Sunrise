use super::build::{self, Targets};
use super::compose::{Cmd, Env, Frame, Target, compose};
use super::ids::{Act, Id};
use super::layout;
use super::paper::{Row, Rows, Tone};
use super::paper_tests::{built, camp, en, english, texts_of};
use super::registry::*;
use super::view::{Txt, View};
use super::{body, sheet};
use crate::core::screens::{Click, Live, Screen};

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn frame(view: &View) -> Frame {
    let tr = english();
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    compose(view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None })
}

/// The strip's presses, top to bottom: (action, slot, the hit's top edge).
fn strip(view: &View) -> Vec<(Act, u16, f32)> {
    frame(view)
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Send(id) if matches!(id.act, Act::Tab | Act::PaperTab | Act::SheetTab) => Some((id.act, id.row, h.rect[1])),
            _ => None,
        })
        .collect()
}

const WINDOWS: [Window; 4] = [Window::Hut, Window::Body, Window::Colony, Window::Hall];

#[test]
fn registered_tabs_have_unique_ids_and_the_page_their_window_needs() {
    let mut ids: Vec<&str> = TABS.iter().map(|t| t.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), TABS.len(), "two tabs share an id");
    for tab in TABS {
        let rows = matches!(tab.page, Page::Rows { .. });
        assert_eq!(rows, matches!(tab.window, Window::Hut | Window::Body), "{}", tab.id);
    }
    for window in WINDOWS {
        let mut orders: Vec<u16> = tabs(window).iter().map(|t| t.order).collect();
        orders.dedup();
        assert_eq!(orders.len(), tabs(window).len(), "{window:?}: two tabs share an order");
        assert!(tabs(window).len() <= 32, "{window:?}: the strip's mask has 32 bits");
    }
}

#[test]
fn every_section_names_a_tab_that_builds_rows() {
    for section in SECTIONS {
        let tab = TABS.iter().find(|t| t.id == section.tab).unwrap_or_else(|| panic!("no tab {}", section.tab));
        match tab.page {
            Page::Rows { .. } => {}
            Page::Screen(screen) => assert!(tab.window == Window::Colony && sheet::is_sheet(screen), "{}: its page takes no rows", tab.id),
        }
    }
}

#[test]
fn every_registered_name_is_in_english_and_german_and_every_icon_ships() {
    let lang = |name: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(root().join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap() };
    let (en, de) = (lang("en_us"), lang("de_de"));
    for key in TABS.iter().map(|t| t.title).chain(SECTIONS.iter().filter_map(|s| s.header)) {
        for (name, file) in [("en_us", &en), ("de_de", &de)] {
            assert!(file.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "{key} is not in {name}");
        }
    }
    let dir = root().join("assets/foundry_settlements/textures/gui/window");
    for tab in TABS {
        assert!(layout::texture_size(tab.icon).is_some() && dir.join(format!("{}.png", tab.icon)).is_file(), "{}: {}", tab.id, tab.icon);
    }
}

#[test]
fn every_strip_fits_its_window() {
    let (camp, wp, worker) = camp();
    for screen in [Screen::Hut(wp), Screen::Colonist(worker), Screen::Stock, Screen::Work, Screen::Activity, Screen::Camp] {
        let view = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0;
        let f = frame(&view);
        let hits: Vec<_> = f.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if matches!(id.act, Act::Tab | Act::PaperTab | Act::SheetTab))).map(|h| h.rect).collect();
        assert!(hits.windows(2).all(|p| p[0][1] + p[0][3] <= p[1][1]), "{screen:?}: tabs overlap {hits:?}");
        assert!(hits.iter().all(|r| r[1] >= 0.0 && r[1] + r[3] <= f.size[1]), "{screen:?}: {hits:?} outside {:?}", f.size);
        for cmd in &f.cmds {
            let Cmd::Sprite { tex, dst } = cmd else { continue };
            if ["tab_left_side", "bookmark_", "red_wax_"].iter().any(|p| tex.starts_with(p)) {
                assert!(dst[1] >= 0.0 && dst[1] + dst[3] <= f.size[1], "{screen:?}: {tex} {dst:?} outside {:?}", f.size);
            }
        }
    }
}

#[test]
fn the_town_hall_book_holds_all_its_ribbons() {
    let (camp, ..) = camp();
    let view = build::view(&camp, Screen::WorkOrders(0), camp.owner, &Live::default(), 0).unwrap().0;
    let ribbons = strip(&view);
    assert_eq!(ribbons.len(), tabs(Window::Hall).len());
    assert!(ribbons.iter().all(|r| r.2 + 18.0 <= layout::TAB_BOTTOM), "{ribbons:?}");
}

fn probe(window: Window, id: &'static str, order: u16) -> TabDef {
    TabDef::opens(window, id, "main", "screen.foundry_settlements.stock", order, Screen::Stock)
}

#[test]
fn the_strip_is_sorted_by_order_and_filtered_by_visible() {
    let (c, b, other) = (probe(Window::Hall, "c", 300), probe(Window::Hall, "b", 200).hidden(), probe(Window::Hut, "x", 1));
    let a = probe(Window::Hall, "a", 100);
    let sorted = ordered(&[&c, &other, &b, &a], Window::Hall);
    assert_eq!(sorted.iter().map(|t| t.id).collect::<Vec<_>>(), ["a", "b", "c"]);
    let (camp, ..) = camp();
    let live = Live::default();
    let ctx = TabCtx { camp: &camp, viewer: camp.owner, live: &live, subject: Subject::Colony };
    assert_eq!(hidden_of(&sorted, &ctx), 0b010);
}

#[test]
fn a_hidden_slot_is_neither_drawn_nor_pressed() {
    let (camp, wp, worker) = camp();
    for (screen, window, act) in [(Screen::Hut(wp), Window::Hut, Act::PaperTab), (Screen::Stock, Window::Colony, Act::SheetTab), (Screen::WorkOrders(0), Window::Hall, Act::Tab)] {
        let (mut view, mut t): (View, Targets) = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap();
        let all = strip(&view);
        assert_eq!(all.len(), tabs(window).len(), "{window:?}");
        view.hidden_tabs = 0b10;
        t.ext.hidden_tabs = 0b10;
        let left = strip(&view);
        assert_eq!(left.iter().map(|s| s.1).collect::<Vec<_>>(), all.iter().map(|s| s.1).filter(|slot| *slot != 1).collect::<Vec<_>>(), "{window:?}");
        // The tabs below move up into the gap.
        assert_eq!(left.iter().map(|s| s.2).collect::<Vec<_>>(), all[..all.len() - 1].iter().map(|s| s.2).collect::<Vec<_>>(), "{window:?}");
        assert_eq!(build::resolve(&t, Id::new(act, 1)), None, "{window:?}");
        assert!(build::resolve(&t, Id::new(act, 2)).is_some(), "{window:?}");
        assert_eq!(View::decode(&view.encode()), Some(view));
    }
    let (view, t) = build::view(&camp, Screen::Colonist(worker), camp.owner, &Live::default(), 0).unwrap();
    assert_eq!(view.hidden_tabs, 1 << slot(&body::CONFIRM));
    assert_eq!(t.ext.hidden_tabs, view.hidden_tabs);
}

const fn note(order: u16, tab: &'static str, header: Option<&'static str>, visible: Visible, build: Build) -> SectionDef {
    SectionDef { tab, order, header, visible, build }
}

fn say(b: &mut Rows, text: &str) {
    b.push(Row::text(Txt::lit(text), Tone::Ink));
}

#[test]
fn each_section_of_the_tab_appears_once_in_order() {
    let late = note(200, "t", None, |_| true, |b, _| say(b, "late"));
    let early = note(100, "t", Some("screen.foundry_settlements.stock"), |_| true, |b, _| say(b, "early"));
    let off = note(50, "t", Some("screen.foundry_settlements.stock"), |_| false, |b, _| say(b, "off"));
    let elsewhere = note(10, "u", None, |_| true, |b, _| say(b, "elsewhere"));
    let (camp, ..) = camp();
    let live = Live::default();
    let ctx = TabCtx { camp: &camp, viewer: camp.owner, live: &live, subject: Subject::Colony };
    let mut b = Rows::new(&camp, camp.owner);
    say(&mut b, "own");
    add_sections(&[&late, &elsewhere, &off, &early], "t", &mut b, &ctx);
    let shown: Vec<String> = b.rows.iter().map(|r| match r {
        Row::Header(t) => format!("# {}", en(t)),
        Row::Text { text, .. } => en(text),
        other => panic!("{other:?}"),
    }).collect();
    assert_eq!(shown, ["own", "# Stock", "early", "late"]);
    assert_eq!(b.clicks, vec![Click::Nothing; 4]);
}

#[test]
fn the_graveyards_section_follows_the_hut_pages_own_rows_once() {
    let (mut camp, wp, _) = camp();
    let live = Live::default();
    let plain = texts_of(&built(&camp, Screen::Hut(wp), &live).0);
    assert!(!plain.iter().any(|s| s == "Resting citizens"), "{plain:?}");
    camp.workplaces[0].building = "graveyard".into();
    let shown = texts_of(&built(&camp, Screen::Hut(wp), &live).0);
    let at: Vec<usize> = shown.iter().enumerate().filter(|(_, s)| *s == "Resting citizens").map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1, "{shown:?}");
    assert_eq!(&shown[at[0] + 1..], ["No one rests here yet"], "{shown:?}");
    assert!(!texts_of(&built(&camp, Screen::HutTab(wp, 1), &live).0).iter().any(|s| s == "Resting citizens"));
}
