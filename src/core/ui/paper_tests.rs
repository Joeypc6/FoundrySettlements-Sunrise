//! The paper windows (hut window, body sheet): helpers other tests read them with, and their own tests.

use super::build::{self, Targets};
use super::compose::{self, Cmd, Env, Frame, Target, compose};
use super::factions::{ColonyRow, RecentRow, RelationRow};
use super::ids::{Act, Id};
use super::layout::{self, TEXTURES};
use super::list::ListGeom;
use super::no_cut_tests::{load_lang, mc_measure};
use super::paper::{MAX_OPTIONS, PaperView, PartState, Row, RowButton, Tone, placed};
use super::registry::{self, Window};
use super::view::{Body, MAX_BYTES, Txt, View};
use crate::core::body::{Kind, Side};
use crate::core::camp::Camp;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::{ColonistId, Work, blueprint, body_sheet};

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lang(name: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(root().join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap()
}

pub(crate) fn english() -> impl Fn(&str) -> Option<String> {
    let en = load_lang("en_us");
    move |k| en.get(k).cloned()
}

pub(crate) fn en(t: &Txt) -> String {
    t.render(&english())
}

/// Rewrites `path` of the repository with what a test made when the variable `flag`, or `FOUNDRY_UI_PIN` for all of
/// them, is set. A copy goes to `target/ui/`, which stays when a build machine replaces the tree.
pub(crate) fn rewrite(path: &str, flag: &str, text: &str) {
    if std::env::var_os(flag).is_none() && std::env::var_os("FOUNDRY_UI_PIN").is_none() {
        return;
    }
    let path = root().join(path);
    let copies = std::env::current_exe().unwrap().ancestors().nth(3).unwrap().join("ui");
    std::fs::create_dir_all(&copies).unwrap();
    std::fs::write(copies.join(path.file_name().unwrap()), text).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The paper window the owner sees for `screen`.
pub(crate) fn built(camp: &Camp, screen: Screen, live: &Live) -> (PaperView, Targets) {
    let (view, targets) = build::view(camp, screen, camp.owner, live, 0).expect("a window");
    match view.body {
        Body::Hut(p) | Body::Colonist(p) => (p, targets),
        other => panic!("not a paper window: {other:?}"),
    }
}

/// Every text of a tab, rendered in English.
pub(crate) fn texts_of(p: &PaperView) -> Vec<String> {
    let mut out = Vec::new();
    for r in &p.rows {
        match r {
            Row::Header(t) | Row::Text { text: t, .. } => out.push(en(t)),
            Row::Pair { left, right, .. } => out.extend([en(left), en(right)]),
            Row::Meter { label, value, .. } => out.extend([en(label), en(value)]),
            Row::Part { label, note, .. } => out.extend(std::iter::once(en(label)).chain(note.iter().map(en))),
            Row::Item { title, sub, .. } => out.extend([en(title), en(sub)]),
            Row::Button { lead, label, .. } => out.extend(lead.iter().map(en).chain([en(label)])),
            Row::Skill { name, .. } => out.push(en(name)),
            Row::Hint { text, tip } => out.extend([en(text), en(tip)]),
            Row::Goods { title, sub, buttons, .. } => out.extend([en(title), en(sub)].into_iter().chain(buttons.iter().map(|b| en(&b.label)))),
            Row::Trade { title, price, .. } => out.extend([en(title), en(price)]),
            Row::Build { title, cost, lock, .. } => {
                out.extend([en(title), en(cost)]);
                if let Some(l) = lock {
                    out.push(en(l));
                }
            }
            Row::PlacedOrder { title, sub, .. } => out.extend([en(title), en(sub)]),
            Row::Tiles(tiles) => out.extend(tiles.iter().flat_map(|t| [en(&t.label), en(&t.value)])),
            Row::Choice { title, sub, options, .. } => out.extend([en(title), en(sub)].into_iter().chain(options.iter().map(|o| en(&o.label)))),
            Row::Pills(pills) => out.extend(pills.iter().map(|p| en(&p.label))),
            Row::Empty { title, hint, .. } => out.extend([en(title), en(hint)]),
        }
    }
    out
}

/// The row of a tab that stands for `click`, or has a card or option that does.
pub(crate) fn row_of(t: &Targets, click: &Click) -> Option<usize> {
    placed(&t.rows).find(|(_, _, c)| *c == click).map(|(row, _, _)| row)
}

/// The button id of a row (`act`), or of its `cell`th card or option.
pub(crate) fn id_at(act: Act, row: usize, cell: Option<usize>) -> Id {
    match cell {
        Some(cell) => Id::new(Act::Cell, (row * MAX_OPTIONS + cell) as u16),
        None => Id::new(act, row as u16),
    }
}

/// The button id that stands for `click` in a paper window.
pub(crate) fn id_of_click(t: &Targets, act: Act, click: &Click) -> Option<Id> {
    placed(&t.rows).find(|(_, _, c)| *c == click).map(|(row, cell, _)| id_at(act, row, cell))
}

/// How a button, an option or a card looks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Control {
    pub label: String,
    pub tip: String,
    /// Whether it can be pressed.
    pub on: bool,
    pub marked: bool,
    /// It presses as a right click.
    pub right: bool,
}

pub(crate) fn control_at(rows: &[Row], row: usize, cell: Option<usize>) -> Control {
    let of = |label: String, tip: &Option<Txt>, on, marked, right| Control { label, tip: tip.as_ref().map(en).unwrap_or_default(), on, marked, right };
    match (&rows[row], cell) {
        (Row::Tiles(tiles), Some(k)) => of(format!("{}: {}", en(&tiles[k].label), en(&tiles[k].value)), &tiles[k].tip, tiles[k].act, false, false),
        (Row::Choice { options, .. }, Some(k)) => of(en(&options[k].label), &options[k].tip, options[k].enabled, options[k].marked, options[k].right),
        (Row::Button { label, tip, enabled, marked, .. }, None) => of(en(label), tip, *enabled, *marked, false),
        (Row::Item { title: t, .. } | Row::Skill { name: t, .. } | Row::Part { label: t, .. } | Row::Build { title: t, .. } | Row::Goods { title: t, .. } | Row::Trade { title: t, .. } | Row::PlacedOrder { title: t, .. }, None) => {
            of(en(t), &None, rows[row].pressable(), false, false)
        }
        (other, cell) => panic!("no control {cell:?} in {other:?}"),
    }
}

/// How the control that stands for `click` looks.
pub(crate) fn control(rows: &[Row], t: &Targets, click: &Click) -> Option<Control> {
    placed(&t.rows).find(|(_, _, c)| *c == click).map(|(row, cell, _)| control_at(rows, row, cell))
}

/// Every tooltip of a page's rows, in English.
pub(crate) fn tips_of(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .flat_map(|r| match r {
            Row::Tiles(tiles) => tiles.iter().filter_map(|t| t.tip.as_ref()).collect(),
            Row::Pills(pills) => pills.iter().filter_map(|p| p.tip.as_ref()).collect(),
            Row::Choice { options, tip, .. } => tip.iter().chain(options.iter().filter_map(|o| o.tip.as_ref())).collect(),
            Row::Button { tip, .. } | Row::Goods { tip, .. } | Row::Build { tip, .. } | Row::Trade { tip, .. } | Row::PlacedOrder { tip, .. } => tip.iter().collect(),
            Row::Hint { tip, .. } => vec![tip],
            _ => Vec::new(),
        })
        .map(en)
        .collect()
}

/// A camp with a built farm hut, a builder hut and colonists, one hired at the farm.
pub(crate) fn camp() -> (Camp, u32, ColonistId) {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    for k in 0..4u128 {
        camp.recruit(100 + k, &format!("C{k}"), 0).unwrap();
    }
    camp.colonists.iter_mut().for_each(|c| c.plain_story());
    let order = camp.place_order(blueprint::hut(Work::Farm, 1), [0, 64, 0], 0, None, &[], None).unwrap();
    camp.finish_order(order, 1);
    let wp = camp.workplaces[0].id;
    let worker = camp.colonists[0].id;
    crate::core::modules::assign(&mut camp, wp, worker).unwrap();
    (camp, wp, worker)
}

fn hut_screens(wp: u32) -> Vec<Screen> {
    std::iter::once(Screen::Hut(wp)).chain(registry::tabs(Window::Hut).iter().map(|t| super::hut::open(wp, t))).collect()
}

fn body_screens(id: ColonistId) -> Vec<Screen> {
    std::iter::once(Screen::Colonist(id)).chain(registry::tabs(Window::Body).iter().map(|t| super::body::open(id, t))).collect()
}

/// A graveyard with a burial: the hut whose page has a section.
fn with_graveyard(camp: &mut Camp) -> u32 {
    let order = camp.place_order(blueprint::hut(Work::Haul, 1), [200, 64, 0], 0, None, &[], None).unwrap();
    camp.finish_order(order, 1);
    let w = camp.workplaces.last_mut().unwrap();
    w.building = "graveyard".into();
    let wp = w.id;
    camp.burials.push(crate::core::corpses::Burial { name: "Ada".into(), grave: [3, 64, 0], died: 3 * crate::core::thoughts::DAY, buried: 0, hut: Some(wp), body: None });
    wp
}

/// A colonist with a missing finger, a fitted arm, a wound and an order that waits for a part.
fn hurt(camp: &mut Camp, i: usize) {
    let body = &mut camp.colonists[i].body;
    let finger = body.find(Kind::Finger, Side::Left).unwrap();
    body.parts[finger].state = crate::core::body::State::Missing;
    let arm = body.find(Kind::Arm, Side::Right).unwrap();
    body.parts[arm].state = crate::core::body::State::Fitted { item: "foundry_settlements:wooden_arm".into(), efficiency: 1.0 };
}

fn all_screens() -> Vec<(Camp, Screen)> {
    let (mut camp, wp, worker) = camp();
    hurt(&mut camp, 0);
    let graveyard = with_graveyard(&mut camp);
    hut_screens(wp).into_iter().chain(hut_screens(graveyard)).chain(body_screens(worker)).map(|s| (camp.clone(), s)).collect()
}

/// A draw command as `tools/ui_preview.py` reads it.
pub(crate) fn cmd_json(c: &Cmd) -> serde_json::Value {
    match c {
        Cmd::Sprite { tex, dst } => serde_json::json!({"op": "sprite", "tex": tex, "dst": dst}),
        Cmd::Fill { rect, argb } => serde_json::json!({"op": "fill", "rect": rect, "argb": argb}),
        Cmd::Text { text, at, argb, shadow, scale } => serde_json::json!({"op": "text", "text": text, "at": at, "argb": argb, "shadow": shadow, "scale": scale}),
        Cmd::Item { item, at, size } => serde_json::json!({"op": "item", "item": item, "at": at, "size": size}),
        Cmd::Tooltip(lines) => serde_json::json!({"op": "tooltip", "lines": lines}),
        Cmd::Slanted { text, end, argb } => serde_json::json!({"op": "slanted", "text": text, "end": end, "argb": argb}),
    }
}

#[test]
fn every_tab_of_both_windows_survives_the_wire() {
    for (camp, screen) in all_screens() {
        let (view, targets) = build::view(&camp, screen, camp.owner, &Live::default(), 2).unwrap();
        let bytes = view.encode();
        assert!(bytes.len() < MAX_BYTES, "{screen:?}: {} bytes", bytes.len());
        assert_eq!(View::decode(&bytes), Some(view.clone()), "{screen:?}");
        // The server's list stands row for row beside the view's.
        assert_eq!(view.rows(), targets.rows.len(), "{screen:?}");
        // Every truncation and every flipped byte is refused or read, never a panic.
        for n in 0..bytes.len() {
            assert_eq!(View::decode(&bytes[..n]), None, "{screen:?} cut at {n}");
        }
        for i in 0..bytes.len() {
            let mut g = bytes.clone();
            g[i] ^= 0xFF;
            let _ = View::decode(&g);
        }
    }
}

#[test]
fn tab_back_close_and_row_ids_map_to_their_clicks() {
    let (camp, wp, worker) = camp();
    let r = |t: &Targets, act, row| build::resolve(t, Id::new(act, row));
    let (_, hut) = built(&camp, Screen::Hut(wp), &Live::default());
    for tab in 0..5 {
        assert_eq!(r(&hut, Act::PaperTab, u16::from(tab)), Some(Click::Open(Screen::HutTab(wp, tab))));
    }
    assert_eq!(r(&hut, Act::PaperTab, 5), None);
    assert_eq!(r(&hut, Act::Back, 0), Some(Click::Open(Screen::Orders)));
    assert_eq!(r(&hut, Act::Close, 0), Some(Click::Close));
    let (_, body) = built(&camp, Screen::Colonist(worker), &Live::default());
    for tab in 0..8 {
        assert_eq!(r(&body, Act::PaperTab, u16::from(tab)), Some(Click::Open(Screen::ColonistTab(worker, tab))));
    }
    assert_eq!(r(&body, Act::PaperTab, u16::from(registry::slot(&super::body::CONFIRM))), None, "the confirmation is not a tab");
    assert_eq!(r(&body, Act::Back, 0), Some(Click::Open(Screen::Citizens)));
    // A row id is the server's row; a row that isn't a button, or past the list, is refused.
    for (screen, camp) in [(Screen::HutTab(wp, 1), &camp), (Screen::HutTab(wp, 2), &camp), (super::body::open(worker, &super::body::SKILLS), &camp)] {
        let (p, t) = built(camp, screen, &Live::default());
        for (i, click) in t.rows.iter().enumerate() {
            // A row of cards or options has no click of its own: each of them has one.
            let (own, cells): (_, &[Click]) = match click {
                Click::Nothing => (None, &[]),
                Click::Many(cells) => (None, cells),
                one => (Some(one.clone()), &[]),
            };
            assert_eq!(p.rows[i].pressable(), own.is_some(), "{screen:?} row {i}: {:?}", p.rows[i]);
            assert_eq!(r(&t, Act::PaperRow, i as u16), own, "{screen:?} row {i}");
            for k in 0..MAX_OPTIONS {
                let want = cells.get(k).filter(|c| **c != Click::Nothing).cloned();
                assert!(want.is_some() || !p.rows[i].cell_pressable(k), "{screen:?} row {i} cell {k}: {:?}", p.rows[i]);
                assert_eq!(r(&t, Act::Cell, (i * MAX_OPTIONS + k) as u16), want, "{screen:?} row {i} cell {k}");
            }
        }
        assert_eq!(r(&t, Act::PaperRow, t.rows.len() as u16), None);
        assert_eq!(r(&t, Act::PaperRow, 4000), None);
        assert_eq!(r(&t, Act::Cell, (t.rows.len() * MAX_OPTIONS) as u16), None);
        assert_eq!(r(&t, Act::Cell, u16::MAX), None);
    }
    // The book windows' actions mean nothing here, and the paper's mean nothing in a book window.
    for act in Act::ALL {
        if !matches!(act, Act::Close | Act::Back | Act::PaperTab | Act::PaperRow | Act::Cell) {
            assert_eq!(r(&hut, act, 0), None, "{act:?}");
            assert_eq!(r(&body, act, 0), None, "{act:?}");
        }
    }
    let prison = build::view(&camp, Screen::Prison, camp.owner, &Live::default(), 0).unwrap().1;
    assert_eq!(r(&prison, Act::PaperTab, 0), None);
    assert_eq!(r(&prison, Act::PaperRow, 0), None);
}

#[test]
fn the_hut_window_offers_every_action_of_the_hut() {
    let (mut camp, wp, worker) = camp();
    let live = Live::default();
    let (_, t) = built(&camp, Screen::HutTab(wp, 1), &live);
    assert!(row_of(&t, &Click::Fire { id: worker }).is_some());
    let (_, t) = built(&camp, Screen::HutTab(wp, 2), &live);
    for click in [Click::HutUpgrade { wp }, Click::HutRepair { wp }, Click::HutRemove { wp }] {
        assert!(row_of(&t, &click).is_some(), "{click:?}");
    }
    let (p, t) = built(&camp, Screen::HutTab(wp, 3), &live);
    assert_eq!(t.clicks().next(), Some(&Click::Setting { wp, key: "enabled" }));
    assert!(texts_of(&p).iter().any(|s| s == "Crop"), "{:?}", texts_of(&p));
    // Upgrade lists the next level's materials and orders it.
    let (p, _) = built(&camp, Screen::HutTab(wp, 2), &live);
    assert!(p.rows.iter().any(|r| matches!(r, Row::Tiles(tiles) if tiles.iter().all(|t| en(&t.value).starts_with('x')))), "materials are listed");
    screens::apply(&mut camp, Screen::HutTab(wp, 2), &Click::HutUpgrade { wp }, false);
    assert!(camp.workplaces[0].upgrading.is_some());
    let (p, t) = built(&camp, Screen::HutTab(wp, 2), &live);
    assert!(en(&p.sub).contains("Upgrading to level 2"), "{}", en(&p.sub));
    // Now busy: all three are drawn disabled and say why, and a forged press changes nothing.
    for click in [Click::HutUpgrade { wp }, Click::HutRepair { wp }, Click::HutRemove { wp }] {
        let c = control(&p.rows, &t, &click).unwrap();
        assert!(!c.on && !c.tip.is_empty(), "{c:?}");
    }
    let orders = camp.orders.len();
    for click in [Click::HutUpgrade { wp }, Click::HutRepair { wp }, Click::HutRemove { wp }, Click::HutRemove { wp }] {
        screens::apply(&mut camp, Screen::HutTab(wp, 2), &click, false);
    }
    assert_eq!(camp.orders.len(), orders);
    // The upgrade shows under the hut's orders.
    let (p, _) = built(&camp, Screen::HutTab(wp, 4), &live);
    assert!(p.rows.iter().any(|r| matches!(r, Row::Tiles(tiles) if en(&tiles[0].label).contains("Upgrade") && tiles[0].pct.is_some())), "{:?}", texts_of(&p));
}

#[test]
fn the_hut_window_hires_up_to_the_room_and_back() {
    let (mut camp, wp, worker) = camp();
    let live = Live::default();
    // A farm hut of level 1 has room for two; full, it offers no candidates.
    let second = camp.colonists[1].id;
    crate::core::modules::assign(&mut camp, wp, second).unwrap();
    let (p, t) = built(&camp, Screen::HutTab(wp, 1), &live);
    assert!(texts_of(&p).iter().any(|s| s == "The hut is full"), "{:?}", texts_of(&p));
    assert!(!t.clicks().any(|c| matches!(c, Click::Hire { .. })));
    assert!(t.offers(&Click::Fire { id: second }));
    screens::apply(&mut camp, Screen::HutTab(wp, 1), &Click::Fire { id: worker }, false);
    let (_, t) = built(&camp, Screen::HutTab(wp, 1), &live);
    let hire = t.clicks().find(|c| matches!(c, Click::Hire { .. })).cloned().expect("candidates");
    screens::apply(&mut camp, Screen::HutTab(wp, 1), &hire, false);
    let Click::Hire { id, .. } = hire else { unreachable!() };
    assert_eq!(camp.colonists.iter().find(|c| c.id == id).unwrap().workplace, Some(wp));
    assert!(build::view(&camp, Screen::Hut(99), camp.owner, &live, 0).is_none(), "a gone hut has no window");
}

#[test]
fn a_stranger_is_refused_every_change_of_both_windows() {
    let (mut camp, wp, worker) = camp();
    hurt(&mut camp, 0);
    camp.add_bill(worker, crate::core::surgery::PartRef::of(&camp.colonists[0].body, camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap()).unwrap(), crate::core::surgery::OpKind::Remove, None).unwrap();
    let stranger = 0x5712A;
    let friend = 0xF41E7D;
    camp.permissions.set_rank(friend, crate::core::permissions::Rank::Friend);
    let mut changing = 0;
    for screen in hut_screens(wp).into_iter().chain(body_screens(worker)) {
        for who in [stranger, friend] {
            let (view, targets) = build::view(&camp, screen, who, &Live::default(), 0).unwrap();
            let (Body::Hut(p) | Body::Colonist(p)) = &view.body else { panic!() };
            for (row, cell, _) in placed(&targets.rows) {
                let Some(click) = build::resolve(&targets, id_at(Act::PaperRow, row, cell)) else { continue };
                let Some(needs) = screens::click_needs(&click) else { continue };
                changing += 1;
                // Drawn disabled, and the rank lacks the right the press needs.
                let c = control_at(&p.rows, row, cell);
                assert!(!c.on, "{screen:?} {who:x} {click:?}: {c:?}");
                assert!(!camp.can(who, needs), "{click:?}");
            }
        }
    }
    assert!(changing > 40, "{changing} gated rows were looked at");
    assert!(!camp.admits(stranger) && camp.admits(friend));
}

#[test]
fn the_body_list_scrolls_over_every_part_with_fingers_and_toes() {
    let (mut camp, _, worker) = camp();
    hurt(&mut camp, 0);
    let (p, t) = built(&camp, Screen::ColonistTab(worker, 1), &Live::default());
    let sheet = body_sheet::rows(&camp.colonists[0].body);
    let parts: Vec<_> = placed(&t.rows).filter(|(row, _, click)| matches!(p.rows[*row], Row::Choice { .. }) && matches!(click, Click::Open(Screen::OperationPart(..)))).collect();
    assert_eq!(parts.len(), sheet.len(), "every part of the sheet is a button");
    for ((row, cell, click), part) in parts.iter().zip(&sheet) {
        assert_eq!(**click, Click::Open(Screen::OperationPart(worker, part.part)));
        let c = control_at(&p.rows, *row, *cell);
        assert!(c.on && c.tip.starts_with(&format!("{}: ", part.label().to_english())), "{c:?}");
        assert_eq!(c.tip.contains(": Missing"), part.missing, "{c:?}");
        assert_eq!(c.tip.contains(": Fitted"), part.fitted.is_some(), "{c:?}");
        assert_eq!(c.marked, part.missing || part.fitted.is_some() || part.hp < 0.995, "{c:?}");
    }
    let digits = sheet.iter().filter(|r| matches!(r.part.kind, Kind::Finger | Kind::Toe)).count();
    assert_eq!(digits, 20);
    // Scrolling to the end reaches the last parts: every row is drawn at some scroll position.
    let view = build::view(&camp, Screen::ColonistTab(worker, 1), camp.owner, &Live::default(), 0).unwrap().0;
    let tr = english();
    // As tall as the rows are drawn.
    let geom = compose(&view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None }).list.expect("a list").geom;
    assert!(geom.max_scroll() > 0, "the list scrolls");
    let mut seen = std::collections::BTreeSet::new();
    let mut drawn = String::new();
    let mut offered = Vec::new();
    for scroll in 0..=geom.max_scroll() {
        seen.extend(geom.window(scroll));
        let f = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None });
        offered.extend(f.hits.iter().filter_map(|h| if let Target::Send(id) = h.target { Some((id.act, id.row)) } else { None }));
        for c in &f.cmds {
            if let Cmd::Text { text, .. } = c {
                drawn.push_str(text);
                drawn.push('\n');
            }
        }
    }
    assert_eq!(seen.len(), p.rows.len());
    for (row, cell, click) in parts {
        let id = id_at(Act::PaperRow, row, cell);
        assert!(offered.contains(&(id.act, id.row)), "{click:?} is never drawn");
    }
    for want in ["Left finger", "Missing", "Fitted: wooden arm"] {
        assert!(drawn.contains(want), "{want} is never drawn");
    }
}

