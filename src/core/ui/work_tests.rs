//! The Work window: its headers' layout, what its cells show and do, and who may press them.

use super::build::{self, Targets};
use super::compose::work::{CANT, CELL_W, COLUMNS, GRID_X, NAME_END_Y, NAME_X, ROW_H, ROWS_Y};
use super::compose::{Cmd, Env, Frame, Target, compose_at};
use super::ids::{Act, Id};
use super::paper::Row;
use super::paper_tests::{camp, cmd_json};
use super::view::{Body, View};
use super::work::WorkView;
use crate::core::body::{Kind, Side, State};
use crate::core::camp::Camp;
use crate::core::passions::Passion;
use crate::core::people::Trait;
use crate::core::permissions::Rank;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::{ColonistId, WORKS, Work};

const FRIEND: u128 = 0xF41E7D;

fn lang(name: &str) -> serde_json::Value {
    let path = format!("{}/assets/foundry_settlements/lang/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The widest a character of the game's font is, so a name that fits here fits in the game.
fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

fn frame(view: &View, language: &str, column: usize, pointer: [f32; 2]) -> Frame {
    let file = lang(language);
    let tr = move |k: &str| file.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    compose_at(view, 0, column, &Env { measure: &measure, tr: &tr, pointer, pressed: None })
}

fn open(camp: &Camp, viewer: u128) -> (View, Targets) {
    build::view(camp, Screen::Work, viewer, &Live::default(), 0).expect("the Work window")
}

fn work(view: &View) -> &WorkView {
    match &view.body {
        Body::Work(w) => w,
        other => panic!("not the Work window: {other:?}"),
    }
}

/// The test camp (its first colonist is a hired farmer) with the second one a child.
fn colony() -> (Camp, ColonistId) {
    let (mut camp, _, farmer) = camp();
    camp.colonists[1].child_until = Some(u64::MAX);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    (camp, farmer)
}

fn press(camp: &mut Camp, viewer: u128, t: &Targets, id: Id, right: bool) -> Option<Screen> {
    let click = build::resolve(t, id)?;
    if screens::click_needs(&click).is_some_and(|need| !camp.can(viewer, need)) {
        return Some(t.screen);
    }
    screens::apply_by(camp, viewer, t.screen, &click, right, &|_, _, _| None)
}

fn cell(row: usize, work: Work) -> Id {
    Id::new(Act::WorkCell, (row * WORKS + work.index()) as u16)
}

/// Where the middle of a cell is.
fn middle(row: usize, slot: usize) -> [f32; 2] {
    [GRID_X + (slot as f32 + 0.5) * CELL_W, ROWS_Y + (row as f32 + 0.5) * ROW_H]
}

fn tooltip(f: &Frame) -> Vec<String> {
    f.cmds.iter().find_map(|c| if let Cmd::Tooltip(lines) = c { Some(lines.clone()) } else { None }).unwrap_or_default()
}

#[test]
fn every_job_has_its_whole_name_over_its_column_in_both_languages() {
    let (camp, _) = colony();
    let (view, _) = open(&camp, camp.owner);
    for language in ["en_us", "de_de"] {
        let file = lang(language);
        let mut seen = std::collections::BTreeSet::new();
        for column in 0..=WORKS - COLUMNS {
            let f = frame(&view, language, column, [0.0, 0.0]);
            let names: Vec<_> = f.cmds.iter().filter_map(|c| if let Cmd::Slanted { text, end, .. } = c { Some((text.clone(), *end)) } else { None }).collect();
            assert_eq!(names.len(), COLUMNS);
            for (slot, (text, end)) in names.iter().enumerate() {
                let job = Work::ALL[column + slot];
                let whole = file[format!("work.foundry_settlements.{}", job.name())].as_str().unwrap();
                assert_eq!(text, whole, "{language}: cut or missing");
                // Slanted 45 degrees, the name rises from its end by the same amount it reaches left.
                let rise = (measure(text) + 4.0) * std::f32::consts::FRAC_1_SQRT_2;
                assert!(end[1] - rise >= 27.0 && end[0] - rise >= NAME_X, "{language}: {text} leaves the header ({rise})");
                assert_eq!(end[0], GRID_X + (slot as f32 + 0.5) * CELL_W);
                seen.insert(job.index());
            }
        }
        assert_eq!(seen.len(), WORKS, "every column can be scrolled to");
        for (simple, key) in [(false, "ui.foundry_settlements.work_manual_on"), (true, "ui.foundry_settlements.work_manual_off")] {
            let (mut other, _) = colony();
            other.simple_work = simple;
            let f = frame(&open(&other, other.owner).0, language, 0, [0.0, 0.0]);
            let whole = file[key].as_str().unwrap();
            assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text == whole)), "{language}: the switch cuts {whole}");
        }
        for job in Work::ALL {
            let key = format!("work_desc.foundry_settlements.{}", job.name());
            assert!(file.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "{key} is not in {language}");
        }
    }
    assert!(NAME_END_Y < ROWS_Y);
}

