use super::build::{self, Targets};
use super::compose::{Cmd, Env, Frame, Target, compose};
use super::ids::{Act, Id};
use super::layout;
use super::paper::{Row, Rows, Tone};
use super::paper_tests::{built, camp, en, english, texts_of};
use super::registry::*;
use super::view::{Body, Txt, View};
use super::{body, hut, sheet};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn frame(view: &View) -> Frame {
    frame_at(view, 0)
}

fn frame_at(view: &View, scroll: usize) -> Frame {
    let tr = english();
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    compose(view, scroll, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None })
}

/// The presses of the rail (`true`) and of the header's chips: (which, slot, the hit). A card below them may open a page too.
fn tab_hits(view: &View) -> Vec<(bool, u16, [f32; 4])> {
    frame(view)
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Send(id) if matches!(id.act, Act::PaperTab | Act::SheetTab) && (h.rect[0] <= 6.0 || h.rect[1] < 30.0) => Some((h.rect[0] <= 6.0, id.row, h.rect)),
            _ => None,
        })
        .collect()
}

/// The rail's presses, top to bottom: (slot, the hit's top edge).
fn rail(view: &View) -> Vec<(u16, f32)> {
    tab_hits(view).into_iter().filter(|h| h.0).map(|(_, slot, rect)| (slot, rect[1])).collect()
}

/// The header's chips, left to right.
fn chips(view: &View) -> Vec<u16> {
    tab_hits(view).into_iter().filter(|h| !h.0).map(|(_, slot, _)| slot).collect()
}

const WINDOWS: [Window; 4] = [Window::Hut, Window::Body, Window::Colony, Window::Build];

#[test]
fn registered_tabs_have_unique_ids_and_the_page_their_window_needs() {
    let mut ids: Vec<&str> = TABS.iter().map(|t| t.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), TABS.len(), "two tabs share an id");
    for tab in TABS {
        match tab.window {
            Window::Hut | Window::Body => assert!(matches!(tab.page, Page::Rows { .. }), "{}", tab.id),
            Window::Build => assert!(matches!(tab.page, Page::Screen(_)), "{}", tab.id),
            Window::Colony => {}
        }
    }
    for window in WINDOWS {
        let mut orders: Vec<u16> = tabs(window).iter().map(|t| t.order).collect();
        orders.dedup();
        assert_eq!(orders.len(), tabs(window).len(), "{window:?}: two tabs share an order");
        assert!(tabs(window).len() <= 32, "{window:?}: the strip's mask has 32 bits");
    }
}

