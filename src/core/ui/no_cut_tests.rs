//! Layout regression test: lays out every paper screen and tab in `en_us` and `de_de` with the
//! real Minecraft default font measure at default GUI scale and fails on any ellipsized button or
//! row text (except fixed table cells, which must carry a hover tooltip with the full text).

use super::build;
use super::compose::{self, Env, Frame, StockFilter, StockSort};
use super::paper_tests::camp;
use super::view::{Body, View};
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
