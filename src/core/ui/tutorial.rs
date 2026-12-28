//! The Tutorial tab of the colony window: the step to do, its buttons and the chapter list.

use super::build::{self, Targets};
use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::registry::{self, Group, TabCtx, TabDef, TabId, Window};
use super::view::{Body, Txt, View};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::tutorial::{Book, Condition, Mods, Progress};
use std::sync::Arc;

pub const ID: &str = "foundry:colony/tutorial";
pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    ID,
    "info",
    "ui.foundry_settlements.tutorial_tab",
    999,
    17,
    rows,
)
.group(Group::Home);

pub const BACK: u16 = 1;
pub const SKIP: u16 = 2;
pub const SKIP_CHAPTER: u16 = 3;
pub const STOP: u16 = 4;
pub const RESUME: u16 = 5;
pub const RESTART: u16 = 6;
pub const DONE: u16 = 7;
pub const GUIDE: u16 = 8;
pub const CHAPTER: u16 = 9;

/// What the tab shows one viewer.
#[derive(Default)]
pub struct TutorialLive {
    pub book: Arc<Book>,
    pub mods: Mods,
    pub progress: Progress,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pressed {
    Nothing,
    Changed,
    /// Show this guide page.
    Guide(String),
}

pub fn screen() -> Screen {
    Screen::Tab {
        window: Window::Colony,
        target: 0,
        tab_id: registry::id_of(&TAB),
    }
}

pub fn is_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Tab { window: Window::Colony, target: 0, tab_id } if registry::tab_id(ID) == Some(tab_id))
}

/// The tab for a player with no colony yet: the other tabs are left out.
pub fn campless_view(viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let camp = Camp::new(0, "", [0, 0, 0]);
    let (mut view, mut targets) = build::view(&camp, screen(), viewer, live, scroll)?;
    // There is no colony window to go back to.
    if let Body::Zones(paper) = &mut view.body {
        paper.back = false;
    }
    targets.ext.sheet_back = None;
    let hidden = !(1u32 << registry::slot(&TAB));
    view.hidden_tabs = hidden;
    targets.ext.hidden_tabs = hidden;
    Some((view, targets))
}

/// One press of the tab's buttons. `arg` names what the button was drawn for (the shown step, or a chapter), so a
/// press on an outdated window changes nothing.
pub fn press(progress: &mut Progress, book: &Book, mods: &Mods, code: u16, arg: u32) -> Pressed {
    let steps = book.steps(mods);
    let shown = progress.shown(&steps);
    let current = shown.map_or(u32::MAX, |i| i as u32) == arg;
    match code {
        RESUME if progress.stopped => progress.resume(),
        RESTART => progress.restart(),
        _ if progress.stopped => return Pressed::Nothing,
        STOP => progress.stopped = true,
        CHAPTER => {
            let chapters = book.visible(mods);
            let Some((chapter, _)) = chapters.get(arg as usize) else {
                return Pressed::Nothing;
            };
            progress.open_chapter(&steps, &chapter.id);
        }
        BACK if current => progress.back(&steps),
        SKIP if current => progress.skip(&steps),
        SKIP_CHAPTER if current => progress.skip_chapter(&steps),
        DONE if current => progress.confirm(&steps),
        GUIDE if current => {
            return shown
                .and_then(|i| steps[i].step.guide.clone())
                .map_or(Pressed::Nothing, Pressed::Guide);
        }
        _ => return Pressed::Nothing,
    }
    progress.following = true;
    Pressed::Changed
}

/// A button of the tutorial: no change to a colony (the reader may have none), so every rank may press it.
fn press_option(owner: TabId, label: Txt, code: u16, arg: u32) -> Opt {
    Opt::new(label, Click::Custom { owner, code, arg }).anyone()
}

fn ui(key: &str) -> Txt {
    Txt::key(&format!("ui.foundry_settlements.tutorial_{key}"))
}

fn counted(key: &str, args: Vec<Txt>) -> Txt {
    Txt::Key {
        key: format!("ui.foundry_settlements.tutorial_{key}"),
        args,
    }
}