#[test]
fn the_town_hall_overview_takes_sections_and_carries_the_power_readout() {
    let (mut camp, ..) = camp();
    let overview = |camp: &crate::core::camp::Camp| {
        let (view, t) = build::view(camp, Screen::Camp, camp.owner, &Live::default(), 0).unwrap();
        assert_eq!(View::decode(&view.encode()), Some(view.clone()));
        let Body::Overview(o) = &view.body else { panic!("{:?}", view.body) };
        assert_eq!(t.rows.len(), o.rows.len());
        (o.rows.clone(), view, t)
    };
    assert!(overview(&camp).0.is_empty(), "no grid, no section");
    camp.rt.power.generation_eu = 100;
    camp.rt.power.demand_eu = 40;
    camp.rt.power.capacity_eu = 1000;
    let (rows, view, t) = overview(&camp);
    assert!(matches!(&rows[0], Row::Header(t) if en(t) == "Power"), "{rows:?}");
    assert!(rows[1..].iter().any(|r| matches!(r, Row::Tiles(tiles) if tiles.iter().any(|t| t.pct.is_some()))), "{rows:?}");
    let max = frame(&view).list.map_or(0, |l| l.geom.max_scroll());
    let frames: Vec<Frame> = (0..=max).map(|scroll| frame_at(&view, scroll)).collect();
    let drawn: Vec<&str> = frames.iter().flat_map(|f| &f.cmds).filter_map(|c| match c { Cmd::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
    assert!(drawn.iter().any(|s| s.contains("100")) && drawn.iter().any(|s| s.contains("40")), "{drawn:?}");
    assert_eq!(build::resolve(&t, Id::new(Act::SheetRow, 0)), None, "a header is no button");
    assert_eq!(build::resolve(&t, Id::new(Act::SheetRow, 99)), None);
}

#[test]
fn every_section_names_a_tab_that_builds_rows() {
    for section in SECTIONS {
        let tab = TABS.iter().find(|t| t.id == section.tab).unwrap_or_else(|| panic!("no tab {}", section.tab));
        match tab.page {
            Page::Rows { .. } => {}
            Page::Screen(screen) => assert!(tab.window == Window::Colony && (sheet::is_sheet(screen) || screen == Screen::Camp), "{}: its page takes no rows", tab.id),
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
    for group in Group::ALL {
        for (name, file) in [("en_us", &en), ("de_de", &de)] {
            assert!(file.get(group.title()).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "{} is not in {name}", group.title());
        }
    }
    // An icon with a namespace is an item, which the game draws: one of its own or one this mod ships.
    let item_ships = |space: &str, item: &str| match space {
        "minecraft" => !item.is_empty(),
        "foundry_settlements" => root().join(format!("assets/foundry_settlements/items/{item}.json")).is_file(),
        _ => false,
    };
    for (id, icon) in TABS.iter().map(|t| (t.id, t.icon)).chain(Group::ALL.iter().map(|g| (g.title(), g.icon()))) {
        let ships = icon.split_once(':').is_some_and(|(space, item)| item_ships(space, item)) || layout::texture_size(icon).is_some() && dir.join(format!("{icon}.png")).is_file();
        assert!(ships, "{id}: {icon}");
    }
}

#[test]
fn every_strip_fits_its_window() {
    let (camp, wp, worker) = camp();
    for screen in [Screen::Hut(wp), Screen::Colonist(worker), Screen::Stock, Screen::Work, Screen::Activity, Screen::Camp, Screen::Build(0)] {
        let view = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0;
        let f = frame(&view);
        let hits: Vec<_> = f.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if matches!(id.act, Act::PaperTab | Act::SheetTab))).map(|h| h.rect).collect();
        for (i, a) in hits.iter().enumerate() {
            for b in &hits[i + 1..] {
                let disjoint = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0]
                    || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
                assert!(disjoint, "{screen:?}: tabs overlap {a:?} and {b:?}");
            }
        }
        assert!(hits.iter().all(|r| r[1] >= 0.0 && r[1] + r[3] <= f.size[1]), "{screen:?}: {hits:?} outside {:?}", f.size);
        for cmd in &f.cmds {
            let Cmd::Sprite { tex, dst } = cmd else { continue };
            if tex.starts_with("tab_left_side") {
                assert!(dst[1] >= 0.0 && dst[1] + dst[3] <= f.size[1], "{screen:?}: {tex} {dst:?} outside {:?}", f.size);
            }
        }
    }
}

fn probe(window: Window, id: &'static str, order: u16) -> TabDef {
    TabDef::opens(window, id, "main", "screen.foundry_settlements.stock", order, Screen::Stock)
}

#[test]
fn the_strip_is_sorted_by_order_and_filtered_by_visible() {
    let (c, b, other) = (probe(Window::Colony, "c", 300), probe(Window::Colony, "b", 200).hidden(), probe(Window::Hut, "x", 1));
    let a = probe(Window::Colony, "a", 100);
    let sorted = ordered(&[&c, &other, &b, &a], Window::Colony);
    assert_eq!(sorted.iter().map(|t| t.id).collect::<Vec<_>>(), ["a", "b", "c"]);
    let (camp, ..) = camp();
    let live = Live::default();
    let ctx = TabCtx { camp: &camp, viewer: camp.owner, live: &live, subject: Subject::Colony };
    assert_eq!(hidden_of(&sorted, &ctx), 0b010);
}

#[test]
fn a_hidden_slot_is_neither_drawn_nor_pressed() {
    let (camp, wp, worker) = camp();
    for (screen, window, act) in [(Screen::Hut(wp), Window::Hut, Act::PaperTab), (Screen::Stock, Window::Colony, Act::SheetTab)] {
        let (mut view, mut t): (View, Targets) = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap();
        let shown = |view: &View| -> Vec<u16> {
            let nav = nav(window, view.hidden_tabs, &view.extra_tabs);
            assert_eq!(rail(view).iter().map(|h| h.0).collect::<Vec<_>>(), nav.iter().map(|g| u16::from(g.tabs[0].slot)).collect::<Vec<_>>(), "{window:?}");
            nav.iter().flat_map(|g| g.tabs.iter().map(|t| u16::from(t.slot))).collect()
        };
        let all = shown(&view);
        assert_eq!(all.len(), tabs(window).len() - view.hidden_tabs.count_ones() as usize, "{window:?}");
        let first = rail(&view)[0].1;
        view.hidden_tabs |= 0b10;
        t.ext.hidden_tabs |= 0b10;
        assert_eq!(shown(&view), all.iter().copied().filter(|slot| *slot != 1).collect::<Vec<_>>(), "{window:?}");
        assert!(!chips(&view).contains(&1), "{window:?}");
        // The entries below move up into the gap: the same first place, then even steps with no hole.
        let left = rail(&view);
        assert_eq!(left[0].1, first, "{window:?}");
        let step = left[1].1 - left[0].1;
        assert!(step > 0.0 && left.windows(2).all(|w| (w[1].1 - w[0].1 - step).abs() < 0.01), "{window:?}: {left:?}");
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
    assert_eq!(&shown[at[0] + 1..], ["No one rests here yet", "Undertakers bring the dead here."], "{shown:?}");
    assert!(!texts_of(&built(&camp, Screen::HutTab(wp, 1), &live).0).iter().any(|s| s == "Resting citizens"));
}

#[test]
fn tab_ids_are_unique_deterministic_and_round_trip() {
    let mut ids: Vec<TabId> = TABS.iter().map(|t| id_of(t)).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), TABS.len());
    for tab in TABS {
        let id = id_of(tab);
        assert_eq!(tab_id(tab.id), Some(id));
        assert_eq!(TabId::from_raw(id.raw()), id);
        assert_eq!(by_id(id).map(|d| d.id), Some(tab.id));
        assert_eq!(by_str(tab.id).map(|d| d.id), Some(tab.id));
    }
    assert!(by_id(TabId::from_raw(u16::MAX)).is_none());
    assert!(tab_id("foundry:missing").is_none());

    let (a, b, c) = (probe(Window::Colony, "foundry:colony/a", 300), probe(Window::Colony, "foundry:colony/b", 100), probe(Window::Hut, "foundry:hut/c", 200));
    let first = [&a, &b, &c];
    let second = [&c, &a, &b];
    for tab in [&a, &b, &c] {
        let id1 = id_of_in(&first, tab.id).expect("first");
        let id2 = id_of_in(&second, tab.id).expect("second");
        assert_eq!(id1, id2);
        assert_eq!(by_id_in(&first, id1).map(|d| d.id), Some(tab.id));
        assert_eq!(by_id_in(&second, id2).map(|d| d.id), Some(tab.id));
    }
}

