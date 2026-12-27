use super::build::{self, Targets};
use super::compose::{self, Cmd, Env, Target, compose};
use super::ids::{Act, Id, Link, MAX_ROW, MAX_SCROLL};
use super::layout::{self, TEXTURES};
use super::list::{ListGeom, ellipsize, wheel_rows};
use super::paper::{Pill, Tone};
use super::registry::{self, Window};
use super::roster::{CitizenRow, Citizens};
use super::{event_log, sheet, tutorial};
use super::view::*;
use crate::core::Line;
use crate::core::camp::Camp;
use crate::core::prison::{Kind as PKind, Order};
use crate::core::screens::{Click, Live, Screen};
use std::cell::RefCell;

/// A fixed-width font: 6 pixels a character.
fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lang(name: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(root().join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap()
}

// ---------------------------------------------------------------- sample views

fn event(day: u32, key: &str, name: &str) -> Txt {
    let what = Txt::Key { key: format!("ui.foundry_settlements.{key}"), args: vec![Txt::lit(name)] };
    Txt::Key { key: "ui.foundry_settlements.event_line".into(), args: vec![Txt::lit(day.to_string()), what] }
}

pub(crate) fn sample_overview() -> View {
    View {
        title: Txt::lit("Camp"),
        scroll: 0,
        manage: true,
        edit_perms: true,
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Overview(Overview {
            name: "Ironhold".into(),
            colonists: 7,
            cap: 8,
            mood: 24,
            fed: 81,
            food: 72,
            meals: 23,
            meal_target: 32,
            food_days: Some(3),
            beds: 6,
            researching: 2,
            spoiled: 3,
            studying: Some(("foundry/masonry".into(), 40)),
            guards: 2,
            threats: 1,
            events: vec![
                event(12, "event_threats", "1"),
                event(12, "event_joined", "Bo"),
                event(11, "event_built", "builder hut 1"),
                event(9, "event_died", "Alda"),
                event(8, "event_raid", "3"),
            ],
            abandoned: 0,
            away_hours: 0,
            season: Txt::from(crate::core::seasons::Calendar::at(17 * 24_000, 5).short()),
            rows: Vec::new(),
        }),
    }
}

fn job(key: &str) -> Txt {
    Txt::key(key)
}

pub(crate) fn sample_citizens(n: usize) -> View {
    let names = ["Alda", "Brannoch", "Cedrith", "Dunmore", "Eadwyn", "Fenwick", "Gwyneth", "Halvard", "Isolde", "Jorund", "Katla", "Leofric"];
    let jobs = ["work.foundry_settlements.build", "work.foundry_settlements.farm", "work.foundry_settlements.mine"];
    View {
        title: Txt::lit("Camp"),
        scroll: 0,
        manage: true,
        edit_perms: true,
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Citizens(Citizens::fitting(
            (0..n)
                .map(|i| CitizenRow {
                    name: format!("{} the {}", names[i % names.len()], i),
                    title: None,
                    job: job(jobs[i % jobs.len()]),
                    mood: [-60, -20, 5, 30, 70][i % 5],
                    health: Some((20 - (i as u16 % 7), 20)),
                    food: (90 - (i as u8 * 7) % 80),
                    state: Pill::new(Txt::key(&format!("ui.foundry_settlements.state_{}", ["working", "asleep", "hurt", "idle"][i % 4])), [Tone::Ink, Tone::Muted, Tone::Bad, Tone::Off][i % 4]).tip(Txt::lit("Hauling logs")),
                })
                .collect(),
        )),
    }
}

pub(crate) fn sample_permissions(can: bool) -> View {
    View {
        title: Txt::lit("Camp"),
        scroll: 0,
        manage: can,
        edit_perms: can,
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Permissions(Permissions {
            rank: 3,
            ranks: ["owner", "officer", "member", "friend", "visitor", "neutral", "hostile"].iter().map(|r| Txt::key(&format!("perm.rank.{r}"))).collect(),
            players: vec![("00000000000000000000000000a11ce5".into(), Txt::key("perm.rank.officer")), ("0000000000000000000000000000b0b0".into(), Txt::key("perm.rank.hostile"))],
            actions: ["access huts", "place huts", "break huts", "edit permissions", "manage huts", "place blocks", "break blocks", "rightclick block", "open container", "use scan tool", "receive messages", "hurt citizens", "teleport to colony", "pick up items"]
                .iter()
                .enumerate()
                .map(|(i, n)| PermRow { name: Txt::lit(*n), on: i % 3 != 0, enforced: i != 9 })
                .collect(),
        }),
    }
}

pub(crate) fn sample_prison(manage: bool) -> View {
    View {
        title: Txt::Key { key: "screen.foundry_settlements.prison_title".into(), args: vec![Txt::lit("Ironhold")] },
        scroll: 0,
        manage,
        edit_perms: false,
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Prison(vec![
            PrisonerRow { name: "Grimbold Vane".into(), faction: "Ashen Raiders".into(), guilty: true, resistance: 62, resistance_max: 80, mood: -45, fed: 70, order: 1 },
            PrisonerRow { name: "Wanda Pike".into(), faction: "Ironhold".into(), guilty: false, resistance: 0, resistance_max: 70, mood: 10, fed: 100, order: 0 },
            PrisonerRow { name: "Odo the Unreasonably Long-Named".into(), faction: "Pillagers of the Western Reach".into(), guilty: true, resistance: 90, resistance_max: 90, mood: -80, fed: 15, order: 3 },
            PrisonerRow { name: "Brisa".into(), faction: "Free Traders".into(), guilty: false, resistance: 30, resistance_max: 70, mood: 25, fed: 55, order: 2 },
            PrisonerRow { name: "Tormund".into(), faction: "Ashen Raiders".into(), guilty: true, resistance: 55, resistance_max: 80, mood: -5, fed: 40, order: 1 },
        ]),
    }
}

pub(crate) fn sample_arrest(n: usize) -> View {
    View {
        title: Txt::Key { key: "screen.foundry_settlements.arrest_title".into(), args: vec![Txt::lit("Ironhold")] },
        scroll: 0,
        manage: true,
        edit_perms: false,
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Arrest((0..n).map(|i| GuestRow { name: format!("Visitor {i}"), caravan: i % 2 == 0 }).collect()),
    }
}

fn all_samples() -> Vec<(&'static str, View)> {
    vec![
        ("overview", sample_overview()),
        ("citizens", sample_citizens(20)),
        ("citizens_empty", sample_citizens(0)),
        ("permissions", sample_permissions(true)),
        ("permissions_denied", sample_permissions(false)),
        ("prison", sample_prison(true)),
        ("prison_denied", sample_prison(false)),
        ("prison_empty", View { body: Body::Prison(vec![]), ..sample_prison(true) }),
        ("arrest", sample_arrest(12)),
        ("arrest_empty", sample_arrest(0)),
    ]
}

fn env<'a>(tr: &'a dyn Fn(&str) -> Option<String>, pointer: [f32; 2]) -> Env<'a> {
    Env { measure: &measure, tr, pointer, pressed: None }
}