#[test]
fn no_button_lies_on_a_job_name() {
    let (camp, _) = colony();
    let (view, _) = open(&camp, camp.owner);
    for language in ["en_us", "de_de", "tr_tr"] {
        let f = frame(&view, language, 0, [0.0, 0.0]);
        for c in &f.cmds {
            let Cmd::Slanted { text, end, .. } = c else { continue };
            for (step, side) in (0..=measure(text) as usize).flat_map(|step| [(step, -4.0), (step, 4.0)]) {
                let [along, across] = [step as f32, side].map(|d: f32| d * std::f32::consts::FRAC_1_SQRT_2);
                let at = [end[0] - along + across, end[1] - along - across];
                let under = f.cmds.iter().find(|c| matches!(c, Cmd::Sprite { tex, dst } if tex.starts_with("builder_button") && crate::core::ui::list::inside(*dst, at)));
                assert!(under.is_none(), "{language}: {text} crosses {under:?}");
            }
        }
    }
}

#[test]
fn rows_show_each_colonists_priorities_hired_job_and_childhood() {
    let (mut camp, farmer) = colony();
    camp.colonists[0].priorities.0[Work::Farm.index()] = 3;
    let (view, t) = open(&camp, camp.owner);
    let w = work(&view);
    assert_eq!(t.citizens, camp.colonists.iter().map(|c| c.id).collect::<Vec<_>>());
    assert_eq!(t.citizens[0], farmer);
    assert_eq!((w.rows[0].hired, w.rows[0].prio[Work::Farm.index()]), (Some(Work::Farm.index() as u8), 1));
    assert!(w.rows[1].child && !w.rows[0].child);
    assert_eq!(w.rows[2].prio[Work::Guard.index()], 0, "guarding starts off");
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    // A cell can't be pressed for a child or on the hired job; it can everywhere else.
    let f = frame(&view, "en_us", 0, [0.0, 0.0]);
    let enabled = |id: Id| f.hits.iter().find(|h| matches!(h.target, Target::Send(s) if (s.act, s.row) == (id.act, id.row))).unwrap().enabled;
    assert!(!enabled(cell(0, Work::Farm)) && !enabled(cell(1, Work::Mine)));
    assert!(enabled(cell(0, Work::Mine)) && enabled(cell(2, Work::Farm)));
    let off = f.cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text == "x"));
    assert!(off, "a child's cells are crossed out");
}

#[test]
fn a_press_steps_the_priority_and_the_switch_makes_it_on_or_off() {
    let (mut camp, _) = colony();
    let owner = camp.owner;
    let at = Work::Mine.index();
    let (_, t) = open(&camp, owner);
    assert_eq!(press(&mut camp, owner, &t, cell(2, Work::Mine), false), Some(Screen::Work));
    assert_eq!(camp.colonists[2].priorities.0[at], 4);
    press(&mut camp, owner, &t, cell(2, Work::Mine), true);
    assert_eq!(camp.colonists[2].priorities.0[at], 3);
    press(&mut camp, owner, &t, Id::new(Act::WorkMode, 0), false);
    assert!(camp.simple_work && work(&open(&camp, owner).0).simple);
    press(&mut camp, owner, &t, cell(2, Work::Mine), false);
    assert_eq!(camp.colonists[2].priorities.0[at], 0);
    press(&mut camp, owner, &t, cell(2, Work::Mine), true);
    assert_eq!(camp.colonists[2].priorities.0[at], 3);
    // The hired job and a child's work stay as they are, whatever id is sent.
    let before = camp.colonists.clone();
    press(&mut camp, owner, &t, cell(0, Work::Farm), false);
    press(&mut camp, owner, &t, cell(1, Work::Mine), false);
    assert_eq!(camp.colonists, before);
    assert_eq!(build::resolve(&t, cell(40, Work::Mine)), None);
}