#[test]
fn existing_screens_map_to_registered_tabs_and_open_via_screen_tab() {
    let (camp, wp, worker) = camp();
    let live = Live::default();
    assert_eq!(tab_of_screen(Screen::Hut(wp)).map(|t| t.id), Some(hut::HOME.id));
    assert_eq!(tab_of_screen(Screen::Colonist(worker)).map(|t| t.id), Some(body::OVERVIEW.id));

    let hut_tab = Screen::Tab { window: Window::Hut, target: wp, tab_id: id_of(&hut::BUILD) };
    assert_eq!(tab_id_of_screen(Screen::HutTab(wp, slot(&hut::BUILD))), Some(id_of(&hut::BUILD)));
    assert_eq!(tab_of_screen(hut_tab).map(|t| t.id), Some(hut::BUILD.id));
    let (v_old, _) = build::view(&camp, Screen::HutTab(wp, slot(&hut::BUILD)), camp.owner, &live, 0).unwrap();
    let (v_new, t_new) = build::view(&camp, hut_tab, camp.owner, &live, 0).unwrap();
    assert_eq!(v_new, v_old);
    assert_eq!(View::decode(&v_new.encode()), Some(v_new));
    assert_eq!(build::resolve(&t_new, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Orders)));
    assert_eq!(build::resolve(&t_new, Id::new(Act::Close, 0)), Some(Click::Close));

    let body_tab = Screen::Tab { window: Window::Body, target: worker.0, tab_id: id_of(&body::SKILLS) };
    assert_eq!(tab_id_of_screen(Screen::ColonistTab(worker, slot(&body::SKILLS))), Some(id_of(&body::SKILLS)));
    let (v_old, _) = build::view(&camp, Screen::ColonistTab(worker, slot(&body::SKILLS)), camp.owner, &live, 0).unwrap();
    let (v_new, t_new) = build::view(&camp, body_tab, camp.owner, &live, 0).unwrap();
    assert_eq!(v_new, v_old);
    assert_eq!(View::decode(&v_new.encode()), Some(v_new));
    assert_eq!(build::resolve(&t_new, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Citizens)));
    assert_eq!(build::resolve(&t_new, Id::new(Act::Close, 0)), Some(Click::Close));

    for existing in [Screen::Camp, Screen::Stock, Screen::Permissions(2), Screen::Build(0)] {
        let tab = tab_of_screen(existing).expect("registered");
        let via_id = Screen::Tab { window: tab.window, target: 0, tab_id: id_of(tab) };
        assert_eq!(canonical_screen(via_id), existing);
        let (v_old, _) = build::view(&camp, existing, camp.owner, &live, 0).unwrap();
        let (v_new, _) = build::view(&camp, via_id, camp.owner, &live, 0).unwrap();
        assert_eq!(v_new, v_old);
    }

    assert!(build::view(&camp, Screen::Tab { window: Window::Colony, target: 0, tab_id: TabId::from_raw(u16::MAX) }, camp.owner, &live, 0).is_none());
    assert!(build::view(&camp, Screen::Tab { window: Window::Colony, target: 0, tab_id: id_of(&hut::HOME) }, camp.owner, &live, 0).is_none());
    assert!(build::view(&camp, Screen::Tab { window: Window::Colony, target: 1, tab_id: id_of(&sheet::STOCK) }, camp.owner, &live, 0).is_none());
    assert!(build::view(&camp, Screen::Tab { window: Window::Hut, target: 99_999, tab_id: id_of(&hut::HOME) }, camp.owner, &live, 0).is_none());
    assert!(build::view(&camp, Screen::Tab { window: Window::Body, target: 99_999, tab_id: id_of(&body::OVERVIEW) }, camp.owner, &live, 0).is_none());
}