// ---------------------------------------------------------------- view model

#[test]
fn every_view_survives_the_wire() {
    for (name, view) in all_samples() {
        let bytes = view.encode();
        assert!(bytes.len() < MAX_BYTES, "{name}: {} bytes", bytes.len());
        assert_eq!(View::decode(&bytes), Some(view), "{name}");
    }
}

#[test]
fn text_survives_the_wire_in_all_three_forms() {
    let t = Txt::Template { en: "%s and %s".into(), args: vec![Txt::lit("Ünïcode ✓"), Txt::Key { key: "k.a".into(), args: vec![Txt::lit("x")] }] };
    let mut v = sample_overview();
    v.title = t.clone();
    assert_eq!(View::decode(&v.encode()).unwrap().title, t);
    let tr = |k: &str| (k == "k.a").then(|| "A<%s>".to_owned());
    assert_eq!(t.render(&tr), "Ünïcode ✓ and A<x>");
    // A key the language lacks shows as the key; a missing argument stays as `%s`.
    assert_eq!(Txt::key("nope.key").render(&|_| None), "nope.key");
    assert_eq!(Txt::Template { en: "a %s b %s".into(), args: vec![Txt::lit("1")] }.render(&|_| None), "a 1 b %s");
}

#[test]
fn item_names_nested_in_a_stock_tooltip_survive_the_wire() {
    use super::paper::PaperView;
    let held = Txt::Key { key: "k.held".into(), args: vec![Txt::item("mymod:iron_gear")] };
    let tip = Txt::Template { en: "%s %s".into(), args: vec![Txt::Template { en: "%s".into(), args: vec![held] }, Txt::item("minecraft:stick")] };
    let row = super::sheet::goods_tip("minecraft:stick", Txt::item("minecraft:stick"), Txt::lit(""), Txt::lit("1"), Tone::Muted, Some(tip));
    let paper = PaperView { offer_base: 0, tab: 0, title: Txt::lit("t"), sub: Txt::lit(""), row_h: 18, rows: vec![row], back: true };
    let view = View { body: Body::Stock(paper), ..sample_overview() };
    assert_eq!(View::decode(&view.encode()), Some(view));
}

#[test]
fn a_core_line_becomes_the_matching_text() {
    let l = Line::new("k.x", "X %s").with("a");
    assert_eq!(Txt::from(&l), Txt::Key { key: "k.x".into(), args: vec![Txt::lit("a")] });
    assert_eq!(Txt::from(Line::lit("Bob")), Txt::lit("Bob"));
    let j = Line::joined(vec![Line::new("k.y", "Y"), Line::lit("z")], ", ");
    assert_eq!(Txt::from(&j).render(&|k| (k == "k.y").then(|| "Why".to_owned())), "Why, z");
}

#[test]
fn bad_bytes_are_refused_never_a_panic() {
    let good = sample_prison(true).encode();
    // Every truncation.
    for n in 0..good.len() {
        assert_eq!(View::decode(&good[..n]), None, "cut at {n}");
    }
    // Trailing bytes, another version, an unknown body tag.
    let mut more = good.clone();
    more.push(0);
    assert_eq!(View::decode(&more), None);
    for version in [VERSION - 1, VERSION + 1] {
        let mut other = good.clone();
        other[0] = version;
        assert_eq!(View::decode(&other), None, "version {version}");
    }
    assert_eq!(View::decode(&[]), None);
    // A row count that lies about what follows must not allocate or succeed.
    let mut w = super::wire::Writer::default();
    w.u8(VERSION);
    w.u8(0);
    w.str("t");
    w.u16(0);
    w.bool(true);
    w.bool(true);
    w.u8(3);
    w.u16(60_000);
    assert_eq!(View::decode(&w.buf), None);
    // Too big a payload.
    assert_eq!(View::decode(&vec![VERSION; MAX_BYTES + 1]), None);
    // Garbage in every position of a good view: decode answers (Some or None) without panicking.
    for i in 0..good.len() {
        let mut g = good.clone();
        g[i] ^= 0xFF;
        let _ = View::decode(&g);
    }
}

#[test]
fn a_deeply_nested_text_is_refused() {
    let mut t = Txt::lit("x");
    for _ in 0..12 {
        t = Txt::Key { key: "k".into(), args: vec![t] };
    }
    let mut v = sample_overview();
    v.title = t;
    assert_eq!(View::decode(&v.encode()), None);
}