#[test]
fn bills_show_their_reason_and_a_right_click_cancels() {
    let (mut camp, _, worker) = camp();
    let eye = camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap();
    let part = crate::core::surgery::PartRef::of(&camp.colonists[0].body, eye).unwrap();
    let bill = camp.add_bill(worker, part, crate::core::surgery::OpKind::Remove, None).unwrap();
    camp.rt.op_gaps.insert((worker.0, bill), crate::core::Reason::MissingPart("foundry_settlements:wooden_arm".into()));
    let ops = super::body::open(worker, &super::body::OPERATIONS);
    let (p, t) = built(&camp, ops, &Live::default());
    let click = t.clicks().find(|c| matches!(c, Click::Op(_))).cloned().expect("the bill");
    let Row::Choice { sub, tone: Tone::Bad, .. } = &p.rows[row_of(&t, &click).unwrap()] else { panic!("{:?}", p.rows) };
    assert!(en(sub).contains("Missing part"), "{}", en(sub));
    let c = control(&p.rows, &t, &click).unwrap();
    assert!(c.on && c.right, "its button presses as the right click that cancels: {c:?}");
    // A left press only looks; a right press cancels.
    screens::apply(&mut camp, ops, &click, false);
    assert_eq!(camp.colonists[0].ops.len(), 1);
    screens::apply(&mut camp, ops, &click, true);
    assert!(camp.colonists[0].ops.is_empty());
}