#[test]
fn a_scrolled_cell_id_counts_from_the_first_shown_colonist() {
    let (mut camp, _) = colony();
    for k in 0..12u128 {
        camp.enlist(500 + k, &format!("N{k}"), 0);
    }
    let (view, t) = open(&camp, camp.owner);
    let tr = |_: &str| None;
    let f = compose_at(&view, 5, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None });
    let hit = f.hit_at(middle(0, Work::Mine.index())).unwrap();
    let Target::Send(id) = hit.target else { panic!("{hit:?}") };
    assert_eq!(build::resolve(&t, id), Some(Click::Priority { id: camp.colonists[5].id, work: Work::Mine }));
}

#[test]
fn a_friend_looks_but_changes_nothing() {
    let (mut camp, _) = colony();
    let (view, t) = open(&camp, FRIEND);
    assert!(!view.manage);
    let before = camp.colonists.clone();
    press(&mut camp, FRIEND, &t, cell(2, Work::Mine), false);
    press(&mut camp, FRIEND, &t, Id::new(Act::WorkMode, 0), false);
    assert!(camp.colonists == before && !camp.simple_work);
    assert_eq!(build::resolve(&t, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));
}

#[test]
fn a_cell_tooltip_names_the_colonists_passion_after_a_round_trip() {
    let (mut camp, _) = colony();
    camp.colonists[2].passions.set(Work::Farm, Passion::Burning);
    camp.colonists[2].passions.set(Work::Mine, Passion::None);
    let (view, _) = open(&camp, camp.owner);
    let view = View::decode(&view.encode()).expect("the view decodes");
    let tip = |work: Work| tooltip(&frame(&view, "en_us", 0, middle(2, work.index())));
    assert!(tip(Work::Farm).contains(&"Passion: burning".to_owned()), "{:?}", tip(Work::Farm));
    assert!(tip(Work::Mine).contains(&"Passion: none".to_owned()), "{:?}", tip(Work::Mine));
}

/// The third colonist loses both arms and the fourth is a pyromaniac.
fn incapable() -> Camp {
    let (mut camp, _) = colony();
    for side in [Side::Left, Side::Right] {
        let arm = camp.colonists[2].body.find(Kind::Arm, side).unwrap();
        camp.colonists[2].body.force_state(arm, State::Missing);
    }
    camp.colonists[3].traits = vec![Trait::Pyromaniac];
    camp
}

#[test]
fn work_a_colonist_can_never_do_is_marked_apart_from_off_and_says_why() {
    let camp = incapable();
    let (view, _) = open(&camp, camp.owner);
    let view = View::decode(&view.encode()).expect("the view decodes");
    let rows = &work(&view).rows;
    let cant = |row: usize| Work::ALL.into_iter().filter(|w| rows[row].cant(w.index())).collect::<Vec<_>>();
    assert_eq!(cant(2), [Work::Mine, Work::Hunt, Work::Fish]);
    assert_eq!(cant(3), [Work::Firefight]);
    assert!(cant(0).is_empty());
    for (row, job, why) in [(2, Work::Mine, "Can't do: no working hand"), (3, Work::Firefight, "Can't do: pyromaniac")] {
        let column = job.index().saturating_sub(COLUMNS - 1);
        let f = frame(&view, "en_us", column, middle(row, job.index() - column));
        let area = [GRID_X + (job.index() - column) as f32 * CELL_W + 1.0, ROWS_Y + row as f32 * ROW_H + 1.0, CELL_W - 2.0, ROW_H - 2.0];
        assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect, argb } if *rect == area && *argb == CANT)), "{job:?}");
        let hit = f.hit_at(middle(row, job.index() - column)).unwrap();
        assert!(!hit.enabled);
        assert!(tooltip(&f).iter().any(|l| l.starts_with(why)), "{:?}", tooltip(&f));
    }
}

#[test]
fn a_press_on_work_a_colonist_cannot_do_is_refused() {
    let mut camp = incapable();
    let owner = camp.owner;
    let (_, t) = open(&camp, owner);
    let before = camp.colonists.clone();
    for (row, job) in [(2, Work::Mine), (2, Work::Hunt), (2, Work::Fish), (3, Work::Firefight)] {
        press(&mut camp, owner, &t, cell(row, job), false);
        press(&mut camp, owner, &t, cell(row, job), true);
    }
    assert_eq!(camp.colonists, before);
    press(&mut camp, owner, &t, cell(2, Work::Farm), false);
    assert_ne!(camp.colonists[2].priorities, before[2].priorities, "other work still answers");
}