// ---------------------------------------------------------------- ids

#[test]
fn ids_round_trip_and_stay_positive() {
    for act in Act::ALL {
        for (row, scroll, right) in [(0, 0, false), (7, 3, true), (MAX_ROW, MAX_SCROLL, true), (123, 1023, false)] {
            let id = Id { act, row, scroll, right };
            let raw = id.encode();
            assert!(raw >= 0, "{id:?}");
            assert_eq!(Id::decode(raw), Some(id));
        }
    }
    // Over-range parts are clamped, not wrapped into another action.
    let id = Id::new(Act::SheetTab, 9999).with_scroll(9999);
    let back = Id::decode(id.encode()).unwrap();
    assert_eq!((back.act, back.row, back.scroll), (Act::SheetTab, MAX_ROW, MAX_SCROLL));
}

#[test]
fn unknown_ids_are_refused() {
    assert_eq!(Id::decode(-1), None);
    assert_eq!(Id::decode(i32::MIN), None);
    assert_eq!(Id::decode(0), None, "action 0 is none");
    assert_eq!(Id::decode(0xFF << 12), None);
    assert_eq!(Id::decode(31 << 12), None, "reserved for other windows");
    for raw in [1, 13, 99, 200] {
        assert_eq!(Id::decode(raw << 12), None, "action {raw}");
    }
    // Numbered 2..12 (lane A, wire id 1 removed with the book), then lane C's block from 64: increasing, no duplicates.
    assert!(Act::ALL.windows(2).all(|w| (w[0] as u8) < (w[1] as u8)), "actions are numbered in increasing order");
    assert!(Act::ALL.iter().take(11).enumerate().all(|(i, a)| *a as u8 == i as u8 + 2), "lane A's actions are numbered 2..12 without gaps");
}

// ---------------------------------------------------------------- the id -> click map

pub(crate) fn camp() -> Camp {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    for k in 0..3u128 {
        camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
    }
    camp.add_prisoner(600, "P0", PKind::Raider, [5, 64, 5], 0);
    camp.add_prisoner(601, "P1", PKind::Barbarian, [6, 64, 5], 0);
    camp.trade.guests.push(crate::core::events::Guest { uuid: 7_000, name: "Wanda".into(), ..Default::default() });
    camp.permissions.set_rank(0xFEED, crate::core::permissions::Rank::Officer);
    camp
}

/// Every tab of the colony window and the page it opens; `None` for one with nothing to show.
pub(crate) fn colony_pages() -> Vec<(&'static registry::TabDef, Option<Screen>)> {
    let by_id = |tab| Some(Screen::Tab { window: Window::Colony, target: 0, tab_id: registry::id_of(tab) });
    vec![
        (&sheet::ROSTER, Some(Screen::Camp)),
        (&sheet::CITIZENS, Some(Screen::Citizens)),
        (&sheet::ORDERS, Some(Screen::Orders)),
        (&sheet::WORK_ORDERS, Some(Screen::WorkOrders(0))),
        (&sheet::STOCK, Some(Screen::Stock)),
        (&sheet::TRADE, Some(Screen::Trade)),
        (&sheet::BILLS, Some(Screen::Bills(None))),
        (&sheet::TONICS, Some(Screen::Tonics)),
        (&sheet::REQUESTS, Some(Screen::Requests)),
        (&sheet::RESEARCH, Some(Screen::Research)),
        (&sheet::ROOMS, Some(Screen::Rooms)),
        (&sheet::AREAS, Some(Screen::Areas)),
        (&sheet::PERMISSIONS, Some(Screen::Permissions(2))),
        (&sheet::WORK, Some(Screen::Work)),
        (&sheet::SCHEDULE, Some(Screen::SCHEDULE)),
        (&sheet::ASKS, Some(Screen::Asks)),
        (&sheet::PRISON, Some(Screen::Prison)),
        (&sheet::ACTIVITY, Some(Screen::Activity)),
        (&crate::core::animals::ui_tab::TAB, Some(Screen::Animals(0))),
        (&sheet::FACTIONS, Some(Screen::Factions { faction: 0, pane: 0 })),
        (&sheet::CARAVANS, Some(Screen::Caravans)),
        (&event_log::TAB, by_id(&event_log::TAB)),
        (&tutorial::TAB, by_id(&tutorial::TAB)),
        (&super::quests::TAB, by_id(&super::quests::TAB)),
        // Nothing to show: no console, no part of an ark, no infested place, no grid.
        (&super::comms::TAB, None),
        (&super::ark::TAB, None),
        (&sheet::INFESTATION, None),
        (&super::power_tab::TAB, None),
    ]
}

fn targets_of(camp: &Camp, screen: Screen) -> Targets {
    build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap().1
}