#[test]
fn colony_rows_tab_opens_renders_includes_sections_and_resolves_clicks() {
    let custom = TabDef::rows(Window::Colony, "foundry:colony/test_notes", "info", "screen.foundry_settlements.stock", 950, 18, |b, _| {
        say(b, "custom row");
        b.button(None, Txt::lit("open orders"), None, Click::Open(Screen::Orders), true, false);
    });
    let section = note(100, "foundry:colony/test_notes", Some("screen.foundry_settlements.stock"), |_| true, |b, _| say(b, "section row"));
    let defs = [&sheet::ROSTER, &sheet::STOCK, &custom];
    let custom_id = id_of_in(&defs, custom.id).expect("interned");
    let screen = Screen::Tab { window: Window::Colony, target: 0, tab_id: custom_id };

    assert_eq!(colony_tab_click_in(&defs, 0, 0, None), Some(Click::Open(Screen::Camp)));
    assert_eq!(colony_tab_click_in(&defs, 2, 0, None), Some(Click::Open(screen)));
    assert_eq!(colony_tab_click_in(&defs, 2, 1 << 2, None), None);

    let (camp, ..) = camp();
    let live = Live::default();
    let (view, targets) = sheet::tab_view_in(&defs, &[&section], &camp, screen, custom_id, camp.owner, &live, 0).expect("colony tab view");
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    let Body::Zones(ref paper) = view.body else { panic!("expected colony paper body") };
    assert_eq!(paper.tab, 2);
    assert_eq!(paper.row_h, 18);
    assert!(paper.back);
    assert_eq!(texts_of(paper), ["custom row", "open orders", "Stock", "section row"]);
    let drawn = frame(&view);
    assert!(drawn.cmds.iter().all(|c| match c {
        Cmd::Sprite { dst, .. } => dst[0] >= -0.01 && dst[1] >= -0.01 && dst[0] + dst[2] <= drawn.size[0] + 0.01 && dst[1] + dst[3] <= drawn.size[1] + 0.01,
        _ => true,
    }));
    assert_eq!(sheet::resolve(&targets, Id::new(Act::SheetRow, 1)), Some(Click::Open(Screen::Orders)));
    assert_eq!(sheet::resolve(&targets, Id::new(Act::SheetRow, 0)), None);
    assert_eq!(sheet::resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));
    assert_eq!(sheet::resolve(&targets, Id::new(Act::Close, 0)), Some(Click::Close));
}

