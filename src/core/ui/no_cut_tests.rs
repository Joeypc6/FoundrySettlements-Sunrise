//! Layout regression test: lays out every paper screen and tab in `en_us` and `de_de` with the
//! real Minecraft default font measure at default GUI scale and fails on any ellipsized button or
//! row text (except fixed table cells, which must carry a hover tooltip with the full text).

use super::build;
use super::compose::{self, Cmd, Env, Frame, StockFilter, StockSort};
use super::list::Rect;
use super::paper::{PaperView, PartState, Row, RowButton, Tone};
use super::paper_tests::camp;
use super::view::{Body, Txt, View};
use crate::core::body::{Kind, Side};
use crate::core::camp::Camp;
use crate::core::downed_fate::Kidnapped;
use crate::core::kidnap::{Demand, KidnappedRecord};
use crate::core::kinship::{Tie, TieKind};
use crate::core::screens::{Live, Screen};
use crate::core::{ColonistId, Work, blueprint};
use std::collections::HashMap;
use std::path::PathBuf;

/// Exact advance widths for ASCII 32..=126 from Minecraft's default bitmap font (`ascii.png`).
const ASCII_WIDTHS: [u8; 95] = [
    4, 2, 4, 6, 6, 6, 6, 2, 4, 4, 4, 6, 2, 6, 2, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 2, 2, 5, 6, 5, 6,
    7, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 4, 6, 6,
    3, 6, 6, 6, 6, 6, 5, 6, 6, 2, 6, 5, 3, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 4, 2, 4, 7,
];

/// Real Minecraft default font width at 1x GUI scale (matching `DrawContext::text_width`).
pub(crate) fn mc_measure(s: &str) -> f32 {
    s.chars()
        .map(|c| match c {
            ' '..='~' => f32::from(ASCII_WIDTHS[(c as usize) - 32]),
            '°' => 5.0,
            '·' => 2.0,
            'Ä' | 'Ö' | 'Ü' | 'ß' | 'ä' | 'ö' | 'ü' | '…' => 6.0,
            '–' => 7.0,
            '—' => 9.0,
            '→' => 8.0,
            _ => 6.0,
        })
        .sum()
}

fn load_lang(name: &str) -> HashMap<String, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("assets/foundry_settlements/lang/{name}.json"));
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v.as_object()
        .unwrap()
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
        .collect()
}

fn hut(camp: &mut Camp, work: Work) -> u32 {
    let at = [40 + 20 * work.index() as i32, 64, 40];
    let order = camp.place_order(blueprint::hut(work, 1), at, 0, None, &[], None).unwrap();
    camp.finish_order(order, 1);
    camp.workplaces.last().unwrap().id
}