#[test]
fn every_button_id_maps_to_the_click_it_stands_for() {
    let camp = camp();
    let free: Vec<_> = camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| c.id).collect();
    let prisoners: Vec<_> = camp.colonists.iter().filter(|c| c.prisoner.is_some()).map(|c| c.id).collect();
    let r = |t: &Targets, act, row| build::resolve(t, Id::new(act, row));

    let hall = targets_of(&camp, Screen::Camp);
    let pages = colony_pages();
    for (tab, screen) in &pages {
        assert_eq!(r(&hall, Act::SheetTab, registry::slot(tab).into()), screen.map(Click::Open), "{}", tab.id);
    }
    assert_eq!(pages.len(), registry::tabs(Window::Colony).len(), "every tab is looked at");
    assert_eq!(r(&hall, Act::SheetTab, pages.len() as u16), None);
    assert_eq!(r(&hall, Act::Close, 0), Some(Click::Close));
    for link in Link::ALL {
        assert_eq!(r(&hall, Act::Link, link.row()), Some(Click::Open(link.screen())));
    }
    assert_eq!(r(&hall, Act::Link, Link::ALL.len() as u16), None);

    let citizens = targets_of(&camp, Screen::Citizens);
    assert_eq!(citizens.citizens, free);
    assert_eq!(r(&citizens, Act::OpenCitizen, 2), Some(Click::Open(Screen::Colonist(free[2]))));
    assert_eq!(r(&citizens, Act::OpenCitizen, 3), None, "the prisoners are not citizens");

    let perms = targets_of(&camp, Screen::Permissions(1));
    assert_eq!(perms.rank, 1);
    let shown: Vec<_> = (0..8).map(|row| r(&perms, Act::PermRank, row)).collect();
    let ids = [0, 1, 5, 2, 6, 3, 4].map(|id| Some(Click::Open(Screen::Permissions(id))));
    assert_eq!(shown[..7], ids, "owner, officer, member, ally, visitor, neutral, hostile");
    assert_eq!(shown[7], None);
    let toggles: Vec<_> = (0..64).map_while(|row| r(&perms, Act::PermToggle, row)).collect();
    assert_eq!(toggles[..2], [0, 2].map(|action| Click::PermToggle { rank: 1, action }), "the reserved slots are not listed");
    let Body::Permissions(page) = build::view(&camp, Screen::Permissions(1), camp.owner, &Default::default(), 0).unwrap().0.body else { panic!("the permissions page") };
    assert_eq!(page.actions.len(), toggles.len());
    assert!(page.actions.iter().all(|a| !format!("{:?}", a.name).contains("reserved")), "{:?}", page.actions);
    assert_eq!(r(&perms, Act::PermPlayer, 0), Some(Click::PermPlayer { player: 0xFEED }));
    assert_eq!(r(&perms, Act::PermPlayer, 1), None);

    let prison = targets_of(&camp, Screen::Prison);
    assert_eq!(prison.prisoners, prisoners);
    for (row, id) in prisoners.iter().enumerate() {
        for (k, o) in Order::ALL.into_iter().enumerate() {
            assert_eq!(r(&prison, Act::PrisonerOrder, (row * 4 + k) as u16), Some(Click::Order { id: *id, order: o }));
        }
        assert_eq!(r(&prison, Act::PrisonerOps, row as u16), Some(Click::Open(Screen::Operations(*id))));
    }
    assert_eq!(r(&prison, Act::PrisonerOrder, 8), None);
    assert_eq!(r(&prison, Act::PrisonerOps, 2), None);
    assert_eq!(r(&prison, Act::OpenArrest, 0), Some(Click::Open(Screen::Arrest)));
    assert_eq!(r(&prison, Act::Back, 0), Some(Click::Open(Screen::Camp)));

    let arrest = targets_of(&camp, Screen::Arrest);
    assert_eq!(r(&arrest, Act::ArrestGuest, 0), Some(Click::Arrest { name: "Wanda".into() }));
    assert_eq!(r(&arrest, Act::ArrestGuest, 1), None);
    assert_eq!(r(&arrest, Act::Back, 0), Some(Click::Open(Screen::Prison)));
}

#[test]
fn a_window_refuses_the_actions_of_other_windows() {
    let camp = camp();
    let hall = targets_of(&camp, Screen::Camp);
    let prison = targets_of(&camp, Screen::Prison);
    let arrest = targets_of(&camp, Screen::Arrest);
    let res = |t: &Targets, act, row| build::resolve(t, Id::new(act, row));
    // The overview has no list rows, orders or arrests; the arrest list has no orders.
    assert_eq!(res(&hall, Act::OpenCitizen, 0), None);
    assert_eq!(res(&hall, Act::PrisonerOrder, 0), None);
    assert_eq!(res(&hall, Act::ArrestGuest, 0), None);
    assert_eq!(res(&hall, Act::Cell, 0), None);
    assert_eq!(res(&prison, Act::Cell, 0), None);
    assert_eq!(res(&prison, Act::PermToggle, 0), None);
    assert_eq!(res(&prison, Act::ArrestGuest, 0), None);
    assert_eq!(res(&arrest, Act::PrisonerOrder, 0), None);
    assert_eq!(res(&arrest, Act::Link, 0), None);
    // A colony sheet with no rows takes only its side tabs and Close (Back needs the server's target).
    let stock = Targets { screen: Screen::Stock, citizens: vec![], prisoners: vec![], guests: vec![], players: vec![], rank: 0, rows: vec![], ext: Default::default() };
    for act in Act::ALL {
        assert_eq!(build::resolve(&stock, Id::new(act, 0)).is_some(), matches!(act, Act::SheetTab | Act::Close), "{act:?}");
    }
}

#[test]
fn the_window_view_is_built_for_the_viewer() {
    let mut camp = camp();
    let stranger = 0x5712A;
    let friend = 0xF41E7D;
    camp.permissions.set_rank(friend, crate::core::permissions::Rank::Friend);
    for (who, manage, edit) in [(camp.owner, true, true), (friend, false, false), (stranger, false, false)] {
        let (v, _) = build::view(&camp, Screen::Prison, who, &Live::default(), 0).unwrap();
        assert_eq!((v.manage, v.edit_perms), (manage, edit), "{who:x}");
    }
    assert!(build::is_window(Screen::Orders) && build::is_window(Screen::Stock) && build::is_window(Screen::Permissions(3)));
}

// ---------------------------------------------------------------- scroll math

