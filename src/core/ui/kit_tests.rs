//! The windows' shared parts across every page: the grouped navigation, cards, options, badges and empty states
//! (layout, wire form, presses and rights).

use super::build::{self, Targets};
use super::compose::{self, Env, Frame, Target};
use super::data_tabs::StripTab;
use super::ids::{Act, Id};
use super::no_cut_tests::{check_frame, check_layout, load_lang, mc_measure, rich_fixture, window_states};
use super::paper::{MAX_OPTIONS, MAX_PILLS, MAX_TILES, PaperView, Pill, Row, RowButton, Rows, Tile, Tone, placed};
use super::paper_tests::{control_at, id_at};
use super::registry::{self, Window};
use super::sheet_tests;
use super::view::{Body, Txt, View};
use crate::core::camp::Camp;
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen, may_click};

const LANGUAGES: [&str; 4] = ["en_us", "de_de", "tr_tr", "ar_sa"];
const FULL: [f32; 2] = [420.0, 244.0];
const SMALLEST: [f32; 2] = [320.0, 240.0];

fn frame_in(view: &View, scroll: usize, screen: [f32; 2], language: &str) -> Frame {
    let dict = load_lang(language);
    let tr = |k: &str| dict.get(k).cloned();
    compose::compose_at_sized(view, scroll, 0, screen, &Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None })
}

/// The tab presses of a frame: (slot, where it is), the rail's and the header's.
fn tabs_of(f: &Frame) -> [Vec<(u8, [f32; 4])>; 2] {
    let all = f.hits.iter().filter_map(|h| match h.target {
        Target::Send(id) if matches!(id.act, Act::PaperTab | Act::SheetTab) => Some((id.row as u8, h.rect)),
        _ => None,
    });
    // The overview's cards open pages too: they stand below the header.
    let (rail, chips) = all.filter(|(_, rect)| rect[0] <= 6.0 || rect[1] < 30.0).partition(|(_, rect)| rect[0] <= 6.0);
    [rail, chips]
}

/// The pages of two busy colonies: every hut and colonist tab, the town hall's pages and the sheets.
fn colonies() -> Vec<(Camp, Live, Vec<Screen>)> {
    let (camp, live, screens) = rich_fixture();
    let f = sheet_tests::fixture();
    let sheets = f.screens();
    let mut out = vec![(camp, live, screens), (f.camp, f.live, sheets), super::world_tests::fixture()];
    for (camp, _, _) in &mut out {
        for (player, rank) in [(501, Rank::Officer), (502, Rank::Member), (503, Rank::Friend), (504, Rank::Visitor)] {
            camp.permissions.set_rank(player, rank);
        }
    }
    out
}