fn rich_fixture() -> (Camp, Live, Vec<Screen>) {
    let (mut camp, farm, worker) = camp();
    // Body parts: missing finger, fitted bionic arm, surgery bill.
    let body = &mut camp.colonists[0].body;
    let finger = body.find(Kind::Finger, Side::Left).unwrap();
    body.parts[finger].state = crate::core::body::State::Missing;
    let eye = camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap();
    let part = crate::core::surgery::PartRef::of(&camp.colonists[0].body, eye).unwrap();
    camp.add_bill(worker, part, crate::core::surgery::OpKind::Remove, None).unwrap();

    // Social ties and bonds.
    let other: ColonistId = camp.colonists[1].id;
    camp.kin.push(Tie { a: worker, b: other, kind: TieKind::Lover });
    camp.colonists[0].bonds.colonists.insert(other.0, 55);

    // Kidnapped colonist with Bloody Antler Host, ransom demand, and rumour letter.
    let mut captive = camp.colonists[1].clone();
    captive.id = ColonistId(99);
    captive.name = "Bram".into();
    let look = captive.look_id();
    let faction_id = if let Some(f) = camp.factions.list.first_mut() {
        f.name = "Bloody Antler Host".into();
        f.id
    } else {
        0
    };
    let info = Kidnapped {
        record_id: 42,
        name: "Bram".into(),
        faction: faction_id,
        by_kind: "raider".into(),
        since: 0,
        ransom: 80,
        demanded: true,
    };
    let mut rec = KidnappedRecord::new(info, captive, look, 0);
    rec.demand = Some(Demand { amount: 80, until: 48 });
    camp.kidnapped.push(rec);
    camp.kidnapped[0].rumour = Some(crate::core::kidnap::Rumour { due: 0 });
    crate::core::rumour::deliver_with_claim_check(&mut camp, 42, 91_2026, 49_000, true, |_| false).unwrap();
    camp.kin.push(Tie { a: worker, b: ColonistId(99), kind: TieKind::Sibling });

    // Research + extra huts.
    for n in crate::core::research_tree::tree().unlockers("tailor") {
        camp.research.grant(n.id.as_str());
    }
    let builder = hut(&mut camp, Work::Build);
    let fisher = hut(&mut camp, Work::Fish);
    let tailor = hut(&mut camp, Work::Tailor);
    let graveyard = hut(&mut camp, Work::Haul);
    camp.workplaces.last_mut().unwrap().building = "graveyard".into();
    camp.burials.push(crate::core::corpses::Burial {
        name: "Ada".into(),
        grave: [3, 64, 0],
        died: 3 * crate::core::thoughts::DAY,
        buried: 0,
        hut: Some(graveyard),
    });

    let live = Live {
        health: vec![(worker, 14.0, 20.0)],
        stock: [
            ("minecraft:bread".to_owned(), 12),
            ("minecraft:oak_planks".to_owned(), 64),
            ("minecraft:iron_ingot".to_owned(), 18),
        ]
        .into_iter()
        .collect(),
        ..Default::default()
    };

    let mut screens = vec![Screen::Hut(farm), Screen::Colonist(worker), Screen::Letter(42)];
    screens.extend((0..5).map(|t| Screen::HutTab(farm, t)));
    screens.extend([
        Screen::HutTab(builder, 0),
        Screen::HutTab(builder, 3),
        Screen::HutTab(fisher, 3),
        Screen::HutTab(tailor, 4),
        Screen::HutTab(graveyard, 0),
    ]);
    screens.extend((0..9).map(|t| Screen::ColonistTab(worker, t)));
    screens.extend([
        Screen::Camp,
        Screen::Citizens,
        Screen::Work,
        Screen::Orders,
        Screen::Stock,
        Screen::Requests,
        Screen::WorkOrders(0),
        Screen::Research,
        Screen::Rooms,
        Screen::Permissions(2),
        Screen::Activity,
        Screen::Trade,
        Screen::Bench,
        Screen::Operations(worker),
        Screen::Prison,
        Screen::Arrest,
        Screen::Factions { faction: 0, pane: 0 },
        Screen::Factions { faction: 0, pane: 1 },
        Screen::Factions { faction: 0, pane: 2 },
        Screen::Animals(0),
        Screen::Golems,
        Screen::Infestation,
        Screen::Reactivate { pos: [0, 64, 0] },
    ]);
    (camp, live, screens)
}

fn check_frame(label: &str, frame: &Frame, failures: &mut Vec<String>) {
    for cut in &frame.cuts {
        if !cut.table_cell {
            failures.push(format!("{label}: cut non-table text {:?} -> {:?}", cut.full, cut.shown));
        } else {
            let center = [cut.rect[0] + cut.rect[2] / 2.0, cut.rect[1] + cut.rect[3] / 2.0];
            let tip = frame.hit_at(center).and_then(|h| h.tip.as_deref());
            match tip {
                Some(t) if !t.is_empty() && t.contains(cut.full.as_str()) => {}
                Some(t) => failures.push(format!(
                    "{label}: table cell cut {:?} -> {:?}, tooltip {:?} lacks full text",
                    cut.full, cut.shown, t
                )),
                None => failures.push(format!(
                    "{label}: table cell cut {:?} -> {:?}, missing hover tooltip at {:?}",
                    cut.full, cut.shown, center
                )),
            }
        }
    }
}

fn check_view(lang: &str, name: &str, view: &View, tr: &dyn Fn(&str) -> Option<String>, failures: &mut Vec<String>) {
    let env = Env { measure: &mc_measure, tr, pointer: [0.0, 0.0], pressed: None };
    let first = compose::compose(view, 0, &env);
    let max_scroll = first.list.as_ref().map_or(0, |l| l.geom.max_scroll());
    check_frame(&format!("{lang} {name} scroll=0"), &first, failures);
    for scroll in 1..=max_scroll {
        let f = compose::compose(view, scroll, &env);
        check_frame(&format!("{lang} {name} scroll={scroll}"), &f, failures);
    }
    if matches!(view.body, Body::Stock(_)) {
        for sort in [StockSort::Count, StockSort::Name] {
            let filter = StockFilter { query: "", sort, focused: false };
            let f = compose::compose_stock(view, 0, filter, &env);
            check_frame(&format!("{lang} {name} sort={sort:?}"), &f, failures);
        }
    }
}

#[test]
fn mc_measure_matches_default_font() {
    assert_eq!(mc_measure("Ask a friendly faction (-10 goodwill)"), 182.0);
    assert_eq!(mc_measure("Ask a friendly faction (-10 goo..."), 164.0);
    assert_eq!(mc_measure("Kidnapped by Bloody Antler Host"), 164.0);
    assert_eq!(mc_measure("Kidnapped by Bloody Antler Ho..."), 160.0);
}

