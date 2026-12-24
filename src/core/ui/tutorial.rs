//! The Tutorial tab of the colony window: the step to do, its buttons and the chapter list.

use super::build::{self, Targets};
use super::paper::{Row, Rows, Tone};
use super::registry::{self, TabCtx, TabDef, TabId, Window};
use super::view::{Body, Txt, View};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::tutorial::{Book, Mods, Progress};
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
);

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

fn button(b: &mut Rows, owner: TabId, label: Txt, code: u16, arg: u32, marked: bool) {
    b.act(
        Row::Button {
            lead: None,
            label,
            tip: None,
            enabled: true,
            marked,
        },
        Click::Custom { owner, code, arg },
    );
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
    let (Some(live), Some(owner)) = (&ctx.live.tutorial, registry::tab_id(ID)) else {
        return;
    };
    let TutorialLive {
        book,
        mods,
        progress,
    } = live;
    let steps = book.steps(mods);
    if steps.is_empty() {
        b.push(Row::text(ui("empty"), Tone::Muted));
        return;
    }
    let chapters = book.visible(mods);
    let shown = progress.shown(&steps);
    let arg = shown.map_or(u32::MAX, |i| i as u32);
    if progress.stopped {
        b.push(Row::text(ui("stopped"), Tone::Muted));
        button(b, owner, ui("resume"), RESUME, arg, true);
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
        b.push(Row::text(Txt::key(&entry.step.title_key), Tone::Ink));
        b.push(Row::text(Txt::key(&entry.step.text_key), Tone::Muted));
        b.push(Row::pair(
            ui("step"),
            counted(
                "count",
                vec![Txt::lit(number.to_string()), Txt::lit(of.len().to_string())],
            ),
        ));
        if progress.done.contains(&entry.key) {
            b.push(Row::text(ui("ticked"), Tone::Good));
        } else if progress.skipped.contains(&entry.key) {
            b.push(Row::text(ui("skipped"), Tone::Muted));
        }
        if open && entry.step.done_when.asks_confirmation() {
            button(b, owner, ui("done"), DONE, arg, true);
        }
        button(
            b,
            owner,
            ui(if open { "skip" } else { "next" }),
            SKIP,
            arg,
            false,
        );
        if at > 0 {
            button(b, owner, ui("back"), BACK, arg, false);
        }
        if entry.step.guide.is_some() {
            button(b, owner, ui("guide"), GUIDE, arg, false);
        }
        if of.iter().any(|key| progress.is_open(key)) {
            button(b, owner, ui("skip_chapter"), SKIP_CHAPTER, arg, false);
        }
        button(b, owner, ui("stop"), STOP, arg, false);
    } else {
        b.push(Row::text(ui("finished"), Tone::Good));
        button(b, owner, ui("back"), BACK, arg, false);
        button(b, owner, ui("restart"), RESTART, arg, false);
    }
    b.push(Row::Header(ui("chapters")));
    for (i, (chapter, of)) in chapters.iter().enumerate() {
        let ticked = of.iter().filter(|e| !progress.is_open(&e.key)).count();
        let label = counted(
            "chapter",
            vec![
                Txt::key(&chapter.title_key),
                Txt::lit(ticked.to_string()),
                Txt::lit(of.len().to_string()),
            ],
        );
        let here = shown.is_some_and(|at| steps[at].chapter.id == chapter.id);
        if progress.stopped {
            b.push(Row::text(label, Tone::Muted));
        } else {
            button(b, owner, label, CHAPTER, i as u32, here);
        }
    }
}