#[test]
fn banish_asks_before_it_does_it() {
    let (mut camp, _, worker) = camp();
    let live = Live::default();
    let (_, t) = built(&camp, Screen::Colonist(worker), &live);
    assert!(row_of(&t, &Click::Banish { id: worker }).is_none(), "the overview only asks");
    let confirm = super::body::open(worker, &super::body::CONFIRM);
    assert!(row_of(&t, &Click::Open(confirm)).is_some());
    let (_, t) = built(&camp, confirm, &live);
    assert!(row_of(&t, &Click::Banish { id: worker }).is_some());
    assert!(row_of(&t, &Click::Open(Screen::Colonist(worker))).is_some(), "and offers to keep them");
    let next = screens::apply(&mut camp, confirm, &Click::Banish { id: worker }, false);
    assert_eq!(next, Some(Screen::Citizens), "their sheet is gone with them");
    let (view, t) = build::view(&camp, Screen::Citizens, camp.owner, &live, 0).unwrap();
    let Body::Citizens(roster) = view.body else { panic!("not the citizens page") };
    assert!(!t.citizens.contains(&worker) && roster.rows.len() == t.citizens.len(), "nor are they listed any more");
}

#[test]
fn an_earned_title_shows_on_the_roster_and_the_colonist_window() {
    let (mut camp, _, worker) = camp();
    let i = camp.index(worker).unwrap();
    camp.colonists[i].title_progress.record("patients_treated", 20, 0);
    camp.colonists[i].title_progress.record("days_survived", 30, 0);
    let shown = camp.shown_name(&camp.colonists[i]);
    assert_eq!(shown.key, "message.foundry_settlements.titled_name");
    assert_eq!(shown.args[1].key, "title.foundry_settlements.doctor");
    let shown = super::view::Txt::from(&shown);

    let (view, t) = build::view(&camp, Screen::Citizens, camp.owner, &Live::default(), 0).unwrap();
    let Body::Citizens(roster) = view.body else { panic!("not the citizens page") };
    let row = t.citizens.iter().position(|c| *c == worker).unwrap();
    assert_eq!(roster.rows[row].shown_name(), shown);

    let (view, _) = build::view(&camp, Screen::Colonist(worker), camp.owner, &Live::default(), 0).unwrap();
    let super::view::Txt::Key { args, .. } = &view.title else { panic!("untranslated header") };
    assert_eq!(args[0], shown);
    let Body::Colonist(paper) = view.body else { panic!("not the colonist window") };
    for key in ["ui.foundry_settlements.body_titles", "title.foundry_settlements.doctor", "title.foundry_settlements.survivor"] {
        let mut keys = Vec::new();
        paper.rows.iter().for_each(|r| if matches!(r, Row::Header(_) | Row::Pills(_)) { r.keys(&mut keys) });
        assert!(keys.iter().any(|k| k == key), "{key} listed");
    }
}