fn geom(rows: usize) -> ListGeom {
    ListGeom::fixed([10.0, 20.0, 100.0, 50.0], 10.0, rows)
}

#[test]
fn the_list_window_follows_the_scroll() {
    let g = geom(12);
    assert_eq!((g.visible(), g.max_scroll()), (5, 7));
    assert_eq!(g.window(0), 0..5);
    assert_eq!(g.window(3), 3..8);
    assert_eq!(g.window(99), 7..12, "past the end clamps");
    assert_eq!(g.scrolled(2, 100), 7);
    assert_eq!(g.scrolled(2, -100), 0);
    assert_eq!(g.scrolled(0, 3), 3);
    // Fewer rows than fit: nothing scrolls.
    let few = geom(3);
    assert_eq!((few.max_scroll(), few.window(5)), (0, 0..3));
    assert_eq!(geom(0).window(0), 0..0);
}

#[test]
fn rows_are_found_where_they_are_drawn() {
    let g = geom(12);
    assert_eq!(g.row_rect(3, 3), Some([10.0, 20.0, 100.0, 10.0]));
    assert_eq!(g.row_rect(7, 3), Some([10.0, 60.0, 100.0, 10.0]));
    assert_eq!(g.row_rect(2, 3), None);
    assert_eq!(g.row_rect(8, 3), None);
    assert_eq!(g.row_at([50.0, 35.0], 3), Some(4));
    assert_eq!(g.row_at([50.0, 69.0], 3), Some(7));
    assert_eq!(g.row_at([50.0, 70.0], 3), None, "below the list");
    assert_eq!(g.row_at([5.0, 35.0], 3), None, "left of the list");
    assert_eq!(geom(2).row_at([50.0, 65.0], 0), None, "past the last row");
}

#[test]
fn the_scrollbar_thumb_tracks_the_scroll() {
    let g = geom(10);
    let track = [0.0, 0.0, 6.0, 100.0];
    let top = g.thumb(track, 0);
    let end = g.thumb(track, g.max_scroll());
    assert_eq!(top[1], 0.0);
    assert!((end[1] + end[3] - 100.0).abs() < 0.01, "{end:?}");
    assert!((top[3] - 50.0).abs() < 0.01, "half of the rows are visible: {top:?}");
    assert!(g.thumb(track, 2)[1] > top[1] && g.thumb(track, 2)[1] < end[1]);
    assert_eq!(geom(3).thumb(track, 0), track, "everything visible: a full thumb");
    // A press on the track pages toward it; on the thumb it does nothing.
    assert_eq!(g.track_page(track, [3.0, 95.0], 0), 5);
    assert_eq!(g.track_page(track, [3.0, 2.0], 5), -5);
    assert_eq!(g.track_page(track, [3.0, 10.0], 0), 0);
}

#[test]
fn the_wheel_moves_rows_and_is_bounded() {
    assert_eq!(wheel_rows(1.0), -1, "wheel up scrolls up");
    assert_eq!(wheel_rows(-1.0), 1);
    assert_eq!(wheel_rows(-2.5), 3);
    assert_eq!(wheel_rows(0.0), 0);
    assert_eq!(wheel_rows(f64::NAN), 0);
    assert_eq!(wheel_rows(-1.0e9), 8);
}

// ---------------------------------------------------------------- text

#[test]
fn text_is_cut_with_an_ellipsis_to_fit() {
    assert_eq!(ellipsize("short", 100.0, &measure), "short");
    assert_eq!(ellipsize("exactly", 42.0, &measure), "exactly");
    let cut = ellipsize("Odo the Unreasonably Long-Named", 90.0, &measure);
    assert!(cut.ends_with("..."), "{cut}");
    assert!(measure(&cut) <= 90.0, "{cut}");
    assert!(cut.starts_with("Odo the Unre"), "as much as fits: {cut}");
    // Never wider than asked, at every width; never panics on odd text.
    for w in 0..120 {
        for s in ["", "a", "Ünïcødé ✓✓✓✓✓✓✓✓", "a b c d e f g h i j", "                    "] {
            let out = ellipsize(s, w as f32, &measure);
            if measure(s) > w as f32 {
                assert!(measure(&out) <= w as f32 || out == "...", "{s:?} at {w}: {out:?}");
            } else {
                assert_eq!(out, s);
            }
        }
    }
    // A trailing space doesn't hang before the dots.
    assert_eq!(ellipsize("Odo the Long", 42.0, &measure), "Odo...");
}

// ---------------------------------------------------------------- compose

fn english() -> impl Fn(&str) -> Option<String> {
    let en = lang("en_us");
    move |k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned)
}

fn run(view: &View, scroll: usize, pointer: [f32; 2]) -> compose::Frame {
    let tr = english();
    compose(view, scroll, &env(&tr, pointer))
}

fn texts(f: &compose::Frame) -> Vec<String> {
    f.cmds.iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text.clone()) } else { None }).collect()
}