/// The page of a paper window.
fn paper(view: &View) -> Option<&PaperView> {
    match &view.body {
        Body::Hut(p) | Body::Colonist(p) | Body::Build(p) | Body::Stock(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Activity(p) | Body::Letter(p) => Some(p),
        _ => None,
    }
}

/// The rows a page's clicks belong to.
pub(crate) fn rows_of(view: &View) -> &[Row] {
    match &view.body {
        Body::Overview(o) => &o.rows,
        _ => paper(view).map_or(&[], |p| &p.rows),
    }
}

// ---------------------------------------------------------------- navigation

#[test]
fn every_tab_is_at_most_two_presses_away() {
    let (camp, live, screens) = rich_fixture();
    for screen in screens {
        let Some((view, targets)) = build::view(&camp, screen, camp.owner, &live, 0) else { continue };
        let Some(window) = view.body.strip() else { continue };
        let act = if matches!(window, Window::Hut | Window::Body | Window::Build) { Act::PaperTab } else { Act::SheetTab };
        let groups = registry::nav(window, view.hidden_tabs, &view.extra_tabs);
        let [rail, chips] = tabs_of(&frame_in(&view, 0, FULL, "en_us"));
        // One press opens a group's first page, whose header then lists the group's other pages.
        assert_eq!(rail.iter().map(|t| t.0).collect::<Vec<_>>(), groups.iter().map(|g| g.tabs[0].slot).collect::<Vec<_>>(), "{screen:?}");
        let reached: usize = groups.iter().map(|g| g.tabs.len()).sum();
        assert_eq!(reached, registry::shown(window, view.hidden_tabs).count() + view.extra_tabs.len(), "{screen:?}: a tab without a place");
        for (slot, _) in rail.iter().chain(&chips) {
            assert!(matches!(build::resolve(&targets, Id::new(act, u16::from(*slot))), Some(Click::Open(_))), "{screen:?}: tab {slot}");
        }
    }
}

#[test]
fn the_navigation_keeps_its_size_and_fits_in_every_language() {
    for (name, view) in window_states() {
        for language in LANGUAGES {
            for screen in [FULL, SMALLEST] {
                if screen == SMALLEST && !compose::reflows(&view) {
                    continue;
                }
                let f = frame_in(&view, 0, screen, language);
                let [rail, chips] = tabs_of(&f);
                if matches!(view.body, Body::BuildPalette(_)) {
                    continue;
                }
                assert!(rail.iter().all(|(_, r)| r[3] >= 26.0), "{language} {name} {screen:?}: a rail entry shrank: {rail:?}");
                assert!(rail.windows(2).all(|w| w[0].1[1] + w[0].1[3] <= w[1].1[1]), "{language} {name} {screen:?}: {rail:?}");
                assert!(chips.windows(2).all(|w| w[0].1[0] + w[0].1[2] <= w[1].1[0]), "{language} {name} {screen:?}: {chips:?}");
                assert!(rail.iter().chain(&chips).all(|(_, r)| r[0] + r[2] <= f.size[0] && r[1] + r[3] <= f.size[1]), "{language} {name} {screen:?}");
            }
        }
    }
}

fn texts(f: &Frame) -> Vec<String> {
    f.cmds.iter().filter_map(|c| if let compose::Cmd::Text { text, .. } = c { Some(text.clone()) } else { None }).collect()
}

#[test]
fn a_title_that_only_ends_like_its_tab_is_still_drawn() {
    let (camp, live, _) = rich_fixture();
    let id = camp.tonic_policies.find("no_tonics").unwrap().id;
    let (view, _) = build::view(&camp, Screen::TonicPolicy(id), camp.owner, &live, 0).unwrap();
    let drawn = |view: &View| texts(&frame_in(view, 0, FULL, "en_us"));
    assert!(drawn(&view).iter().any(|t| t == "No Tonics"), "{:?}", drawn(&view));
    let (stock, _) = build::view(&camp, Screen::Stock, camp.owner, &live, 0).unwrap();
    assert!(!drawn(&stock).iter().any(|t| t.ends_with(" - stock")), "{:?}", drawn(&stock));
}

#[test]
fn the_capacities_of_a_body_are_named_in_full() {
    let (camp, live, _) = rich_fixture();
    let (view, _) = build::view(&camp, super::body::open(camp.colonists[0].id, &super::body::BODY), camp.owner, &live, 0).unwrap();
    for language in LANGUAGES {
        let name = load_lang(language)["ui.foundry_settlements.cap_consciousness"].clone();
        assert!((0..rows_of(&view).len()).any(|scroll| texts(&frame_in(&view, scroll, FULL, language)).contains(&name)), "{language}: {name} is cut");
    }
}

#[test]
fn more_tabs_never_shrink_the_rail() {
    let (camp, live, _) = rich_fixture();
    let (mut view, _) = build::view(&camp, Screen::Camp, camp.owner, &live, 0).unwrap();
    let [before, _] = tabs_of(&frame_in(&view, 0, FULL, "en_us"));
    view.extra_tabs = (0..4).map(|i| StripTab { icon: "stats".into(), title: Txt::lit(format!("Page {i}")), order: i }).collect();
    let [after, _] = tabs_of(&frame_in(&view, 0, FULL, "en_us"));
    // They share one entry, below the others, which stay where they were.
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(after[..before.len()], before);
}

#[test]
fn a_page_without_a_rail_takes_no_tab_press() {
    for (camp, live, screens) in colonies() {
        for screen in screens {
            let Some((view, targets)) = build::view(&camp, screen, camp.owner, &live, 0) else { continue };
            if view.body.strip().is_some() {
                continue;
            }
            for slot in 0..32 {
                for act in [Act::PaperTab, Act::SheetTab] {
                    assert_eq!(build::resolve(&targets, Id::new(act, slot)), None, "{screen:?}: tab {slot}");
                }
            }
        }
    }
}

// ---------------------------------------------------------------- layout

#[test]
fn the_pages_fit_in_turkish_and_arabic_too() {
    let mut failures = Vec::new();
    for language in ["tr_tr", "ar_sa"] {
        for (name, view) in window_states() {
            for screen in [FULL, SMALLEST] {
                if !compose::reflows(&view) {
                    continue;
                }
                let first = frame_in(&view, 0, screen, language);
                let max = first.list.as_ref().map_or(0, |l| l.geom.max_scroll());
                for scroll in (0..=max).step_by(4).chain([max]) {
                    let f = frame_in(&view, scroll, screen, language);
                    let label = format!("{language} {name} {screen:?} scroll={scroll}");
                    check_frame(&label, &f, &mut failures);
                    check_layout(&label, &f, &mut failures);
                }
            }
        }
    }
    failures.dedup();
    assert!(failures.is_empty(), "found {} layout issue(s):\n{}", failures.len(), failures.join("\n"));
}

/// A page of rows as the client draws it.
fn page(rows: Vec<Row>) -> View {
    let paper = PaperView { offer_base: 0, tab: super::sheet::NO_TAB, title: Txt::lit("Kit"), sub: Txt::lit(""), row_h: 20, rows, back: false };
    View { title: Txt::lit("Kit"), scroll: 0, manage: true, edit_perms: true, hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Letter(paper) }
}

fn option(label: &str, enabled: bool) -> RowButton {
    RowButton { label: Txt::lit(label), tip: Some(Txt::lit("why")), right: false, enabled, marked: false }
}

fn crowded() -> Vec<Row> {
    let tile = |i: usize| Tile { act: true, ..Tile::new("minecraft:bread", Txt::lit("Verpflegungsvorrat"), Txt::lit(format!("{}", 100_000 + i))).tone(Tone::Good).bar(140).tip(Txt::lit("tip")) };
    let mut rows: Vec<Row> = (1..=MAX_TILES).map(|n| Row::Tiles((0..n).map(tile).collect())).collect();
    for n in 0..=MAX_OPTIONS {
        let options = (0..n).map(|i| option(["Folgen", "Bleiben", "Freilassen"][i % 3], i % 2 == 0)).collect();
        rows.push(Row::Choice { icon: "minecraft:lead".into(), title: Txt::lit("Holzfällerhüttenerweiterung"), sub: Txt::lit("Benötigt Forschung: Steinmetzarbeit"), tone: Tone::Bad, options, tip: Some(Txt::lit("tip")) });
    }
    rows.push(Row::Pills((0..MAX_PILLS).map(|i| Pill::new(Txt::lit(format!("Verletzt {i}")), Tone::Bad).tip(Txt::lit("tip"))).collect()));
    rows.push(Row::Empty { icon: "minecraft:paper".into(), title: Txt::lit("Noch keine Aufträge"), hint: Txt::lit("Drücke Auftrag hinzufügen.") });
    rows
}

#[test]
fn full_rows_of_cards_and_options_stay_apart_and_answer_where_they_are_drawn() {
    let view = page(crowded());
    let mut failures = Vec::new();
    for screen in [FULL, SMALLEST] {
        let max = frame_in(&view, 0, screen, "de_de").list.expect("a list").geom.max_scroll();
        let mut pressed = std::collections::BTreeSet::new();
        for scroll in 0..=max {
            let f = frame_in(&view, scroll, screen, "de_de");
            let label = format!("{screen:?} scroll={scroll}");
            check_frame(&label, &f, &mut failures);
            check_layout(&label, &f, &mut failures);
            for h in f.hits.iter().filter(|h| h.enabled) {
                let Target::Send(id) = h.target else { continue };
                if id.act != Act::Cell {
                    continue;
                }
                let [x, y, w, height] = h.rect;
                assert!(w >= 12.0 && height >= 12.0, "{label}: {h:?} is too small to press");
                assert_eq!(f.hit_at([x + w / 2.0, y + height / 2.0]).map(|got| got.target.clone()), Some(h.target.clone()), "{label}: covered");
                pressed.insert(id.row);
            }
        }
        // Every card, and every option that can be pressed.
        let want: usize = crowded().iter().map(|r| match r { Row::Tiles(t) => t.len(), Row::Choice { options, .. } => options.iter().filter(|o| o.enabled).count(), _ => 0 }).sum();
        assert_eq!(pressed.len(), want, "{screen:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_badge_wider_than_the_page_takes_more_lines() {
    let long = "Belohnungsgüter warten auf ein geladenes Lager mit genug Platz: 8 × Smaragd, 40 × Eisenbarren, 12 × Brot.";
    let badge = |label: &str, tone| Pill::new(Txt::lit(label), tone);
    let view = page(vec![Row::Pills(vec![badge("Kurz", Tone::Good), badge(long, Tone::Bad), badge("Danach", Tone::Ink)])]);
    let mut failures = Vec::new();
    for screen in [FULL, SMALLEST] {
        let f = frame_in(&view, 0, screen, "de_de");
        let label = format!("{screen:?}");
        check_frame(&label, &f, &mut failures);
        check_layout(&label, &f, &mut failures);
        assert!(f.cuts.is_empty(), "{label}: {:?}", f.cuts);
        let shown: Vec<&str> = f.cmds.iter().filter_map(|c| if let compose::Cmd::Text { text, .. } = c { Some(text.as_str()) } else { None }).collect();
        assert!(shown.join(" ").contains(&format!("Kurz {long} Danach")), "{label}: {shown:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_section_title_never_stands_alone_at_the_bottom_of_the_list() {
    // Sections of one card row under a title: at some scroll a title would be the last thing that fits.
    let title = |n: usize| format!("Section {n}");
    let mut rows = Vec::new();
    for n in 0..12 {
        rows.push(Row::Header(Txt::lit(title(n))));
        rows.push(Row::Tiles(vec![Tile::new("", Txt::lit(format!("Card {n}")), Txt::lit("1")); 1 + n % 3]));
    }
    let view = page(rows);
    let (mut held_back, mut titles) = (0, std::collections::BTreeSet::new());
    for screen in [FULL, SMALLEST] {
        let max = frame_in(&view, 0, screen, "en_us").list.expect("a list").geom.max_scroll();
        for scroll in 0..=max {
            let f = frame_in(&view, scroll, screen, "en_us");
            let drawn = |want: &str| f.cmds.iter().any(|c| matches!(c, compose::Cmd::Text { text, .. } if text == want));
            for n in (0..12).filter(|n| drawn(&title(*n))) {
                assert!(drawn(&format!("Card {n}")), "{screen:?} scroll={scroll}: section {n} shows only its title");
                titles.insert(n);
            }
            let last = f.list.as_ref().unwrap().geom.window(scroll).end - 1;
            held_back += usize::from(last % 2 == 0 && !drawn(&title(last / 2)));
        }
    }
    assert!(held_back > 0, "no title ever came last");
    assert_eq!(titles.len(), 12, "every title shows at some scroll");
}

// ---------------------------------------------------------------- wire

#[test]
fn cards_options_badges_and_empty_states_survive_the_wire_and_one_too_many_is_dropped() {
    let view = page(crowded());
    let bytes = view.encode();
    let back = View::decode(&bytes).expect("decodes");
    // A bar never shows more than full; all else arrives as it was sent.
    let full = |rows: Vec<Row>| -> Vec<Row> { rows.into_iter().map(|r| if let Row::Tiles(t) = r { Row::Tiles(t.into_iter().map(|t| Tile { pct: t.pct.map(|p| p.min(100)), ..t }).collect()) } else { r }).collect() };
    assert_eq!(full(rows_of(&back).to_vec()), full(crowded()));
    for cut in 0..bytes.len() {
        assert_eq!(View::decode(&bytes[..cut]), None, "cut at {cut}");
    }
    let tile = Tile::new("", Txt::lit("a"), Txt::lit("b"));
    let over = page(vec![
        Row::Tiles(vec![tile; MAX_TILES + 1]),
        Row::Choice { icon: String::new(), title: Txt::lit("t"), sub: Txt::lit(""), tone: Tone::Ink, options: vec![option("o", true); MAX_OPTIONS + 1], tip: None },
        Row::Pills(vec![Pill::new(Txt::lit("p"), Tone::Ink); MAX_PILLS + 1]),
    ]);
    let back = View::decode(&over.encode()).expect("decodes");
    let counts: Vec<usize> = rows_of(&back).iter().map(|r| match r { Row::Tiles(t) => t.len(), Row::Choice { options, .. } => options.len(), Row::Pills(p) => p.len(), other => panic!("{other:?}") }).collect();
    assert_eq!(counts, [MAX_TILES, MAX_OPTIONS, MAX_PILLS]);
}

// ---------------------------------------------------------------- presses and rights

#[test]
fn a_cell_press_names_exactly_what_is_drawn() {
    for (camp, live, screens) in colonies() {
        for screen in screens {
            let Some((view, t)) = build::view(&camp, screen, camp.owner, &live, 0) else { continue };
            let rows = rows_of(&view);
            for (row, click) in t.rows.iter().enumerate() {
                let Click::Many(cells) = click else { continue };
                let drawn = match &rows[row] {
                    Row::Tiles(tiles) => tiles.len(),
                    Row::Choice { options, .. } => options.len(),
                    other => panic!("{screen:?}: several clicks for {other:?}"),
                };
                assert_eq!(cells.len(), drawn, "{screen:?} row {row}");
                for k in 0..MAX_OPTIONS {
                    let want = cells.get(k).filter(|c| **c != Click::Nothing).cloned();
                    assert_eq!(build::resolve(&t, id_at(Act::SheetRow, row, Some(k))), want, "{screen:?} row {row} cell {k}");
                }
                // The row itself is no button.
                for act in [Act::PaperRow, Act::SheetRow] {
                    assert_eq!(build::resolve(&t, Id::new(act, row as u16)), None, "{screen:?} row {row}");
                }
            }
            assert_eq!(build::resolve(&t, Id::new(Act::Cell, (t.rows.len() * MAX_OPTIONS) as u16)), None, "{screen:?}: past the end");
        }
    }
}

/// Every press a drawn page offers, scrolled a page at a time: each row stands whole in one of the frames.
fn sendable(view: &View) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    let mut scroll = 0;
    loop {
        let f = frame_in(view, scroll, FULL, "en_us");
        for h in f.hits.iter().filter(|h| h.enabled) {
            if let Target::Send(id) = h.target {
                let id = Id { scroll: 0, ..id };
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        let Some(geom) = f.list.map(|l| l.geom).filter(|g| scroll < g.max_scroll()) else { return out };
        scroll = (scroll + geom.visible_at(scroll).max(1)).min(geom.max_scroll());
    }
}

fn offers_only_what_the_rank_may(camp: &Camp, live: &Live, screen: Screen, viewer: u128) {
    let Some((view, t)): Option<(View, Targets)> = build::view(camp, screen, viewer, live, 0) else { return };
    let rows = rows_of(&view);
    for (row, cell, click) in placed(&t.rows).filter(|(row, _, c)| **c != Click::Nothing && *row < rows.len()) {
        let shown = control_at(rows, row, cell);
        assert!(!shown.on || may_click(camp, viewer, click), "{viewer} {screen:?}: {click:?} can be pressed without the right");
        // Command over the drafted takes a rank of its own, and the button says what the order would answer.
        if let Click::Draft { id, on } = click {
            let why = camp.draft_refusal(viewer, *id, *on, false);
            assert_eq!(shown.on, why.is_none(), "{viewer} {screen:?}: {click:?}");
            if let Some(why) = why {
                assert_eq!(shown.tip, super::paper_tests::en(&Txt::from(why.line())), "{viewer} {screen:?}: {click:?}");
            }
        }
    }
    for id in sendable(&view) {
        let click = build::resolve(&t, id).unwrap_or_else(|| panic!("{viewer} {screen:?}: {id:?} means nothing"));
        assert!(may_click(camp, viewer, &click), "{viewer} {screen:?}: {click:?} is drawn as a button without the right");
    }
}

#[test]
fn no_rank_gets_a_button_it_has_no_right_to() {
    for (camp, live, screens) in colonies() {
        for screen in screens {
            for viewer in [camp.owner, 501, 502, 503, 504] {
                offers_only_what_the_rank_may(&camp, &live, screen, viewer);
            }
        }
    }
}

#[test]
fn a_refused_control_names_the_right_it_needs() {
    let (camp, ..) = rich_fixture();
    let mut camp = camp;
    camp.permissions.set_rank(503, Rank::Friend);
    let click = Click::StripRule { on: true };
    let need = crate::core::screens::click_needs(&click).expect("a change needs a right");
    let refused = Txt::Key { key: "ui.foundry_settlements.needs_permission".into(), args: vec![Txt::key(&format!("perm.action.{}", need.key()))] };
    let mut b = Rows::new(&camp, 503);
    b.tiles(1, vec![(Tile::new("", Txt::lit("a"), Txt::lit("b")).tip(Txt::lit("old")), click.clone())]);
    b.choice(Txt::lit("c"), None, vec![super::paper::Opt::new(Txt::lit("d"), click.clone()).tip(Txt::lit("old")).ok_or(false, Txt::lit("other reason"))]);
    b.button(None, Txt::lit("e"), Some(Txt::lit("old")), click.clone(), true, false);
    let tips: Vec<Option<Txt>> = b.rows.iter().map(|r| match r {
        Row::Tiles(t) => { assert!(!t[0].act); t[0].tip.clone() }
        Row::Choice { options, .. } => { assert!(!options[0].enabled); options[0].tip.clone() }
        Row::Button { enabled, tip, .. } => { assert!(!enabled); tip.clone() }
        other => panic!("{other:?}"),
    }).collect();
    assert_eq!(tips, vec![Some(refused); 3]);
    // The owner sees the reason that is left.
    let mut b = Rows::new(&camp, camp.owner);
    b.choice(Txt::lit("c"), None, vec![super::paper::Opt::new(Txt::lit("d"), click).ok_or(false, Txt::lit("other reason"))]);
    assert!(matches!(&b.rows[0], Row::Choice { options, .. } if !options[0].enabled && options[0].tip == Some(Txt::lit("other reason"))));
}

/// The Draft button follows the rule `draft_permission_rank`, not only the officers' default, and greys out for whoever
/// can't be drafted, with the reason the order itself would give.
#[test]
fn the_draft_button_says_who_may_draft_and_who_can_be_drafted() {
    use crate::core::backstories::Backstory;
    use crate::core::draft::Refusal;
    let (mut camp, live, _) = colonies().swap_remove(0);
    let id = camp.colonists[0].id;
    camp.colonists[0].begin_with(Backstory::default());
    let draft = |camp: &Camp, viewer: u128| {
        let (view, t) = build::view(camp, Screen::Colonist(id), viewer, &live, 0).expect("a window");
        let shown = placed(&t.rows).find(|(_, _, c)| matches!(c, Click::Draft { .. })).map(|(row, cell, _)| control_at(rows_of(&view), row, cell)).expect("the Draft button");
        let pressed = sendable(&view).into_iter().any(|id| matches!(build::resolve(&t, id), Some(Click::Draft { .. })));
        assert_eq!(pressed, shown.on, "drawn as it is sent");
        (shown.on, shown.tip)
    };
    let refused = |why: Refusal| (false, super::paper_tests::en(&Txt::from(why.line())));
    let (owner, officer, member, friend) = (camp.owner, 501, 502, 503);
    for (rule, may) in [("owner", vec![owner]), ("officer", vec![owner, officer]), ("member", vec![owner, officer, member]), ("friend", vec![owner, officer, member, friend])] {
        camp.rt.rules.draft_permission_rank = rule.into();
        for viewer in [owner, officer, member, friend] {
            let shown = draft(&camp, viewer);
            if may.contains(&viewer) {
                assert!(shown.0, "{rule}: {viewer} {shown:?}");
            } else {
                assert_eq!(shown, refused(Refusal::NotAllowed), "{rule}: {viewer}");
            }
        }
    }
    camp.rt.rules.draft_permission_rank = "officer".into();
    // Who lies on the ground can't be drafted, but whoever is drafted can always be let go.
    camp.rt.downed.push(id);
    assert_eq!(draft(&camp, owner), refused(Refusal::CannotDraft));
    camp.colonists[0].drafted = true;
    assert!(draft(&camp, owner).0);
    assert_eq!(draft(&camp, member), refused(Refusal::NotAllowed));
    camp.colonists[0].drafted = false;
    camp.rt.downed.clear();
    camp.colonists[0].begin_with(Backstory { childhood: None, adulthood: Some("foundry_settlements:pacifist_healer".into()) });
    assert_eq!(draft(&camp, owner), refused(Refusal::NoViolence));
    assert_eq!(draft(&camp, member), refused(Refusal::NotAllowed));
}

// ---------------------------------------------------------------- pages read at a glance

#[test]
fn every_tonic_order_has_its_control() {
    use crate::core::tonic_dependence::Habit;
    use crate::core::tonic_policy::{Field, TonicClick};
    use crate::core::tonics::Tonic;
    let (mut camp, live, _) = colonies().swap_remove(0);
    let own = camp.tonic_policies.add("miners").expect("room for a policy");
    camp.rt.tonic_stock = [Tonic::HearthAle, Tonic::Feverbane].into_iter().collect();
    let c = &mut camp.colonists[0];
    let id = c.id;
    c.tonics.habits.push(Habit { kind: Tonic::BrimleafTea, tolerance: 0.4, last: camp.rt.last_tick.unwrap_or(0), dependent: false, clean: 0 });
    let offers = |camp: &Camp, screen: Screen| -> Vec<Click> {
        let (view, targets) = build::view(camp, screen, camp.owner, &live, 0).expect("a window");
        placed(&targets.rows).filter(|(row, cell, click)| **click != Click::Nothing && control_at(rows_of(&view), *row, *cell).on).map(|(_, _, c)| c.clone()).collect()
    };
    let need = |screen: Screen, clicks: Vec<Click>| {
        let offered = offers(&camp, screen);
        for click in clicks {
            assert!(offered.contains(&click), "{screen:?} lacks {click:?}: {offered:?}");
        }
    };
    let order = |click: TonicClick| Click::Tonic(click);
    let default = camp.tonic_policies.default;
    need(Screen::Tonics, vec![order(TonicClick::Add), order(TonicClick::Default { policy: own }), Click::Open(Screen::TonicPolicy(own))]);
    assert!(!offers(&camp, Screen::Tonics).contains(&order(TonicClick::Default { policy: default })), "the default policy already is");
    need(Screen::TonicPolicy(own), vec![order(TonicClick::Default { policy: own }), order(TonicClick::Delete { policy: own })]);
    need(Screen::TonicPolicy(default), vec![order(TonicClick::Reset { policy: default })]);
    for kind in Tonic::ALL {
        need(Screen::TonicPolicy(own), vec![Click::Open(Screen::TonicRule(own, kind))]);
        let fields = Field::ALL.into_iter().filter(|f| f.fits(kind) && !(*f == Field::Dependence && kind.permanent()));
        need(Screen::TonicRule(own, kind), fields.map(|field| order(TonicClick::Rule { policy: own, kind, field })).collect());
    }
    // The colonist's own policy, what is in stock, and what it is used to.
    need(Screen::ColonistTab(id, 1), vec![order(TonicClick::Policy { id }), order(TonicClick::Take { id, kind: Tonic::HearthAle }), order(TonicClick::Take { id, kind: Tonic::Feverbane })]);
    let (page, _) = super::paper_tests::built(&camp, Screen::ColonistTab(id, 1), &live);
    assert!(super::paper_tests::texts_of(&page).iter().any(|t| t == "Used to Brimleaf Tea: 40%"));
    camp.colonists[0].tonics.ordered = Some(Tonic::HearthAle);
    assert!(!offers(&camp, Screen::ColonistTab(id, 1)).contains(&order(TonicClick::Take { id, kind: Tonic::HearthAle })), "told once");
}

#[test]
fn a_new_colony_has_no_blank_page_and_every_empty_list_says_what_to_do() {
    let camp = Camp::new(7, "New", [0, 64, 0]);
    let dicts = LANGUAGES.map(|l| (l, load_lang(l)));
    let tabs = registry::tabs(Window::Colony);
    let own = tabs.iter().filter_map(|t| match t.page {
        registry::Page::Screen(screen) => Some(screen),
        registry::Page::Rows { .. } => Some(Screen::Tab { window: Window::Colony, target: 0, tab_id: registry::id_of(t) }),
    });
    let mut empty = 0;
    for screen in own.chain([Screen::Memorials, Screen::Bench, Screen::Bills(None), Screen::MakeList(None), Screen::CraftPermissions]) {
        let Some((view, _)) = build::view(&camp, screen, camp.owner, &Live::default(), 0) else { continue };
        for row in rows_of(&view) {
            let Row::Empty { title, hint, icon } = row else { continue };
            empty += 1;
            assert!(!icon.is_empty(), "{screen:?}");
            for (language, dict) in &dicts {
                for text in [title, hint] {
                    let shown = text.render(&|k| dict.get(k).cloned());
                    assert!(!shown.is_empty() && !shown.contains("foundry_settlements"), "{language} {screen:?}: {shown:?}");
                }
            }
        }
        if let Some(p) = paper(&view) {
            assert!(!p.rows.is_empty(), "{screen:?} is blank");
        }
    }
    assert!(empty >= 6, "{empty}");
}

/// The pages show cards, entries and badges; running text stays short and never fills a page. A letter and an
/// abandoned settlement's story are meant to be read.
#[test]
fn no_page_is_a_wall_of_text() {
    let dict = load_lang("en_us");
    let mut walls = Vec::new();
    for (camp, live, screens) in colonies() {
        for screen in screens.into_iter().filter(|s| !matches!(s, Screen::Letter(_) | Screen::Reactivate { .. })) {
            let Some((view, _)) = build::view(&camp, screen, camp.owner, &live, 0) else { continue };
            let mut run = 0;
            for row in rows_of(&view) {
                let Row::Text { text, .. } = row else {
                    run = 0;
                    continue;
                };
                run += 1;
                let shown = text.render(&|k| dict.get(k).cloned());
                if run > 2 || shown.chars().count() > 90 {
                    walls.push(format!("{screen:?}: {shown:?}"));
                }
            }
        }
    }
    assert!(walls.is_empty(), "{}", walls.join("\n"));
}

#[test]
fn the_lamp_step_says_corners_do_not_connect_only_while_a_lamp_stands_dark() {
    use super::tutorial::{self as tab, TutorialLive};
    use crate::core::tutorial::{Book, Mods, Progress};
    let shipped = crate::core::tutorial::tutorial_tests::SHIPPED;
    let (book, _) = Book::load(shipped.iter().map(|(id, json)| ((*id).to_owned(), (*json).to_owned())).collect());
    let mods = Mods::new();
    let mut progress = Progress::default();
    {
        let steps = book.steps(&mods);
        progress.open_chapter(&steps, "foundry_settlements:materials_power");
        (0..3).for_each(|_| progress.skip(&steps));
        assert_eq!(steps[progress.shown(&steps).expect("a step")].key, "foundry_settlements:materials_power/machine");
    }
    let live = Live { tutorial: Some(TutorialLive { book: std::sync::Arc::new(book), mods, progress }), ..Default::default() };
    let mut failures = Vec::new();
    // Nothing that draws power yet, a lamp nothing reaches, the same lamp once it is fed.
    for (demand, powered, hinted) in [(0, 0, false), (2, 0, true), (2, 1, false)] {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        camp.rt.power.demand_eu = demand;
        camp.rt.power.powered = powered;
        let (view, _) = build::view(&camp, tab::screen(), 7, &live, 0).expect("the tutorial tab");
        for language in LANGUAGES {
            let hint = load_lang(language).get("ui.foundry_settlements.tutorial_dark").unwrap_or_else(|| panic!("{language}: no hint"));
            for screen in [FULL, SMALLEST] {
                let frame = frame_in(&view, 0, screen, language);
                let drawn = texts(&frame).join(" ");
                assert_eq!(drawn.contains(hint.as_str()), hinted, "{language} {screen:?} {demand}/{powered}: {drawn}");
                let label = format!("{language} dark={hinted} {screen:?}");
                check_frame(&label, &frame, &mut failures);
                check_layout(&label, &frame, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