fn rename(camp: &mut Camp, p: &Press) -> Option<Screen> {
    camp.name = format!("{} {} {} {}", p.player, p.code, p.arg, p.right);
    Some(Screen::Orders)
}

#[test]
fn a_custom_click_reaches_only_its_tabs_handler_and_needs_manage_huts() {
    let mine = TabDef::rows(Window::Colony, "foundry:colony/test_custom", "info", "screen.foundry_settlements.stock", 950, 18, |_, _| {}).on_click(rename);
    let mute = TabDef::rows(Window::Colony, "foundry:colony/test_mute", "info", "screen.foundry_settlements.stock", 960, 18, |_, _| {});
    let defs = [&mine, &mute];
    let (owner, other) = (id_of_in(&defs, mine.id).unwrap(), id_of_in(&defs, mute.id).unwrap());
    let on = |tab_id| Screen::Tab { window: Window::Colony, target: 0, tab_id };
    let at = |screen| Press { player: 7, screen, code: 2, arg: 3, right: true };
    let (mut camp, ..) = camp();
    let before = camp.name.clone();

    assert_eq!(press_in(&defs, &mut camp, owner, &at(on(other))), Some(on(other)));
    assert_eq!(press_in(&defs, &mut camp, other, &at(on(other))), Some(on(other)));
    assert_eq!(press_in(&defs, &mut camp, TabId::from_raw(u16::MAX), &at(on(owner))), Some(on(owner)));
    assert_eq!(camp.name, before);
    assert_eq!(press_in(&defs, &mut camp, owner, &at(on(owner))), Some(Screen::Orders));
    assert_eq!(camp.name, "7 2 3 true");

    let click = Click::Custom { owner, code: 2, arg: 3 };
    assert_eq!(crate::core::screens::click_needs(&click), Some(crate::core::permissions::Action::ManageHuts));
    let mut rows = Rows::new(&camp, camp.owner + 1);
    assert!(!rows.allowed(&click));
    rows.viewer = camp.owner;
    assert!(rows.allowed(&click));
}

#[test]
fn a_tabs_older_screen_forms_count_as_its_page() {
    let (_, wp, worker) = camp();
    for (tab, screen) in [
        (&sheet::STOCK, Screen::Stock),
        (&hut::HOME, Screen::Hut(wp)),
        (&hut::BUILD, Screen::HutTab(wp, slot(&hut::BUILD))),
        (&body::OVERVIEW, Screen::Colonist(worker)),
        (&body::SKILLS, Screen::ColonistTab(worker, slot(&body::SKILLS))),
    ] {
        assert!(on_page(TABS, tab.id, screen), "{}", tab.id);
        assert!(!on_page(TABS, sheet::ROSTER.id, screen), "{screen:?}");
    }
}