#[test]
fn the_citizens_list_shows_only_the_rows_in_the_window() {
    let view = sample_citizens(20);
    let f = run(&view, 0, [0.0, 0.0]);
    let names = texts(&f).into_iter().filter(|t| ["Alda", "Bran", "Cedr", "Dunm", "Eadw", "Fenw", "Gwyn", "Halv", "Isol", "Joru", "Katl", "Leof"].iter().any(|n| t.starts_with(n))).count();
    // Two cards to a line.
    let geom = f.list.unwrap().geom;
    assert_eq!(names, geom.visible() * 2);
    assert!(geom.visible() >= 5 && geom.max_scroll() == 10 - geom.visible(), "{geom:?}");
    // Scrolled a line down, the third colonist is first: a press on their card opens them and carries the scroll.
    let f = run(&view, 1, [0.0, 0.0]);
    let list = &f.list.as_ref().unwrap().geom;
    let first = list.row_rect(1, 1).unwrap();
    for (x, n) in [(20.0, 2), (first[2] - 20.0, 3)] {
        let hit = f.hit_at([first[0] + x, first[1] + 14.0]).unwrap();
        assert_eq!(hit.target, Target::Send(Id::new(Act::OpenCitizen, n).with_scroll(1)));
        assert!(hit.enabled);
    }
    // Scrolling past the end clamps.
    assert_eq!(run(&view, 999, [0.0, 0.0]).scroll, geom.max_scroll());
    // Nothing is drawn outside the window.
    for c in &f.cmds {
        if let Cmd::Text { at, .. } = c {
            assert!(at[0] >= 0.0 && at[0] < f.size[0] && at[1] >= 0.0 && at[1] < f.size[1], "{c:?}");
        }
    }
}

#[test]
fn the_scrollbar_buttons_scroll_and_a_short_list_has_none() {
    let view = sample_citizens(20);
    let f = run(&view, 0, [0.0, 0.0]);
    assert!(f.hits.iter().any(|h| h.target == Target::Scroll(1) && h.enabled));
    assert!(f.hits.iter().any(|h| h.target == Target::Scroll(-1) && !h.enabled), "up is dead at the top");
    assert!(f.hits.iter().any(|h| h.target == Target::Track));
    let f = run(&sample_citizens(3), 0, [0.0, 0.0]);
    assert!(f.hits.iter().all(|h| !matches!(h.target, Target::Scroll(_) | Target::Track)));
}

#[test]
fn a_viewer_without_the_right_sees_disabled_buttons_that_send_nothing() {
    for (view, act) in [(sample_prison(false), Act::PrisonerOrder), (View { manage: false, ..sample_arrest(3) }, Act::ArrestGuest), (sample_permissions(false), Act::PermToggle)] {
        let f = run(&view, 0, [0.0, 0.0]);
        let mut seen = 0;
        for h in &f.hits {
            if let Target::Send(id) = h.target {
                if id.act == act {
                    seen += 1;
                    assert!(!h.enabled, "{act:?}");
                    assert!(h.tip.as_deref().is_some_and(|tip| tip.ends_with("Your rank may not do this.")), "{:?}", h.tip);
                }
            }
        }
        assert!(seen > 0, "{act:?}");
    }
    // The owner's are enabled.
    let f = run(&sample_prison(true), 0, [0.0, 0.0]);
    assert!(f.hits.iter().any(|h| matches!(h.target, Target::Send(i) if i.act == Act::PrisonerOrder) && h.enabled));
}

#[test]
fn the_pointer_hovers_and_the_pressed_button_shows_pressed() {
    let view = sample_prison(true);
    let plain = run(&view, 0, [0.0, 0.0]);
    let button = plain.hits.iter().find(|h| matches!(h.target, Target::Send(i) if i.act == Act::PrisonerOrder)).unwrap().rect;
    let at = [button[0] + 3.0, button[1] + 3.0];
    let hover = run(&view, 0, at);
    assert!(hover.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect, argb } if *rect == button && *argb == 0x30FFFFFF)), "hover lightens it");
    assert!(!plain.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect, argb } if *rect == button && *argb == 0x30FFFFFF)));
    // The tooltip names what the order does.
    assert!(hover.cmds.iter().any(|c| matches!(c, Cmd::Tooltip(l) if l[0].contains("resistance 0"))));
    let id = match plain.hit_at(at).unwrap().target {
        Target::Send(i) => i,
        t => panic!("{t:?}"),
    };
    let tr = english();
    let pressed = compose(&view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: Some(id.encode()) });
    assert!(pressed.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect, argb } if *rect == button && *argb == 0x30000000)));
}

#[test]
fn the_active_prison_order_is_marked_and_long_names_are_cut() {
    let f = run(&sample_prison(true), 0, [0.0, 0.0]);
    let list = &f.list.as_ref().unwrap().geom;
    let gold = f.cmds.iter().filter(|c| matches!(c, Cmd::Fill { argb: 0xFFB8860B, rect } if rect[1] >= list.rect[1])).count();
    let shown = list.visible().min(5);
    assert_eq!(gold, 4 * shown, "one frame (four edges) per listed prisoner: {gold}");
    let t = texts(&f);
    assert!(t.iter().any(|s| s.starts_with("Odo the") && s.ends_with("...")), "{t:?}");
    assert!(t.iter().any(|s| s == "Guilty") && t.iter().any(|s| s == "Innocent"));
    assert!(t.iter().any(|s| s == "Persuade"), "{t:?}");
}