#[test]
fn no_paper_screen_or_tab_cuts_text_in_en_us_and_de_de() {
    let (camp, live, screens) = rich_fixture();
    let mut failures = Vec::new();

    for lang_name in ["en_us", "de_de"] {
        let dict = load_lang(lang_name);
        let tr = |k: &str| dict.get(k).cloned();

        for &screen in &screens {
            let Some((view, _)) = build::view(&camp, screen, camp.owner, &live, 0) else {
                continue;
            };
            check_view(lang_name, &format!("{screen:?}"), &view, &tr, &mut failures);
        }

        // Also test populated sample screens (Overview, Citizens, Permissions, Prison, Arrest, Orders, Requests, Rooms, Research).
        for (name, view) in [
            ("sample_overview", super::tests::sample_overview()),
            ("sample_citizens", super::tests::sample_citizens(8)),
            ("sample_permissions", super::tests::sample_permissions(true)),
            ("sample_prison", super::tests::sample_prison(true)),
            ("sample_arrest", super::tests::sample_arrest(6)),
            ("sample_orders", super::lane_c_tests::sample_orders(true, 6)),
            ("sample_requests", super::lane_c_tests::sample_requests(true, 6)),
            ("sample_rooms", super::lane_c_tests::sample_rooms(8, Some(0), true)),
            ("sample_research", super::lane_c_tests::sample_research(true, Some(1), super::research::NodeState::Running(45))),
        ] {
            check_view(lang_name, name, &view, &tr, &mut failures);
        }
    }

    assert!(
        failures.is_empty(),
        "found {} ellipsized text issue(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn overlap([ax, ay, aw, ah]: Rect, [bx, by, bw, bh]: Rect) -> bool {
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

/// Nothing leaves the window, no two texts or buttons lie on each other, and no text crosses a button's side.
fn check_layout(label: &str, frame: &Frame, failures: &mut Vec<String>) {
    let mut texts: Vec<(Rect, &str)> = Vec::new();
    let mut buttons: Vec<Rect> = Vec::new();
    for c in &frame.cmds {
        let r = match c {
            Cmd::Sprite { tex, dst } => {
                if tex.starts_with("builder_button") {
                    buttons.push(*dst);
                }
                *dst
            }
            Cmd::Fill { rect, .. } => *rect,
            Cmd::Text { at, text, .. } => {
                let r = [at[0], at[1], mc_measure(text), 8.0];
                texts.push((r, text));
                r
            }
            Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
            Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
        };
        if !(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= frame.size[0] && r[1] + r[3] <= frame.size[1]) {
            failures.push(format!("{label}: {c:?} outside {:?}", frame.size));
        }
    }
    for (i, &(a, text)) in texts.iter().enumerate() {
        for &(b, other) in &texts[i + 1..] {
            if overlap(a, b) {
                failures.push(format!("{label}: {text:?} at {a:?} lies on {other:?} at {b:?}"));
            }
        }
        for &b in &buttons {
            if overlap(a, b) && !(a[0] >= b[0] && a[0] + a[2] <= b[0] + b[2]) {
                failures.push(format!("{label}: {text:?} at {a:?} crosses the button {b:?}"));
            }
        }
    }
    for (i, &[x, y, w, h]) in buttons.iter().enumerate() {
        for &b in &buttons[i + 1..] {
            // Stacked 17 px buttons 16 px apart share one row of pixels by design.
            let a = [x, y, w, h - 1.0];
            if overlap(a, b) {
                failures.push(format!("{label}: buttons {a:?} and {b:?} lie on each other"));
            }
        }
    }
}

/// The rows with several columns, filled with long texts and large counts, and the Placed tab of real orders.
fn crowded_rows() -> Vec<(String, View)> {
    let paper = |rows: Vec<Row>| PaperView { offer_base: 0, tab: 0, title: Txt::lit("Bauen"), sub: Txt::lit("Ashford"), row_h: 20, rows, back: true };
    let view = |body: Body| View { title: Txt::lit("t"), scroll: 0, manage: true, edit_perms: true, hidden_tabs: 0, body };
    let trade = |qty: i32, stock: u32| Row::Trade { icon: "minecraft:bread".into(), title: Txt::lit("Verzauberter goldener Apfel"), colony: stock, trader: stock, price: Txt::lit("12"), price_tone: Tone::Ink, qty, accepted: true, enabled: true, tip: None };
    let button = |label: &str| RowButton { label: Txt::lit(label), tip: None, right: false, enabled: true, marked: false };
    let goods = Row::Goods { icon: "minecraft:bread".into(), title: Txt::lit("Holzfällerhüttenerweiterung"), sub: Txt::lit("Benötigt wooden arm"), value: Txt::lit("x100000"), tone: Tone::Bad, buttons: vec![button("Gliedmaßen entfernen"), button("Behandlung abbrechen")], tip: None };
    let build = |lock: Option<&str>| Row::Build { icon: "minecraft:bread".into(), title: Txt::lit("Holzfällerhüttenerweiterung"), cost: Txt::lit("8 oak log, 4 oak planks, 2 cobblestone"), lock: lock.map(Txt::lit), tip: None, act: true };
    let order = Row::PlacedOrder { title: Txt::lit("#12 Holzfällerhüttenerweiterung"), sub: Txt::lit("0/83 · Fehlt 8 oak log +5"), priority: 99, can_cancel: true, manage: true, tip: None };
    let part = |state: PartState| Row::Part { label: Txt::lit("Linker Ringfinger"), depth: 4, pct: 100, state, note: Some(Txt::lit("Holzfällerarmprothese")), act: true };
    let skill = Row::Skill { name: Txt::lit("Holzfällerhüttenerweiterung"), level: 99, prio: 4, xp: 100_000, act: true };

    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    let bp = crate::core::placement::block_blueprint("minecraft:oak_planks", "minecraft:oak_planks");
    let id = camp.place_order(bp, [4, 64, 0], 0, None, &[], None).unwrap();
    camp.rt.build_supply.set_order(id, vec![], vec![("minecraft:oak_log".into(), 8), ("minecraft:cobblestone".into(), 40)]);
    let live = Live { orders: vec![(id, 0, 83)], ..Default::default() };
    let placed = build::view(&camp, Screen::Build(crate::core::ui::build_window::PLACED_SLOT), camp.owner, &live, 0).unwrap().0;

    vec![
        ("placed".to_owned(), placed),
        ("crowded_trade".to_owned(), view(Body::Trade(paper(vec![trade(1000, 1000), trade(-1000, 1000), trade(1, 1), trade(0, 64)])))),
        ("crowded_goods".to_owned(), view(Body::Operations(paper(vec![goods])))),
        ("crowded_build".to_owned(), view(Body::Build(PaperView { row_h: 30, ..paper(vec![build(Some("Benötigt Forschung: Steinmetzarbeit und Zimmerei")), build(None), order]) }))),
        ("crowded_body".to_owned(), view(Body::Colonist(paper(vec![part(PartState::Fitted), part(PartState::Missing), part(PartState::Natural), skill])))),
    ]
}

#[test]
fn small_screens_lay_out_every_fitted_window_without_collisions_in_en_us_and_de_de() {
    let (camp, live, screens) = rich_fixture();
    let sheets = super::sheet_tests::fixture();
    let mut views: Vec<(String, View)> = screens.iter().filter_map(|&s| build::view(&camp, s, camp.owner, &live, 0).map(|(v, _)| (format!("{s:?}"), v))).collect();
    views.extend(sheets.screens().into_iter().map(|s| (format!("sheet {s:?}"), build::view(&sheets.camp, s, sheets.camp.owner, &sheets.live, 0).unwrap().0)));
    views.extend([
        ("sample_overview".to_owned(), super::tests::sample_overview()),
        ("sample_citizens".to_owned(), super::tests::sample_citizens(8)),
        ("sample_permissions".to_owned(), super::tests::sample_permissions(true)),
        ("sample_prison".to_owned(), super::tests::sample_prison(true)),
        ("sample_arrest".to_owned(), super::tests::sample_arrest(6)),
        ("empty_arrest".to_owned(), super::tests::sample_arrest(0)),
    ]);
    views.extend(crowded_rows());
    views.retain(|(_, v)| compose::reflows(v));

    let mut failures = Vec::new();
    for lang_name in ["en_us", "de_de"] {
        let dict = load_lang(lang_name);
        let tr = |k: &str| dict.get(k).cloned();
        let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        for (name, view) in &views {
            for screen in [[427.0, 240.0], [321.0, 241.0], [320.0, 240.0]] {
                let max = compose::compose_at_sized(view, 0, 0, screen, &env).list.map_or(0, |l| l.geom.max_scroll());
                for scroll in 0..=max {
                    let f = compose::compose_at_sized(view, scroll, 0, screen, &env);
                    let label = format!("{lang_name} {name} {screen:?} scroll={scroll}");
                    check_frame(&label, &f, &mut failures);
                    check_layout(&label, &f, &mut failures);
                }
            }
        }
    }
    failures.dedup();
    assert!(failures.is_empty(), "found {} layout issue(s):\n{}", failures.len(), failures.join("\n"));
}