#[test]
fn the_pointer_highlights_row_and_column_and_explains_both() {
    let (camp, _) = colony();
    let (view, _) = open(&camp, camp.owner);
    let plain = frame(&view, "en_us", 0, [0.0, 0.0]);
    let over = frame(&view, "en_us", 0, middle(2, 1));
    let fills = |f: &Frame, rect: [f32; 4]| f.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect: r, .. } if *r == rect));
    let row = [NAME_X, ROWS_Y + 2.0 * ROW_H, GRID_X + COLUMNS as f32 * CELL_W - NAME_X, ROW_H];
    let column = [GRID_X + CELL_W, 99.0, CELL_W, ROWS_Y + 4.0 * ROW_H - 99.0];
    assert!(fills(&over, row) && fills(&over, column));
    assert!(!fills(&plain, row) && !fills(&plain, column));
    let tip = tooltip(&over);
    assert_eq!(tip[0], "Farmer");
    assert!(tip.iter().any(|l| l.starts_with("C2: skill ")), "{tip:?}");
    assert!(tip.contains(&"Priority 3".to_owned()), "{tip:?}");
    // On the slanted name itself, halfway up the second column's.
    let name = frame(&view, "en_us", 0, [GRID_X + 1.5 * CELL_W - 14.0, NAME_END_Y - 14.0]);
    assert_eq!(tooltip(&name)[0], "Farmer");
    assert!(tooltip(&name).len() > 1, "the job is described");
}

/// Writes the commands of the Work window for `tools/ui_preview.py` (run with `FOUNDRY_UI_DUMP=1`).
#[test]
fn dump_the_work_window_for_the_preview() {
    let (mut camp, _) = colony();
    let names = ["Ada", "Bartholomew", "Cleo", "Dmitri", "Esme", "Fionnuala", "Gus", "Hana", "Ivo"];
    for (k, name) in names.iter().enumerate().skip(camp.colonists.len()) {
        camp.enlist(600 + k as u128, name, 0);
    }
    for (c, name) in camp.colonists.iter_mut().zip(names) {
        c.name = name.to_owned();
    }
    for (i, level) in [1, 2, 4, 3, 0, 1, 2].into_iter().enumerate() {
        camp.colonists[2].priorities.0[i] = level;
    }
    let owner = camp.owner;
    let mut windows = Vec::new();
    let mut shot = |camp: &Camp, name: &str, column: usize, pointer: [f32; 2]| {
        let f = frame(&open(camp, owner).0, "en_us", column, pointer);
        windows.push(serde_json::json!({"name": name, "size": f.size, "pointer": pointer, "cmds": f.cmds.iter().map(cmd_json).collect::<Vec<_>>()}));
    };
    shot(&camp, "work", 0, [0.0, 0.0]);
    shot(&camp, "work-hover", 0, middle(2, 1));
    shot(&camp, "work-scrolled", WORKS - COLUMNS, [0.0, 0.0]);
    camp.simple_work = true;
    shot(&camp, "work-simple", 0, [0.0, 0.0]);
    let out = serde_json::to_string_pretty(&serde_json::json!({"windows": windows, "font_px": 6.0})).unwrap();
    super::paper_tests::rewrite("tools/ui_preview_cmds_work.json", "FOUNDRY_UI_DUMP", &out);
}

fn clear_passions(camp: &mut Camp) {
    for c in &mut camp.colonists {
        for work in Work::ALL {
            c.passions.set(work, Passion::None);
        }
    }
}

fn sprites(f: &Frame, tex: &str) -> usize {
    f.cmds.iter().filter(|c| matches!(c, Cmd::Sprite { tex: t, .. } if t == tex)).count()
}

/// #510: an interested cell shows one flame, a burning one two, and a child's none.
#[test]
fn work_cells_show_one_flame_for_interested_and_two_for_burning() {
    let (mut camp, _) = colony();
    clear_passions(&mut camp);
    camp.colonists[0].passions.set(Work::ALL[0], Passion::Interested);
    camp.colonists[0].passions.set(Work::ALL[1], Passion::Burning);
    camp.colonists[1].passions.set(Work::ALL[0], Passion::Burning);
    let (view, _) = open(&camp, camp.owner);
    assert_eq!(sprites(&frame(&view, "en_us", 0, [-1.0, -1.0]), "flame_small"), 3);
}