#[test]
fn the_town_hall_tabs_open_their_pages() {
    let f = run(&sample_overview(), 0, [0.0, 0.0]);
    let tabs: Vec<(u16, [f32; 4])> = f.hits.iter().filter_map(|h| if let Target::Send(id) = h.target && id.act == Act::SheetTab { Some((id.row, h.rect)) } else { None }).collect();
    // The cards further down open pages too.
    let (rail, chips): (Vec<_>, Vec<_>) = tabs.into_iter().filter(|(_, rect)| rect[0] < 20.0 || rect[1] < 30.0).partition(|(_, rect)| rect[0] < 20.0);
    let slots = |tabs: &[(u16, [f32; 4])]| tabs.iter().map(|t| t.0).collect::<Vec<_>>();
    let of = |tabs: &[&registry::TabDef]| tabs.iter().map(|t| u16::from(registry::slot(t))).collect::<Vec<_>>();
    // Six places in the rail; the open one's pages stand by name in the header.
    assert_eq!(slots(&rail), of(&[&sheet::ROSTER, &sheet::CITIZENS, &sheet::ORDERS, &sheet::STOCK, &sheet::RESEARCH, &sheet::FACTIONS]));
    assert_eq!(slots(&chips), of(&[&sheet::ROSTER, &sheet::PERMISSIONS, &sheet::ACTIVITY, &event_log::TAB, &tutorial::TAB]));
    let people = rail[1].1;
    let hovered = run(&sample_overview(), 0, [people[0] + 5.0, people[1] + 5.0]);
    let tip = hovered.cmds.iter().find_map(|c| if let Cmd::Tooltip(lines) = c { Some(lines.join(" ")) } else { None }).expect("a hovered place says what is there");
    assert!(tip.starts_with("People ") && tip.contains("Citizens") && tip.contains("Prison"), "{tip}");
    // The prison and arrest windows also use the paper window.
    assert_eq!(run(&sample_prison(true), 0, [0.0, 0.0]).size, compose::size(Kind::Sheet));
}

#[test]
fn overview_numbers_show_and_missing_beds_show_red() {
    let view = sample_overview();
    let first = run(&view, 0, [0.0, 0.0]);
    let max = first.list.as_ref().unwrap().geom.max_scroll();
    let t: Vec<String> = (0..=max).flat_map(|scroll| texts(&run(&view, scroll, [0.0, 0.0]))).collect();
    for want in ["Ironhold", "7 / 8", "6 / 7", "Happy", "Masonry", "Spoiled: 3", "Recent events", "72% / 3 days", "Day 12: Bo joined", "Factions", "Enemies near: 1", "1 without a bed"] {
        assert!(t.iter().any(|s| s == want), "{want} in {t:?}");
    }
    // The figures and what is wrong show without scrolling.
    let at_once = texts(&first);
    for want in ["7 / 8", "6 / 7", "Happy", "72% / 3 days", "Enemies near: 1"] {
        assert!(at_once.iter().any(|s| s == want), "{want} in {at_once:?}");
    }
    assert!(first.cmds.iter().any(|c| matches!(c, Cmd::Text { text, argb, .. } if text == "6 / 7" && *argb == layout::BAD)));
    // Each figure explains itself under the pointer.
    let tips: Vec<&str> = first.hits.iter().filter_map(|h| h.tip.as_deref()).collect();
    for want in ["23", "2 guards, 1 hostile", "40"] {
        assert!(tips.iter().any(|s| s.contains(want)), "{want} in {tips:?}");
    }
}

/// Every texture a frame draws is a known file that ships, at the size `layout.rs` says.
#[test]
fn every_drawn_texture_exists_on_disk() {
    let dir = root().join("assets/foundry_settlements/textures/gui/window");
    for (name, view) in all_samples() {
        for scroll in [0, 4] {
            for c in &run(&view, scroll, [60.0, 100.0]).cmds {
                if let Cmd::Sprite { tex, .. } = c {
                    assert!(layout::texture_size(tex).is_some(), "{name}: {tex} is not in layout::TEXTURES");
                }
            }
        }
    }
    for (tex, [w, h]) in TEXTURES {
        let path = dir.join(format!("{tex}.png"));
        let png = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&png[1..4], b"PNG", "{tex}");
        let (pw, ph) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
        assert_eq!((pw as f32, ph as f32), (*w, *h), "{tex}'s size in layout.rs");
    }
}

/// Every key the windows can show exists in both languages, with the same arguments.
#[test]
fn every_window_text_exists_in_english_and_german() {
    let asked = RefCell::new(Vec::<String>::new());
    let tr = |k: &str| {
        asked.borrow_mut().push(k.to_owned());
        None
    };
    let mut collect = |view: &View| {
        let mut keys = vec![];
        view.title.keys(&mut keys);
        match &view.body {
            Body::Citizens(roster) => roster.rows.iter().for_each(|r| {
                r.shown_name().keys(&mut keys);
                r.job.keys(&mut keys)
            }),
            Body::Permissions(p) => p.ranks.iter().chain(p.players.iter().map(|x| &x.1)).for_each(|t| t.keys(&mut keys)),
            _ => {}
        }
        asked.borrow_mut().extend(keys);
        for (scroll, pointer) in [(0, [0.0, 0.0]), (0, [140.0, 90.0]), (2, [300.0, 120.0])] {
            let _ = compose(view, scroll, &env(&tr, pointer));
        }
    };
    for (_, view) in all_samples() {
        collect(&view);
    }
    // A real camp's views too (job names, mood words, ranks come from the core).
    let camp = camp();
    for screen in [Screen::Camp, Screen::Citizens, Screen::Permissions(0), Screen::Prison, Screen::Arrest] {
        collect(&build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0);
    }
    let (en, de) = (lang("en_us"), lang("de_de"));
    let mut keys = asked.into_inner();
    keys.retain(|k| k != compose::LANGUAGE_CODE && !k.contains(".minecraft."));
    keys.sort();
    keys.dedup();
    assert!(keys.len() > 40, "{} keys asked", keys.len());
    let mut same = vec![];
    for k in &keys {
        let e = en.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in en_us"));
        let d = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in de_de"));
        assert!(!e.is_empty() && !d.is_empty(), "{k}");
        assert_eq!(e.matches("%s").count(), d.matches("%s").count(), "{k}: the arguments differ between the languages");
        if e == d {
            same.push(k.clone());
        }
    }
    assert!(same.len() <= 8, "untranslated: {same:?}");
}