fn rows(b: &mut Rows, ctx: &TabCtx) {
    let none = |b: &mut Rows| b.empty("minecraft:book", "ui.foundry_settlements.tutorial_empty", "ui.foundry_settlements.tutorial_empty_hint");
    let (Some(live), Some(owner)) = (&ctx.live.tutorial, registry::tab_id(ID)) else {
        none(b);
        return;
    };
    let TutorialLive {
        book,
        mods,
        progress,
    } = live;
    let steps = book.steps(mods);
    if steps.is_empty() {
        none(b);
        return;
    }
    let chapters = book.visible(mods);
    let shown = progress.shown(&steps);
    let arg = shown.map_or(u32::MAX, |i| i as u32);
    let option = |label: &str, code: u16| press_option(owner, ui(label), code, arg);
    if progress.stopped {
        b.entry("minecraft:book", ui("stopped"), Txt::lit(""), Tone::Muted, None, vec![option("resume", RESUME).marked(true)]);
    } else if let Some(at) = shown {
        let entry = &steps[at];
        let of: Vec<&str> = steps
            .iter()
            .filter(|e| e.chapter.id == entry.chapter.id)
            .map(|e| e.key.as_str())
            .collect();
        let number = of
            .iter()
            .position(|key| *key == entry.key)
            .map_or(1, |i| i + 1);
        let open = progress.is_open(&entry.key);
        b.push(Row::Header(Txt::key(&entry.chapter.title_key)));
        // The step, what it asks for, and the buttons that go on from it.
        let mut go = Vec::new();
        if open && entry.step.done_when.asks_confirmation() {
            go.push(option("done", DONE).marked(true));
        }
        go.push(option(if open { "skip" } else { "next" }, SKIP));
        if at > 0 {
            go.push(option("back", BACK));
        }
        if entry.step.guide.is_some() {
            go.push(option("guide", GUIDE));
        }
        // Cables draw no arms, so a lamp wired corner to corner looks connected: say so while one stands dark.
        let power = &ctx.camp.rt.power;
        let dark = open && matches!(entry.step.done_when, Condition::PoweredMachines { .. }) && power.demand_eu > 0 && power.powered == 0;
        let mut text = Txt::key(&entry.step.text_key);
        if dark {
            text = Txt::Template { en: "%s %s".into(), args: vec![text, ui("dark")] };
        }
        b.entry("icon_start", Txt::key(&entry.step.title_key), text, Tone::Muted, None, go);
        let mut marks = vec![Pill::new(
            Txt::Template {
                en: "%s %s".into(),
                args: vec![ui("step"), counted("count", vec![Txt::lit(number.to_string()), Txt::lit(of.len().to_string())])],
            },
            Tone::Title,
        )];
        if progress.done.contains(&entry.key) {
            marks.push(Pill::new(ui("ticked"), Tone::Good));
        } else if progress.skipped.contains(&entry.key) {
            marks.push(Pill::new(ui("skipped"), Tone::Muted));
        }
        b.pills(marks);
        let mut leave = Vec::new();
        if of.iter().any(|key| progress.is_open(key)) {
            leave.push(option("skip_chapter", SKIP_CHAPTER));
        }
        leave.push(option("stop", STOP));
        b.choice(ui("more"), None, leave);
    } else {
        b.entry("icon_check", ui("finished"), Txt::lit(""), Tone::Good, None, vec![option("back", BACK), option("restart", RESTART)]);
    }
    b.push(Row::Header(ui("chapters")));
    // The chapters as cards, two to a row, with how far each one is.
    let mut cards = Vec::new();
    for (i, (chapter, of)) in chapters.iter().enumerate() {
        let ticked = of.iter().filter(|e| !progress.is_open(&e.key)).count();
        let here = !progress.stopped && shown.is_some_and(|at| steps[at].chapter.id == chapter.id);
        let share = (ticked * 100).checked_div(of.len()).unwrap_or(0) as u8;
        let icon = if ticked == of.len() { "icon_check" } else { "minecraft:book" };
        let mut card = Tile::new(icon, Txt::key(&chapter.title_key), Txt::ratio(ticked, of.len())).bar(share).tone(if here { Tone::Title } else { Tone::Ink });
        card.act = !progress.stopped;
        let click = if progress.stopped { Click::Nothing } else { Click::Custom { owner, code: CHAPTER, arg: i as u32 } };
        cards.push((card, click));
    }
    for pair in cards.chunks(2) {
        let (row, clicks) = pair.iter().cloned().unzip();
        b.act(Row::Tiles(row), if progress.stopped { Click::Nothing } else { Click::Many(clicks) });
    }
}