#[test]
fn banish_is_greyed_without_manage_huts_on_both_steps() {
    let (mut camp, _, worker) = camp();
    let friend = camp.owner + 1;
    camp.permissions.set_rank(friend, crate::core::permissions::Rank::Friend);
    let lit = |viewer: u128, screen: Screen, click: Click| {
        let (view, t) = build::view(&camp, screen, viewer, &Live::default(), 0).unwrap();
        let Body::Colonist(p) = view.body else { panic!("not the colonist window") };
        control(&p.rows, &t, &click).unwrap().on
    };
    let confirm = super::body::open(worker, &super::body::CONFIRM);
    let ask = Click::Open(confirm);
    assert!(lit(camp.owner, Screen::Colonist(worker), ask.clone()) && lit(camp.owner, confirm, Click::Banish { id: worker }));
    assert!(!lit(friend, Screen::Colonist(worker), ask));
    assert!(!lit(friend, confirm, Click::Banish { id: worker }));
}

#[test]
fn the_graveyard_window_lists_its_resting_citizens() {
    let (mut camp, wp, _) = camp();
    camp.workplaces[0].building = "graveyard".into();
    let (p, _) = built(&camp, Screen::Hut(wp), &Live::default());
    assert!(texts_of(&p).contains(&"No one rests here yet".to_owned()));
    for (name, day, hut) in [("Ada", 3, Some(wp)), ("Bram", 5, Some(wp)), ("Cleo", 6, None)] {
        camp.burials.push(crate::core::corpses::Burial { name: name.into(), grave: [day, 64, 0], died: day as u64 * crate::core::thoughts::DAY, buried: 0, hut, body: None });
    }
    let (p, _) = built(&camp, Screen::Hut(wp), &Live::default());
    let texts = texts_of(&p);
    let at = |s: &str| texts.iter().position(|t| t == s);
    assert!(at("Resting citizens").is_some() && at("Day 3").is_some() && at("Day 5").is_some(), "{texts:?}");
    assert!(at("Bram") < at("Ada") && at("Cleo").is_none(), "latest first, this graveyard's only: {texts:?}");
}

fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

fn frames(camp: &Camp, screen: Screen, scroll: usize, pointer: [f32; 2]) -> Frame {
    let view = build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap().0;
    let tr = english();
    compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None })
}

#[test]
fn nothing_is_drawn_outside_a_paper_window_and_every_texture_ships() {
    let dir = root().join("assets/foundry_settlements/textures/gui/window");
    for (camp, screen) in all_screens() {
        for (scroll, pointer) in [(0, [0.0, 0.0]), (3, [200.0, 100.0]), (99, [10.0, 50.0])] {
            let f = frames(&camp, screen, scroll, pointer);
            for c in &f.cmds {
                if let Cmd::Sprite { tex, .. } = c {
                    assert!(layout::texture_size(tex).is_some() && dir.join(format!("{tex}.png")).is_file(), "{screen:?}: {tex}");
                }
                let r = match c {
                    Cmd::Sprite { dst, .. } => *dst,
                    Cmd::Fill { rect, .. } => *rect,
                    Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                    Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                    Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                };
                assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= f.size[0] + 0.01 && r[1] + r[3] <= f.size[1] + 0.01, "{screen:?}: {c:?} outside {:?}", f.size);
            }
        }
    }
    assert!(TEXTURES.iter().any(|t| t.0 == "builder_paper_wide2"));
}

#[test]
fn the_side_tabs_and_footer_send_their_ids() {
    let (camp, wp, _) = camp();
    let f = frames(&camp, Screen::HutTab(wp, 3), 0, [0.0, 0.0]);
    let sent: Vec<(Act, u16)> = f.hits.iter().filter_map(|h| if let Target::Send(id) = h.target { Some((id.act, id.row)) } else { None }).collect();
    for tab in 0..registry::tabs(Window::Hut).len() {
        assert!(sent.contains(&(Act::PaperTab, tab as u16)));
    }
    assert!(sent.contains(&(Act::Back, 0)) && sent.contains(&(Act::Close, 0)));
    // The hovered tab says its name.
    let tab = f.hits.iter().find(|h| matches!(h.target, Target::Send(i) if i.act == Act::PaperTab && i.row == 4)).unwrap().rect;
    let hovered = frames(&camp, Screen::HutTab(wp, 3), 0, [tab[0] + 3.0, tab[1] + 3.0]);
    assert!(hovered.cmds.iter().any(|c| matches!(c, Cmd::Tooltip(l) if l[0] == "Orders and requests")));
}

