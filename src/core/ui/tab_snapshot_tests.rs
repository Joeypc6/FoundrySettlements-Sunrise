//! Every tab's strip, rows and clicks against `tab_snapshot.txt`; rewrite it with `FOUNDRY_UI_SNAPSHOT=1`.

use super::build::{self, Targets};
use super::compose::{Cmd, Env, Frame, Target, compose};
use super::paper_tests::{camp, english};
use super::view::{Body, View};
use crate::core::body::{Kind, Side};
use crate::core::camp::Camp;
use crate::core::kinship::{Tie, TieKind};
use crate::core::screens::{Click, Live, Screen};
use crate::core::{ColonistId, Work, blueprint};
use std::fmt::Write;

struct Fixture {
    camp: Camp,
    live: Live,
    screens: Vec<Screen>,
}

fn hut(camp: &mut Camp, work: Work) -> u32 {
    let at = [40 + 20 * work.index() as i32, 64, 40];
    let order = camp.place_order(blueprint::hut(work, 1), at, 0, None, &[], None).unwrap();
    camp.finish_order(order, 1);
    camp.workplaces.last().unwrap().id
}

fn fixture() -> Fixture {
    let (mut camp, farm, worker) = camp();
    let body = &mut camp.colonists[0].body;
    let finger = body.find(Kind::Finger, Side::Left).unwrap();
    body.parts[finger].state = crate::core::body::State::Missing;
    let eye = camp.colonists[0].body.find(Kind::Eye, Side::Left).unwrap();
    let part = crate::core::surgery::PartRef::of(&camp.colonists[0].body, eye).unwrap();
    camp.add_bill(worker, part, crate::core::surgery::OpKind::Remove, None).unwrap();
    let other: ColonistId = camp.colonists[1].id;
    camp.kin.push(Tie { a: worker, b: other, kind: TieKind::Lover });
    camp.colonists[0].bonds.colonists.insert(other.0, 55);
    for n in crate::core::research_tree::tree().unlockers("tailor") {
        camp.research.grant(n.id.as_str());
    }
    let builder = hut(&mut camp, Work::Build);
    let fisher = hut(&mut camp, Work::Fish);
    let tailor = hut(&mut camp, Work::Tailor);
    let graveyard = hut(&mut camp, Work::Haul);
    camp.workplaces.last_mut().unwrap().building = "graveyard".into();
    camp.burials.push(crate::core::corpses::Burial { name: "Ada".into(), grave: [3, 64, 0], died: 3 * crate::core::thoughts::DAY, buried: 0, hut: Some(graveyard) });
    let live = Live { health: vec![(worker, 14.0, 20.0)], stock: [("minecraft:bread".to_owned(), 12)].into_iter().collect(), ..Default::default() };
    let mut screens = vec![Screen::Hut(farm), Screen::Colonist(worker)];
    screens.extend((0..5).map(|t| Screen::HutTab(farm, t)));
    screens.extend([Screen::HutTab(builder, 0), Screen::HutTab(builder, 3), Screen::HutTab(fisher, 3), Screen::HutTab(tailor, 4), Screen::HutTab(graveyard, 0), Screen::HutTab(farm, 200)]);
    screens.extend((0..8).map(|t| Screen::ColonistTab(worker, t)));
    screens.push(Screen::ColonistTab(worker, 200));
    screens.extend([Screen::Camp, Screen::Orders, Screen::Stock, Screen::Activity, Screen::Requests, Screen::Research, Screen::Rooms, Screen::Permissions(2), Screen::Citizens, Screen::WorkOrders(0)]);
    screens.extend([Screen::Work, Screen::Trade, Screen::Bench, Screen::Operations(worker), Screen::Prison, Screen::Reactivate { pos: [0, 64, 0] }]);
    Fixture { camp, live, screens }
}

fn frame(view: &View) -> Frame {
    let tr = english();
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    compose(view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None })
}

fn click_of(t: &Targets, target: &Target) -> Option<Click> {
    match target {
        Target::Send(id) => build::resolve(t, *id),
        _ => None,
    }
}

/// The side strip as drawn: its textures, then each tab's place, name and what pressing it opens.
fn strip(view: &View, f: &Frame, t: &Targets, out: &mut String) {
    let paper = matches!(view.body, Body::Hut(_) | Body::Colonist(_) | Body::Stock(_) | Body::Zones(_) | Body::Trade(_) | Body::Operations(_) | Body::Bench(_) | Body::Letter(_) | Body::Work(_) | Body::Activity(_));
    for c in &f.cmds {
        let Cmd::Sprite { tex, dst } = c else { continue };
        // A paper page starts at x 20; its strip is what sticks out left of it.
        let on_strip = if paper { dst[0] < 20.0 } else { tex.starts_with("red_wax") || tex.starts_with("bookmark") };
        if on_strip {
            writeln!(out, "  sprite {tex} {dst:?}").unwrap();
        }
    }
    for h in &f.hits {
        let tab = if paper { h.rect[0] == 0.0 } else { h.rect[2] == super::layout::TAB_RIBBON[0] };
        if tab {
            writeln!(out, "  tab {:?} {:?} -> {:?}", h.rect, h.tip, click_of(t, &h.target)).unwrap();
        }
    }
}

fn dump(f: &Fixture, full: bool) -> String {
    let mut out = String::new();
    for &screen in &f.screens {
        let (view, t) = build::view(&f.camp, screen, f.camp.owner, &f.live, 0).expect("a window");
        let drawn = frame(&view);
        writeln!(out, "== {screen:?}").unwrap();
        strip(&view, &drawn, &t, &mut out);
        if let Body::Hut(p) | Body::Colonist(p) | Body::Stock(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Activity(p) = &view.body {
            writeln!(out, "  page tab {} row_h {} back {} title {:?} sub {:?}", p.tab, p.row_h, p.back, p.title, p.sub).unwrap();
            for (row, click) in p.rows.iter().zip(&t.rows) {
                writeln!(out, "  {row:?} => {click:?}").unwrap();
            }
        }
        if let Body::Work(w) = &view.body {
            writeln!(out, "  work simple {} title {:?}", w.simple, view.title).unwrap();
            for row in &w.rows {
                writeln!(out, "  {row:?}").unwrap();
            }
        }
        if full {
            writeln!(out, "  body {:?}", view.body).unwrap();
            for c in &drawn.cmds {
                writeln!(out, "  cmd {c:?}").unwrap();
            }
            for h in &drawn.hits {
                writeln!(out, "  hit {:?} {} {:?} -> {:?}", h.rect, h.enabled, h.tip, click_of(&t, &h.target)).unwrap();
            }
        }
    }
    out
}

#[test]
fn every_tab_builds_the_same_strip_rows_and_clicks() {
    let f = fixture();
    let now = dump(&f, false);
    assert_eq!(now, dump(&fixture(), false), "the fixture is not deterministic");
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/core/ui/tab_snapshot.txt");
    if let Some(full) = std::env::var_os("FOUNDRY_UI_FULL") {
        std::fs::write(full, dump(&f, true)).unwrap();
    }
    if std::env::var_os("FOUNDRY_UI_SNAPSHOT").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    for (n, (got, want)) in now.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {} of tab_snapshot.txt", n + 1);
    }
    assert_eq!(now.lines().count(), want.lines().count());
}