/// #510: the colonist window's skill row carries the passion over the wire and draws its flame.
#[test]
fn skill_rows_draw_the_passion_flame() {
    let (mut camp, _) = colony();
    clear_passions(&mut camp);
    let id = camp.colonists[0].id;
    camp.colonists[0].passions.set(Work::ALL[0], Passion::Burning);
    camp.colonists[0].passions.set(Work::ALL[1], Passion::Interested);
    let view = (0..16)
        .filter_map(|slot| build::view(&camp, Screen::ColonistTab(id, slot), camp.owner, &Live::default(), 0))
        .map(|(view, _)| view)
        .find(|view| matches!(&view.body, Body::Colonist(p) if p.rows.iter().any(|r| matches!(r, Row::Skill { .. }))))
        .expect("the skills tab");
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    let f = frame(&view, "en_us", 0, [-1.0, -1.0]);
    assert_eq!((sprites(&f, "flame_burning"), sprites(&f, "flame")), (1, 1));
}

/// #869: a cell a past rules out is greyed like any other work that can't be done, and names the story.
#[test]
fn a_cell_ruled_out_by_a_past_names_the_story_and_refuses_presses() {
    let (mut camp, _) = colony();
    let story = crate::core::backstories::Backstory {
        childhood: Some("foundry_settlements:bookish_child".into()),
        adulthood: Some("foundry_settlements:scholar".into()),
    };
    camp.colonists[2].begin_with(story);
    let (view, t) = open(&camp, camp.owner);
    let decoded = View::decode(&view.encode());
    assert_eq!(decoded, Some(view.clone()));
    assert!(work(&view).rows[2].cant(Work::Haul.index()) && !work(&view).rows[2].cant(Work::Farm.index()));
    let f = frame(&view, "en_us", 0, middle(2, Work::Haul.index()));
    assert!(!f.hit_at(middle(2, Work::Haul.index())).unwrap().enabled);
    assert!(tooltip(&f).contains(&"Can't do: Scholar".to_owned()), "{:?}", tooltip(&f));
    let (before, owner) = (camp.colonists.clone(), camp.owner);
    press(&mut camp, owner, &t, cell(2, Work::Haul), false);
    assert_eq!(camp.colonists, before);
}

/// #871: the skills page blames the past for a dead priority, not the owner's rank.
#[test]
fn a_skill_ruled_out_by_a_past_says_so_on_the_skills_page() {
    const RANK: &str = "Your rank needs the right";
    let (mut camp, _) = colony();
    let story = crate::core::backstories::Backstory { childhood: None, adulthood: Some("foundry_settlements:scholar".into()) };
    camp.colonists[2].begin_with(story);
    let id = camp.colonists[2].id;
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    let tips = |viewer: u128| -> Vec<String> {
        let view = (0..16)
            .filter_map(|slot| build::view(&camp, Screen::ColonistTab(id, slot), viewer, &Live::default(), 0))
            .map(|(view, _)| View::decode(&view.encode()).unwrap())
            .find(|view| matches!(&view.body, Body::Colonist(p) if p.rows.iter().any(|r| matches!(r, Row::Skill { .. }))))
            .expect("the skills tab");
        frame(&view, "en_us", 0, [-1.0, -1.0]).hits.iter().filter(|h| !h.enabled).filter_map(|h| h.tip.clone()).collect()
    };
    let owners = tips(camp.owner);
    let says = |tips: &[String], what: &str| tips.iter().any(|t| t.contains(what));
    assert!(says(&owners, "Can't do: Scholar"), "{owners:?}");
    assert!(!says(&owners, RANK), "{owners:?}");
    let friends = tips(FRIEND);
    assert!(says(&friends, RANK), "{friends:?}");
}

/// #871: the Draft button of somebody incapable of violence says why it does nothing.
#[test]
fn draft_is_dead_and_explained_for_somebody_incapable_of_violence() {
    let (mut camp, _) = colony();
    let draft = |camp: &Camp| {
        let id = camp.colonists[2].id;
        let (view, t) = build::view(camp, Screen::Colonist(id), camp.owner, &Live::default(), 0).unwrap();
        let Body::Colonist(p) = &view.body else { panic!("not the colonist window") };
        let shown = super::paper_tests::control(&p.rows, &t, &Click::Draft { id, on: true }).expect("the Draft button");
        (shown.on, shown.tip)
    };
    let story = |id: &str| crate::core::backstories::Backstory { childhood: None, adulthood: Some(id.into()) };
    camp.colonists[2].begin_with(story("foundry_settlements:scholar"));
    assert!(draft(&camp).0);
    camp.colonists[2].begin_with(story("foundry_settlements:pacifist_healer"));
    assert_eq!(draft(&camp), (false, "Their past makes them incapable of violence: they cannot be drafted.".to_owned()));
}