#[test]
fn every_paper_text_exists_in_english_and_german() {
    let (mut camp, wp, worker) = camp();
    hurt(&mut camp, 0);
    let mut keys: Vec<String> = Vec::new();
    // Both sides of the choices: with a fisher, a builder with its mode, an order, a bill and thoughts.
    let eye = camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap();
    let part = crate::core::surgery::PartRef::of(&camp.colonists[0].body, eye).unwrap();
    camp.add_bill(worker, part, crate::core::surgery::OpKind::Remove, None).unwrap();
    for n in crate::core::research_tree::tree().unlockers("tailor") {
        camp.research.grant(n.id.as_str());
    }
    for work in [Work::Build, Work::Fish, Work::Cook, Work::Tailor] {
        let at = [40 + 20 * work.index() as i32, 64, 40];
        let order = camp.place_order(blueprint::hut(work, 1), at, 0, None, &[], None).unwrap();
        camp.finish_order(order, 1);
    }
    camp.research.grant(crate::core::research_tree::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == "minecolonies:effects/buildermodeunlock")).unwrap().id.as_str());
    camp.upgrade(wp, None, |_, _, _| None).unwrap();
    with_graveyard(&mut camp);
    let mut screens: Vec<Screen> = camp.workplaces.iter().flat_map(|w| hut_screens(w.id)).collect();
    screens.extend(body_screens(worker));
    let asked = std::cell::RefCell::new(Vec::<String>::new());
    let tr = |k: &str| {
        asked.borrow_mut().push(k.to_owned());
        None
    };
    for screen in screens {
        let view = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0;
        view.title.keys(&mut keys);
        if let Body::Hut(p) | Body::Colonist(p) = &view.body {
            p.sub.keys(&mut keys);
            p.rows.iter().for_each(|r| r.keys(&mut keys));
        }
        for scroll in 0..compose::list_geom(&view).unwrap().max_scroll() + 1 {
            let _ = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer: [100.0, 60.0], pressed: None });
        }
    }
    // The game's own names are in its own language files.
    keys.extend(asked.into_inner());
    keys.retain(|k| k != compose::LANGUAGE_CODE && !k.contains(".minecraft."));
    let (en, de) = (lang("en_us"), lang("de_de"));
    // An item is asked for by its item name first; one that is a block has only that name.
    keys.retain(|k| !k.strip_prefix("item.").is_some_and(|id| en.get(k).is_none() && en.get(&format!("block.{id}")).is_some()));
    keys.extend(registry::tabs(Window::Hut).iter().chain(&registry::tabs(Window::Body)).map(|t| t.title.to_owned()));
    keys.sort();
    keys.dedup();
    assert!(keys.len() > 80, "{} keys", keys.len());
    let mut same = Vec::new();
    for k in &keys {
        let e = en.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in en_us"));
        let d = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in de_de"));
        assert!(!e.is_empty() && !d.is_empty(), "{k}");
        assert_eq!(e.matches("%s").count(), d.matches("%s").count(), "{k}: the arguments differ between the languages");
        // "%s / %s" has nothing to translate.
        if e == d && k.starts_with("ui.") && e.replace("%s", "").contains(char::is_alphabetic) {
            same.push(k.clone());
        }
    }
    assert!(same.len() <= 2, "untranslated: {same:?}");
}

/// Writes the commands of the hut window and the body sheet for `tools/ui_preview.py`
/// (`FOUNDRY_UI_DUMP=1 cargo test --lib dump_the_paper_windows`).
#[test]
fn dump_the_paper_windows_for_the_preview() {
    let (mut camp, wp, worker) = camp();
    camp.name = "Ironhold".into();
    for (c, name) in camp.colonists.iter_mut().zip(["Alda Brook", "Brannoch", "Cedrith", "Dunmore"]) {
        c.name = name.into();
    }
    hurt(&mut camp, 0);
    let eye = camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap();
    let part = crate::core::surgery::PartRef::of(&camp.colonists[0].body, eye).unwrap();
    let bill = camp.add_bill(worker, part, crate::core::surgery::OpKind::Remove, None).unwrap();
    camp.rt.op_gaps.insert((worker.0, bill), crate::core::Reason::MissingPart("foundry_settlements:wooden_arm".into()));
    let live = Live { health: vec![(worker, 14.0, 20.0)], ..Default::default() };
    let tr = english();
    let sheet = built(&camp, Screen::ColonistTab(worker, 1), &live).0;
    let parts = sheet.rows.iter().position(|r| matches!(r, Row::Header(t) if en(t) == "Body parts")).unwrap();
    let shot = |name: &str, screen: Screen, scroll: usize, pointer: [f32; 2]| {
        let view = build::view(&camp, screen, camp.owner, &live, 0).unwrap().0;
        let f = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        let cmds: Vec<_> = f
            .cmds
            .iter()
            .map(cmd_json)
            .collect();
        serde_json::json!({"name": name, "size": f.size, "pointer": pointer, "cmds": cmds})
    };
    let windows = vec![
        shot("hut", Screen::Hut(wp), 0, [0.0, 0.0]),
        shot("hut_workers", Screen::HutTab(wp, 1), 0, [0.0, 0.0]),
        shot("hut_build", Screen::HutTab(wp, 2), 0, [0.0, 0.0]),
        shot("hut_settings", Screen::HutTab(wp, 3), 0, [0.0, 0.0]),
        shot("hut_requests", Screen::HutTab(wp, 4), 0, [0.0, 0.0]),
        shot("body", super::body::open(worker, &super::body::BODY), 0, [0.0, 0.0]),
        shot("body_parts", super::body::open(worker, &super::body::BODY), parts, [0.0, 0.0]),
        shot("body_overview", Screen::Colonist(worker), 0, [0.0, 0.0]),
        shot("body_issues", super::body::open(worker, &super::body::ISSUES), 0, [0.0, 0.0]),
        shot("body_operations", super::body::open(worker, &super::body::OPERATIONS), 0, [0.0, 0.0]),
        shot("body_mood", super::body::open(worker, &super::body::MOOD), 0, [0.0, 0.0]),
        shot("body_skills", super::body::open(worker, &super::body::SKILLS), 0, [0.0, 0.0]),
        shot("body_gear", super::body::open(worker, &super::body::GEAR), 0, [0.0, 0.0]),
    ];
    let out = serde_json::to_string_pretty(&serde_json::json!({"windows": windows, "font_px": 6.0})).unwrap();
    rewrite("tools/ui_preview_cmds_b.json", "FOUNDRY_UI_DUMP", &out);
}

#[test]
fn a_trait_is_a_plain_label_that_explains_itself_only_under_the_pointer() {
    let (mut camp, _, worker) = camp();
    camp.colonists[0].traits = vec![crate::core::people::Trait::Diligent];
    let mood = super::body::open(worker, &super::body::MOOD);
    let (view, targets) = build::view(&camp, mood, camp.owner, &Live::default(), 0).unwrap();
    let Body::Colonist(p) = &view.body else { panic!("not the body sheet") };
    let (row, pill) = p.rows.iter().enumerate().find_map(|(i, r)| if let Row::Pills(pills) = r { pills.iter().find(|x| x.tip.is_some()).map(|x| (i, x)) } else { None }).unwrap();
    let (name, desc) = (en(&pill.label), en(pill.tip.as_ref().unwrap()));
    assert!(!p.rows[row].pressable());
    assert_eq!(targets.rows[row], Click::Nothing);

    let scroll = compose::list_geom(&view).unwrap().clamp(row as i64);
    let plain = frames(&camp, mood, scroll, [0.0, 0.0]);
    let hit = plain.hits.iter().find(|h| h.tip.as_deref() == Some(&*format!("{name}\n{desc}"))).expect("the badge");
    assert_eq!(hit.target, Target::Info);
    let [x, y, w, h] = hit.rect;
    assert!(plain.cmds.iter().any(|c| matches!(c, Cmd::Text { text, at, .. } if *text == name && at[0] > x && at[0] + measure(text) < x + w && at[1] > y && at[1] < y + h)));
    let tooltip = |pointer| {
        frames(&camp, mood, scroll, pointer).cmds.into_iter().find_map(|c| match c {
            Cmd::Tooltip(lines) => Some(lines),
            _ => None,
        })
    };
    let lines = tooltip([x + 3.0, y + h / 2.0]).expect("a tooltip over the badge");
    assert_eq!(lines[0], name);
    assert_eq!(lines[1..].join(" "), desc);
    assert!(lines[1..].iter().all(|l| measure(l) <= 200.0));
    assert_eq!(tooltip([x + w + 1.0, y + h / 2.0]), None);
}

#[test]
fn overview_shows_mood_needs_and_traits_with_hover() {
    let (mut camp, _, worker) = camp();
    camp.colonists[0].traits = vec![crate::core::people::Trait::Diligent];
    let (p, _) = built(&camp, Screen::Colonist(worker), &Live::default());
    let texts = texts_of(&p);
    assert!(texts.iter().any(|t| t == "Mood"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Food"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Rest"), "{texts:?}");
    let trait_name = crate::core::people::Trait::Diligent.name_line().to_english();
    assert!(p.rows.iter().any(|r| matches!(r, Row::Pills(pills) if pills.iter().any(|x| en(&x.label) == trait_name && x.tip.is_some()))), "the trait is a badge that explains itself");
}