/// Nothing a window draws leaves the window.
#[test]
fn nothing_is_drawn_outside_the_window() {
    for (name, view) in all_samples() {
        for scroll in [0, 3, 99] {
            let f = run(&view, scroll, [100.0, 100.0]);
            for c in &f.cmds {
                let r = match c {
                    Cmd::Sprite { dst, .. } => *dst,
                    Cmd::Fill { rect, .. } => *rect,
                    Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                    Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                    Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                };
                assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= f.size[0] + 0.01 && r[1] + r[3] <= f.size[1] + 0.01, "{name}: {c:?} outside {:?}", f.size);
            }
        }
    }
}

// ---------------------------------------------------------------- the preview's source

/// Writes the commands of the sample windows for `tools/ui_preview.py` (run with `FOUNDRY_UI_DUMP=1`).
#[test]
fn dump_the_windows_for_the_preview() {
    let tr = english();
    let mut windows = vec![];
    // (name, view, scroll, pointer)
    let shots: Vec<(&str, View, usize, [f32; 2])> = vec![
        ("town_hall_overview", sample_overview(), 0, [0.0, 0.0]),
        ("town_hall_overview_food", sample_overview(), 0, [160.0, 94.0]),
        ("town_hall_citizens", sample_citizens(20), 3, [317.0, 112.0]),
        ("town_hall_permissions", sample_permissions(true), 0, [300.0, 80.0]),
        ("prison", sample_prison(true), 0, [60.0, 120.0]),
        ("arrest", sample_arrest(12), 2, [250.0, 70.0]),
    ];
    for (name, view, scroll, pointer) in shots {
        let f = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        let cmds: Vec<_> = f
            .cmds
            .iter()
            .map(crate::core::ui::paper_tests::cmd_json)
            .collect();
        windows.push(serde_json::json!({"name": name, "size": f.size, "pointer": pointer, "cmds": cmds}));
    }
    let out = serde_json::to_string_pretty(&serde_json::json!({"windows": windows, "font_px": 6.0})).unwrap();
    super::paper_tests::rewrite("tools/ui_preview_cmds.json", "FOUNDRY_UI_DUMP", &out);
}

#[test]
fn a_window_is_sized_by_its_kind() {
    for kind in [Kind::Hut, Kind::Body, Kind::Sheet] {
        assert_eq!(compose::size(kind), [420.0, 244.0]);
    }
}

#[test]
fn every_former_book_window_opens_as_paper_and_no_book_assets_remain() {
    let mut c = camp();
    c.factions.ensure(42, 50);
    let live = Live { roster: Some(crate::core::diplomacy::Roster::new(42)), ..Default::default() };
    let screens = [
        Screen::Camp,
        Screen::Citizens,
        Screen::Permissions(0),
        Screen::WorkOrders(0),
        Screen::Requests,
        Screen::Rooms,
        Screen::Research,
        Screen::Prison,
        Screen::Arrest,
        Screen::Factions { faction: 0, pane: 0 },
    ];
    let mut views: Vec<(String, View)> = screens
        .into_iter()
        .map(|s| (format!("{s:?}"), build::view(&c, s, c.owner, &live, 0).unwrap().0))
        .collect();
    views.push(("Factions(campless)".into(), super::factions::view_campless(&crate::core::diplomacy::Roster::new(42), &live.evolution, 0, 0, 0).0));
    let paper_size = compose::size(Kind::Sheet);
    for (name, view) in &views {
        assert_eq!(view.kind(), Kind::Sheet, "{name}");
        let f = run(view, 0, [0.0, 0.0]);
        assert_eq!(f.size, paper_size, "{name}");
        assert!(f.cmds.iter().any(|cmd| matches!(cmd, Cmd::Sprite { tex, .. } if tex == "builder_paper_wide2")), "{name}: missing paper sprite");
        for cmd in &f.cmds {
            if let Cmd::Sprite { tex, .. } = cmd {
                assert!(
                    tex != "townhall_book" && !tex.starts_with("bookmark_") && !tex.starts_with("red_wax_"),
                    "{name}: leftover book sprite {tex}"
                );
            }
        }
    }
    for (tex, _) in TEXTURES {
        assert!(
            *tex != "townhall_book" && !tex.starts_with("bookmark_") && !tex.starts_with("red_wax_"),
            "leftover book texture in layout::TEXTURES: {tex}"
        );
    }
    let dir = root().join("assets/foundry_settlements/textures/gui/window");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(
            name != "townhall_book.png" && !name.starts_with("bookmark_") && !name.starts_with("red_wax_"),
            "leftover book texture file on disk: {name}"
        );
    }
    assert_eq!(Id::decode(1 << 12), None, "removed Act::Tab wire id must not decode");
}

#[test]
fn battery_wire_round_trips_wide_charge_and_rejects_prior_formats() {
    use crate::core::power::VoltageTier;

    let stored = u64::from(u32::MAX) + 123;
    let capacity = u64::MAX - 9;
    let view = View {
        body: Body::BatteryBuffer(BatteryBufferView {
            tier: VoltageTier::Hv,
            slots: vec![Some((stored, capacity)), None, Some((0, capacity)), None],
            can_insert: true,
            can_extract: false,
        }),
        ..sample_overview()
    };
    let bytes = view.encode();
    assert_eq!(View::decode(&bytes), Some(view));
    assert_eq!(View::decode(&bytes[..bytes.len() - 1]), None);
    for prior in 1..VERSION {
        let mut old = bytes.clone();
        old[0] = prior;
        assert_eq!(View::decode(&old), None, "prior wire version {prior}");
    }

    let old_body = sample_overview();
    let mut old_bytes = old_body.encode();
    old_bytes[0] = VERSION - 1;
    assert_eq!(View::decode(&old_bytes), None);
    assert_eq!(View::decode(&old_body.encode()), Some(old_body));
}