#[test]
fn non_member_gets_readonly_card_with_no_tabs_or_actions() {
    let (camp, _, worker) = camp();
    let stranger = 0xBEEF;
    assert!(!camp.admits(stranger));
    for screen in [Screen::Colonist(worker), Screen::ColonistTab(worker, 2)] {
        let (view, targets) = build::view(&camp, screen, stranger, &Live::default(), 0).expect("readonly card");
        let Body::Colonist(p) = &view.body else { panic!("expected paper view") };
        assert!(!p.back);
        assert!(registry::shown(Window::Body, view.hidden_tabs).next().is_none());
        assert!(p.rows.iter().all(|r| !r.pressable()));
        assert!(targets.rows.iter().all(|c| *c == Click::Nothing));
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperTab, 0)), None);
        assert_eq!(build::resolve(&targets, Id::new(Act::Back, 0)), None);
        assert_eq!(build::resolve(&targets, Id::new(Act::Close, 0)), Some(Click::Close));
        assert_eq!(View::decode(&view.encode()), Some(view));
    }
}

#[test]
fn health_tab_shows_pain_illnesses_wounds_and_affected_capacities() {
    let (mut camp, _, worker) = camp();
    hurt(&mut camp, 0);
    let leg = camp.colonists[0].body.find(Kind::Leg, Side::Left).unwrap();
    camp.colonists[0].body.hurt(leg, 6.0, crate::core::body::Damage::Cut);
    camp.colonists[0].body.parts[leg].injuries[0].infection = Some(crate::core::body::Infection { severity: 0.4, immunity: 0.2, tended_left: 0.0, tended_q: None });
    camp.colonists[0].poison = Some(crate::core::poison::Poison { start: 0 });
    camp.rt.last_tick = Some(100);
    let (p, _) = built(&camp, super::body::open(worker, &super::body::BODY), &Live::default());
    let texts: Vec<String> = texts_of(&p).into_iter().chain(tips_of(&p.rows)).collect();
    assert!(texts.iter().any(|t| t == "Pain"), "{texts:?}");
    assert!(p.rows.iter().any(|r| matches!(r, Row::Tiles(tiles) if tiles.iter().any(|t| en(&t.label) == "Consciousness" && en(&t.value).contains('%') && t.pct.is_some()))), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Illnesses and conditions"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Food poisoning")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("infection: 40%")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Bleeding"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Affects: Moving"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Missing and artificial parts"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Fitted: wooden arm") && texts.iter().any(|t| t == "Affects: Manipulation"), "{texts:?}");
}

#[test]
fn issues_tab_lists_current_problems_and_clears_when_healthy() {
    let (mut camp, _, worker) = camp();
    camp.colonists[0].bed = Some([1, 64, 1]);
    let issues = super::body::open(worker, &super::body::ISSUES);
    let (p, _) = built(&camp, issues, &Live::default());
    assert_eq!(texts_of(&p), vec!["No current issues", "Fed, rested and healthy."]);

    camp.colonists[0].bed = None;
    camp.colonists[0].hunger = 25.0;
    camp.colonists[0].mood = -60;
    let leg = camp.colonists[0].body.find(Kind::Leg, Side::Left).unwrap();
    camp.colonists[0].body.hurt(leg, 5.0, crate::core::body::Damage::Cut);
    camp.colonists[0].thoughts.add(&crate::core::thoughts::SLEPT_OUTSIDE, 0, &[]);
    camp.rt.last_tick = Some(100);
    let (p, _) = built(&camp, issues, &Live::default());
    let texts = texts_of(&p);
    assert!(texts.iter().any(|t| t == "Hungry"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "No bed assigned"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Bleeding"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Untended wounds")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Mental break risk"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Unhappy because"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Slept outside"), "{texts:?}");
}

#[test]
fn gear_tab_shows_five_slots_with_give_and_take_buttons() {
    use crate::core::Slot;
    let (camp, _, worker) = camp();
    let gear = super::body::open(worker, &super::body::GEAR);
    let live = Live {
        gear: vec![(worker, vec![(Slot::Head, "minecraft:iron_helmet".into()), (Slot::MainHand, "minecraft:iron_sword".into())])],
        ..Default::default()
    };
    let (p, t) = built(&camp, gear, &live);
    for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet, Slot::MainHand] {
        let idx = row_of(&t, &Click::GearSlot { id: worker, slot }).expect("gear slot button");
        let Row::Choice { title, sub, options, .. } = &p.rows[idx] else { panic!("expected an entry") };
        assert!(options[0].enabled);
        let (title, sub, label) = (en(title), en(sub), en(&options[0].label));
        match slot {
            Slot::Head | Slot::MainHand => {
                let (what, item) = if slot == Slot::Head { ("Head", "iron helmet") } else { ("Weapon", "iron sword") };
                assert!(sub.contains(what) && title.to_lowercase().contains(item), "{title}, {sub}");
                assert_eq!(label, "Take");
            }
            _ => {
                assert!(sub.contains("Empty") && !title.is_empty(), "{title}, {sub}");
                assert_eq!(label, "Give");
            }
        }
    }
}

fn one_row(body: fn(PaperView) -> Body, row: Row) -> View {
    let paper = PaperView { offer_base: 0, tab: 0, title: Txt::lit("t"), sub: Txt::lit("s"), row_h: 20, rows: vec![row], back: true };
    View { title: Txt::lit("t"), scroll: 0, manage: true, edit_perms: true, hidden_tabs: 0, extra_tabs: Vec::new(), body: body(paper) }
}

fn mc_frame(view: &View, lang_name: &str) -> Frame {
    let dict = lang(lang_name);
    let tr = |k: &str| dict.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    compose(view, 0, &Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None })
}

#[test]
fn a_long_compound_word_stays_inside_its_column() {
    let word = "Holzfällerhüttenerweiterung";
    let row = Row::Part { label: Txt::lit(word), depth: 0, pct: 50, state: PartState::Natural, note: None, act: true };
    let f = mc_frame(&one_row(Body::Colonist, row), "de_de");
    let bar_left = f.cmds.iter().find_map(|c| match c { Cmd::Fill { rect, argb: 0xFF3B2F1A } => Some(rect[0]), _ => None }).expect("the health bar");
    let lines: Vec<(&str, f32)> = f.cmds.iter().filter_map(|c| match c {
        Cmd::Text { text, at, .. } if text.starts_with("Holz") => Some((text.as_str(), at[0] + mc_measure(text))),
        _ => None,
    }).collect();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|(_, right)| *right <= bar_left), "bar at {bar_left}: {lines:?}");
}

#[test]
fn a_row_taller_than_the_list_does_not_extend_below_it() {
    let geom = ListGeom::variable([0.0, 0.0, 100.0, 50.0], 10.0, vec![80.0]);
    let r = geom.row_rect(0, 0).expect("the only row");
    assert!(r[1] + r[3] <= 50.0, "{r:?}");
}

#[test]
fn goods_text_never_runs_under_the_row_buttons() {
    let button = |label: &str| RowButton { label: Txt::lit(label), tip: None, right: false, enabled: true, marked: false };
    let row = Row::Goods {
        icon: "minecraft:bread".into(),
        title: Txt::lit("Holzbrett"),
        sub: Txt::lit(""),
        value: Txt::lit("x100000"),
        tone: Tone::Ink,
        buttons: vec![button("Gliedmaßen entfernen"), button("Behandlung abbrechen")],
        tip: None,
    };
    let f = mc_frame(&one_row(Body::Operations, row), "de_de");
    let first_button = f.hits.iter().filter(|h| matches!(h.target, Target::Send(i) if i.act == Act::SheetRow)).map(|h| h.rect[0]).fold(f32::INFINITY, f32::min);
    assert!(first_button.is_finite());
    let at_of = |want: &str| f.cmds.iter().find_map(|c| match c { Cmd::Text { text, at, .. } if text == want => Some(*at), _ => None }).expect("the text");
    let right = at_of("Holzbrett")[0] + mc_measure("Holzbrett");
    let controls = at_of("x100000")[0].min(first_button);
    assert!(right <= controls, "title ends at {right}, the controls start at {controls}");
    for want in ["Holzbrett", "x100000"] {
        let [x, y] = at_of(want);
        for h in f.hits.iter().filter(|h| matches!(h.target, Target::Send(i) if i.act == Act::SheetRow)) {
            let [bx, by, bw, bh] = h.rect;
            assert!(x + mc_measure(want) <= bx || x >= bx + bw || y + 8.0 <= by || y >= by + bh, "{want} runs under {:?}", h.rect);
        }
    }
}

#[test]
fn every_side_tab_is_pressed_exactly_where_it_is_painted() {
    let (camp, wp, _) = camp();
    let view = build::view(&camp, Screen::HutTab(wp, 1), camp.owner, &Live::default(), 0).unwrap().0;
    let f = mc_frame(&view, "en_us");
    let tabs: Vec<_> = f.hits.iter().filter(|h| matches!(h.target, Target::Send(i) if i.act == Act::PaperTab)).map(|h| h.rect).collect();
    assert!(!tabs.is_empty());
    for hit in tabs {
        assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Sprite { dst, .. } if *dst == hit)), "no sprite painted at {hit:?}");
    }
}

#[test]
fn a_placed_orders_german_cancel_label_is_whole() {
    let row = Row::PlacedOrder { title: Txt::lit("Hof"), sub: Txt::lit("12%"), priority: 0, can_cancel: true, manage: true, pct: 12, tip: None };
    let f = mc_frame(&one_row(Body::Build, row), "de_de");
    let cancel = lang("de_de")["ui.foundry_settlements.build_cancel"].as_str().unwrap().to_owned();
    assert!(f.cuts.iter().all(|c| c.full != cancel), "{:?}", f.cuts);
}

#[test]
fn a_four_digit_trade_quantity_is_whole() {
    let row = Row::Trade { icon: "minecraft:bread".into(), title: Txt::lit("Brot"), colony: 1000, trader: 1000, price: Txt::lit("3"), price_tone: Tone::Ink, qty: 1000, accepted: true, enabled: true, tip: None };
    let f = mc_frame(&one_row(Body::Trade, row), "de_de");
    assert!(f.cuts.iter().all(|c| c.full != "+1000"), "{:?}", f.cuts);
}

/// Every window of the hut, the body sheet and the colony sheets, for the owner and a friend.
pub(crate) fn every_window() -> Vec<(View, String)> {
    let sheets = super::sheet_tests::fixture();
    let mut windows: Vec<(View, String)> = all_screens()
        .into_iter()
        .map(|(camp, screen)| (build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0, format!("{screen:?}")))
        .collect();
    for who in [sheets.camp.owner, super::sheet_tests::FRIEND] {
        windows.extend(sheets.screens().into_iter().map(|screen| (build::view(&sheets.camp, screen, who, &sheets.live, 0).unwrap().0, format!("{screen:?}"))));
    }
    windows
}

/// Where the menu centres its 420 x 244 layout on a screen.
pub(crate) fn centred(screen: [f32; 2]) -> [f32; 2] {
    [((screen[0] - 420.0) / 2.0).floor(), ((screen[1] - 244.0) / 2.0).floor()]
}

#[test]
fn controls_stay_on_screen_match_their_paint_and_reach_every_row() {
    let tr = english();
    for (view, name) in &every_window() {
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        for screen in [[1120.0f32, 630.0f32], [746.0, 420.0], [560.0, 315.0], [427.0, 240.0], [321.0, 241.0]] {
            // Orders (with Requests, Rooms and Work) keeps the design's size: it isn't fitted to a narrow screen yet.
            if screen[0] < 420.0 && !compose::reflows(view) {
                continue;
            }
            let [ox, oy] = compose::paper_origin(view, centred(screen), screen);
            let first = compose::compose_at_sized(view, 0, 0, screen, &env);
            let geom = first.list.as_ref().map(|l| l.geom.clone());
            let max = geom.as_ref().map_or(0, |g| g.max_scroll());
            if let Some(g) = &geom {
                let seen: std::collections::BTreeSet<usize> = (0..=max).flat_map(|s| g.window(s)).collect();
                assert_eq!(seen.len(), view.rows(), "{name} {screen:?}: rows never shown");
                assert_eq!(g.window(max).end, view.rows(), "{name} {screen:?}: the last row at max scroll");
                for row in 0..view.rows() {
                    assert!(g.row_height(row) <= g.rect[3], "{name} {screen:?}: row {row} is taller than the list");
                }
            }
            for scroll in 0..=max {
                let f = compose::compose_at_sized(view, scroll, 0, screen, &env);
                for h in &f.hits {
                    let [x, y, w, height] = h.rect;
                    assert!(x >= 0.0 && y >= 0.0 && x + w <= f.size[0] && y + height <= f.size[1], "{name} {screen:?}: {h:?} outside the window");
                    assert!(ox + x >= 0.0 && oy + y >= 0.0 && ox + x + w <= screen[0] && oy + y + height <= screen[1], "{name}: {h:?} off a {screen:?} screen");
                }
                for c in &f.cmds {
                    if let Cmd::Sprite { tex, dst } = c
                        && tex.starts_with("builder_button")
                    {
                        assert!(f.hits.iter().any(|h| h.rect == *dst), "{name} {screen:?}: {tex} at {dst:?} has no matching hit");
                    }
                }
            }
        }
    }
}

#[test]
fn a_321_by_241_screen_shows_close_and_every_tab_where_they_are_pressed() {
    let screen = [321.0, 241.0];
    let tr = english();
    for (view, name) in every_window().into_iter().filter(|(v, _)| compose::reflows(v)) {
        let f = compose::compose_at_sized(&view, 0, 0, screen, &Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
        assert_eq!(f.size, screen, "{name}");
        assert_eq!(compose::paper_origin(&view, centred(screen), screen), [0.0, 0.0], "{name}");
        let sent = |act: Act| f.hits.iter().filter_map(move |h| if let Target::Send(i) = h.target && i.act == act { Some((i.row, h.rect)) } else { None });
        let mut tabs: Vec<_> = sent(Act::PaperTab).chain(sent(Act::SheetTab)).collect();
        // The rail has the first tab of each group; the open group's tabs stand in the header.
        let nav = view.body.strip().map(|w| registry::nav(w, view.hidden_tabs, &view.extra_tabs)).unwrap_or_default();
        let header: Vec<_> = tabs.iter().filter(|(_, rect)| rect[0] > 32.0).map(|(row, _)| *row).collect();
        let rail: Vec<_> = tabs.iter().filter(|(_, rect)| rect[0] <= 32.0).map(|(row, _)| *row).collect();
        assert_eq!(rail, nav.iter().map(|g| u16::from(g.tabs[0].slot)).collect::<Vec<_>>(), "{name}: every group");
        assert!(header.is_empty() || nav.iter().any(|g| g.tabs.iter().map(|t| u16::from(t.slot)).eq(header.iter().copied())), "{name}: {header:?}");
        tabs.extend(sent(Act::Close));
        for (_, [x, y, w, h]) in tabs {
            assert!(x >= 0.0 && y >= 0.0 && x + w <= screen[0] && y + h <= screen[1], "{name}: {:?} off the screen", [x, y, w, h]);
            let within = |r: &[f32; 4]| r[0] >= x && r[1] >= y && r[0] + r[2] <= x + w && r[1] + r[3] <= y + h && r[2] >= w - 2.0 && r[3] >= h - 3.0;
            assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Sprite { dst: r, .. } | Cmd::Fill { rect: r, .. } if within(r))), "{name}: nothing painted at {:?}", [x, y, w, h]);
        }
        assert_eq!(sent(Act::Close).count(), 1, "{name}");
    }
}

#[test]
fn the_design_is_unchanged_wherever_it_fits_and_before_the_screen_is_known() {
    let tr = english();
    let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
    for (view, name) in every_window() {
        for screen in [[0.0, 0.0], [420.0, 244.0], [427.0, 260.0], [1120.0, 630.0]] {
            assert_eq!(compose::compose_at_sized(&view, 1, 0, screen, &env), compose::compose_at(&view, 1, 0, &env), "{name} {screen:?}");
            assert_eq!(compose::paper_origin(&view, [7.0, 3.0], screen), [7.0, 3.0], "{name} {screen:?}");
        }
    }
}

#[test]
fn a_row_taller_than_the_list_draws_and_presses_nothing_below_it() {
    let row = Row::Text { text: Txt::lit("Brot ".repeat(400)), tone: Tone::Ink };
    let view = one_row(Body::Letter, row);
    let f = mc_frame(&view, "en_us");
    let [_, y, _, h] = f.list.as_ref().map(|l| l.geom.rect).unwrap_or_else(|| compose::list_geom(&view).unwrap().rect);
    let lines: Vec<f32> = f.cmds.iter().filter_map(|c| match c { Cmd::Text { text, at, .. } if text.starts_with("Brot") => Some(at[1]), _ => None }).collect();
    assert!(!lines.is_empty() && lines.iter().all(|top| top + 8.0 <= y + h), "{lines:?}");
}

#[test]
fn a_crowded_faction_page_stays_above_the_footer_on_the_smallest_screen() {
    let (camp, _, _) = camp();
    let screen = [320.0, 240.0];
    let footer = screen[1] - 28.0;
    let beliefs = ["Ahnenverehrung"; 5].join(", ");
    for language in ["en_us", "de_de"] {
        let dict = lang(language);
        let tr = |k: &str| dict.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        for (pane, has_camp, filled) in (0..3).flat_map(|p| [(p, false, false), (p, true, false), (p, true, true)]) {
            let case = format!("{language} pane {pane} camp {has_camp} filled {filled}");
            let mut view = build::view(&camp, Screen::Factions { faction: 0, pane }, camp.owner, &Live::default(), 0).expect("a window").0;
            let Body::Factions(page) = &mut view.body else { panic!("not the factions window") };
            page.has_camp = has_camp;
            let detail = page.detail.as_mut().expect("a faction");
            detail.beliefs = vec![Txt::lit("Ahnenverehrung"); 5];
            detail.recent = if filled { vec![RecentRow { day: 3, delta: -12, why: Txt::lit("Raid") }; 6] } else { Vec::new() };
            detail.colonies = if filled { vec![ColonyRow { name: "Nordhafen".into(), distance: 900, dir: 0, state: Txt::lit("ok") }; 6] } else { Vec::new() };
            let f = compose::compose_at_sized(&view, 0, 0, screen, &env);
            assert!(f.hits.iter().any(|h| h.rect[1] == footer && matches!(h.target, Target::Send(i) if i.act == Act::Close)), "{case}: no Close");
            for h in f.hits.iter().filter(|h| h.rect[1] != footer) {
                assert!(h.rect[1] + h.rect[3] <= footer, "{case}: {h:?} runs into the footer");
            }
            for c in &f.cmds {
                if let Cmd::Text { text, at, .. } = c {
                    assert!(at[1] >= footer || at[1] + 8.0 <= footer, "{case}: {text:?} at {at:?} runs into the footer");
                }
            }
            if let Some(list) = &f.list {
                assert!(list.geom.rect[3] >= 42.0, "{case}: the scrollbar does not fit {:?}", list.geom.rect);
            }
            let drawn = f.cmds.iter().filter(|c| matches!(c, Cmd::Text { text, .. } if text.contains("Ahnenverehrung"))).count();
            assert!(drawn == 5 || f.hits.iter().any(|h| h.tip.as_deref() == Some(beliefs.as_str())), "{case}: beliefs lost");
        }
        for (screen, rows, pane) in [screen, [420.0, 244.0]].into_iter().flat_map(|s| [6, 64].into_iter().flat_map(move |n| (0..3).map(move |p| (s, n, p)))) {
            let case = format!("{language} {screen:?} pane {pane} with {rows} rows");
            let mut view = build::view(&camp, Screen::Factions { faction: 0, pane }, camp.owner, &Live::default(), 0).expect("a window").0;
            let Body::Factions(page) = &mut view.body else { panic!("not the factions window") };
            page.has_camp = true;
            let detail = page.detail.as_mut().expect("a faction");
            detail.beliefs = vec![Txt::lit("Ahnenverehrung"); 5];
            detail.recent = (0..rows).map(|i| RecentRow { day: i, delta: -12, why: Txt::lit("x") }).collect();
            detail.relations = (0..rows).map(|i| RelationRow { name: format!("n{i}"), status: 1, status_name: Txt::lit("ok") }).collect();
            detail.colonies = (0..rows).map(|i| ColonyRow { name: format!("c{i}"), distance: 900, dir: 0, state: Txt::lit("ok") }).collect();
            let max = compose::compose_at_sized(&view, 0, 0, screen, &env).list.map_or(0, |l| l.geom.max_scroll());
            let f = compose::compose_at_sized(&view, max, 0, screen, &env);
            assert_eq!(f.scroll, max, "{case}: the scroll is not kept");
            let last = rows - 1;
            let marker = [format!(" {last}  "), format!("n{last}"), format!("c{last}")][usize::from(pane)].clone();
            assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text.contains(&marker))), "{case}: the last row is not drawn");
            for h in &f.hits {
                if let Target::Send(id) = h.target
                    && matches!(id.act, Act::Close | Act::FactionGift)
                {
                    assert_eq!(usize::from(id.scroll), max, "{case}: {h:?}");
                }
            }
        }
    }
}

#[test]
fn a_split_word_keeps_every_mark_with_its_letter() {
    let tr = english();
    for word in ["e\u{301}".repeat(60), "\u{645}\u{64F}\u{62D}\u{64E}\u{645}\u{651}\u{64E}\u{62F}".repeat(12)] {
        let view = one_row(Body::Letter, Row::Text { text: Txt::lit(word.clone()), tone: Tone::Ink });
        for glyph in [7.0f32, 8.0, 9.0, 10.0, 11.0] {
            let measure = move |s: &str| s.chars().count() as f32 * glyph;
            let f = compose(&view, 0, &Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
            let lines: Vec<&str> = f.cmds.iter().filter_map(|c| match c { Cmd::Text { text, .. } if word.contains(text.as_str()) => Some(text.as_str()), _ => None }).collect();
            assert!(lines.len() > 1 && lines.concat() == word, "{glyph}: {lines:?}");
            assert!(lines.iter().all(|l| !l.starts_with(['\u{301}', '\u{64E}', '\u{64F}', '\u{651}'])), "{glyph}: {lines:?}");
        }
    }
}

/// `paper_pin.txt` holds the widget places of the full-size windows; `FOUNDRY_UI_PIN=1` rewrites it.
#[test]
fn full_size_widgets_stand_where_they_did_before_small_screens() {
    let (mut camp, wp, worker) = camp();
    hurt(&mut camp, 0);
    let tr = english();
    let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
    let screens = [Screen::Hut(wp), Screen::HutTab(wp, 1), Screen::HutTab(wp, 2), Screen::Colonist(worker), Screen::ColonistTab(worker, 1), Screen::Camp, Screen::Citizens, Screen::Permissions(2), Screen::Prison, Screen::Factions { faction: 0, pane: 0 }, Screen::Stock, Screen::Trade];
    let mut windows: Vec<(String, View)> = screens.iter().map(|&s| (format!("{s:?}"), build::view(&camp, s, camp.owner, &Live::default(), 0).expect("a window").0)).collect();
    let trade = Row::Trade { icon: "minecraft:bread".into(), title: Txt::lit("Bread"), colony: 4, trader: 9, price: Txt::lit("3"), price_tone: Tone::Ink, qty: 1, accepted: true, enabled: true, tip: None };
    let button = RowButton { label: Txt::lit("Sell"), tip: None, right: false, enabled: true, marked: false };
    let goods = Row::Goods { icon: "minecraft:bread".into(), title: Txt::lit("Bread"), sub: Txt::lit("x4"), value: Txt::lit("12"), tone: Tone::Ink, buttons: vec![button.clone(), button], tip: None };
    let placed = Row::PlacedOrder { title: Txt::lit("Farm"), sub: Txt::lit("12%"), priority: 0, can_cancel: true, manage: true, pct: 12, tip: None };
    windows.extend([("trade row".to_owned(), one_row(Body::Trade, trade)), ("goods row".to_owned(), one_row(Body::Trade, goods)), ("placed row".to_owned(), one_row(Body::Build, placed))]);
    let mut now = String::new();
    for (name, view) in windows {
        let f = compose(&view, 0, &env);
        now.push_str(&format!("== {name} {:?} list {:?}\n", f.size, f.list.as_ref().map(|l| l.geom.rect)));
        for h in &f.hits {
            now.push_str(&format!("  {:?} {:?}\n", h.rect, h.target));
        }
    }
    rewrite("src/core/ui/paper_pin.txt", "FOUNDRY_UI_PIN", &now);
    let want = std::fs::read_to_string(root().join("src/core/ui/paper_pin.txt")).unwrap().replace("\r\n", "\n");
    for (n, (got, want)) in now.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {} of paper_pin.txt", n + 1);
    }
    assert_eq!(now.lines().count(), want.lines().count());
}
