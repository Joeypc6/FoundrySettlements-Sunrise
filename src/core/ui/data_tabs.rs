//! Read-only list tabs a datapack adds: `data/<ns>/foundry_ui/tabs/*.json` (specs/UI-DATA-TABS.md).

use super::build::Targets;
use super::paper::{Row, Tone};
use super::registry::{self, Subject, TabId, Window};
use super::sheet::{self, Sheet};
use super::view::{Body, Txt, View};
use super::wire::{Reader, Writer};
use crate::core::camp::{Camp, FULL};
use crate::core::rules::Rules;
use crate::core::screens::{Live, Screen};
use serde::Deserialize;
use std::sync::OnceLock;

/// The folder under `data/<ns>/`.
pub const FOLDER: &str = "foundry_ui/tabs";
/// The most data tabs one window shows; the strip shrinks with every tab.
pub const MAX_PER_WINDOW: usize = 4;
const MAX_ROWS: usize = 100;
const MAX_TEXT: usize = 64;
const ROW_H: u8 = 14;
/// The strip icons a data tab may use (`textures/gui/window/<name>.png`).
pub const ICONS: &[&str] = &["animals", "family", "happiness", "info", "inventory", "main", "requests", "settings", "stats", "workers"];

const EN: &str = include_str!("../../../assets/foundry_settlements/lang/en_us.json");
const DE: &str = include_str!("../../../assets/foundry_settlements/lang/de_de.json");

/// A string is a lang key; `{"literal": ".."}` is shown as written.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Text {
    Key(String),
    Literal { literal: String },
}

impl Text {
    fn txt(&self) -> Txt {
        match self {
            Text::Key(key) => Txt::key(key),
            Text::Literal { literal } => Txt::lit(literal.clone()),
        }
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Text::Literal { literal } if literal.is_empty() || literal.chars().count() > MAX_TEXT => Err(format!("text `{literal}` must have 1..={MAX_TEXT} characters")),
            Text::Literal { .. } => Ok(()),
            Text::Key(key) => {
                if key.is_empty() || key.len() > MAX_TEXT || !key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c)) {
                    return Err(format!("`{key}` is not a lang key (use {{\"literal\": ..}} for plain text)"));
                }
                // Another pack's keys live in its resource pack, which the server cannot read.
                if key.contains("foundry_settlements") && !(shipped(key, 0) && shipped(key, 1)) {
                    return Err(format!("lang key `{key}` is missing from en_us or de_de"));
                }
                Ok(())
            }
        }
    }
}

fn shipped(key: &str, lang: usize) -> bool {
    static LANGS: OnceLock<[std::collections::HashMap<String, String>; 2]> = OnceLock::new();
    LANGS.get_or_init(|| [EN, DE].map(|text| serde_json::from_str(text).expect("shipped lang file")))[lang].contains_key(key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Colonists,
    Cap,
    Beds,
    Guards,
    Mood,
    Fed,
    Wealth,
    Day,
    MealTarget,
    Researching,
}

impl Stat {
    pub const ALL: [Stat; 10] = [Stat::Colonists, Stat::Cap, Stat::Beds, Stat::Guards, Stat::Mood, Stat::Fed, Stat::Wealth, Stat::Day, Stat::MealTarget, Stat::Researching];

    pub fn label_key(self) -> &'static str {
        match self {
            Stat::Colonists => "ui.foundry_settlements.data_stat_colonists",
            Stat::Cap => "ui.foundry_settlements.data_stat_cap",
            Stat::Beds => "ui.foundry_settlements.data_stat_beds",
            Stat::Guards => "ui.foundry_settlements.data_stat_guards",
            Stat::Mood => "ui.foundry_settlements.data_stat_mood",
            Stat::Fed => "ui.foundry_settlements.data_stat_fed",
            Stat::Wealth => "ui.foundry_settlements.data_stat_wealth",
            Stat::Day => "ui.foundry_settlements.data_stat_day",
            Stat::MealTarget => "ui.foundry_settlements.data_stat_meal_target",
            Stat::Researching => "ui.foundry_settlements.data_stat_researching",
        }
    }

    fn value(self, camp: &Camp) -> String {
        let free = || camp.colonists.iter().filter(|c| c.prisoner.is_none());
        let n = free().count().max(1) as f32;
        match self {
            Stat::Colonists => free().count().to_string(),
            Stat::Cap => camp.cap().to_string(),
            Stat::Beds => free().filter(|c| c.bed.is_some()).count().to_string(),
            Stat::Guards => free().filter(|c| c.hired == Some(crate::core::Work::Guard)).count().to_string(),
            Stat::Mood => ((free().map(|c| c.mood as f32).sum::<f32>() / n).round() as i32).to_string(),
            Stat::Fed => format!("{}%", (free().map(|c| c.hunger).sum::<f32>() / n / FULL * 100.0).round().clamp(0.0, 100.0)),
            Stat::Wealth => format!("{}", camp.colony_wealth().round()),
            Stat::Day => (camp.rt.last_tick.unwrap_or(0) / 24_000 + 1).to_string(),
            Stat::MealTarget => camp.meal_target.to_string(),
            Stat::Researching => camp.research.active.len().to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum DataRow {
    Header { text: Text },
    Text { text: Text },
    Stat { stat: Stat, label: Option<Text> },
    Rule { rule: String, label: Option<Text> },
    /// The town hall's recent events.
    Events {},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabWindow {
    Colony,
    Hut,
    Colonist,
}

impl TabWindow {
    fn window(self) -> Window {
        match self {
            TabWindow::Colony => Window::Colony,
            TabWindow::Hut => Window::Hut,
            TabWindow::Colonist => Window::Body,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataTab {
    pub window: TabWindow,
    pub icon: String,
    pub title: Text,
    /// Sort key in the strip, among the built-in tabs' orders.
    pub order: u16,
    pub rows: Vec<DataRow>,
}

impl DataTab {
    pub fn parse(json: &str) -> Result<DataTab, String> {
        let tab: DataTab = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if !ICONS.contains(&tab.icon.as_str()) {
            return Err(format!("unknown icon `{}`; one of {}", tab.icon, ICONS.join(", ")));
        }
        if tab.rows.len() > MAX_ROWS {
            return Err(format!("more than {MAX_ROWS} rows"));
        }
        tab.title.check()?;
        for row in &tab.rows {
            match row {
                DataRow::Header { text } | DataRow::Text { text } => text.check()?,
                DataRow::Stat { label, .. } => label.iter().try_for_each(Text::check)?,
                DataRow::Rule { rule, label } => {
                    if Rules::default().get(rule).is_none() {
                        return Err(format!("unknown rule `{rule}`"));
                    }
                    label.iter().try_for_each(Text::check)?;
                }
                DataRow::Events {} => {}
            }
        }
        Ok(tab)
    }
}

/// The loaded tabs. A tab's [`TabId`] is its place here, above the registry's own ids.
#[derive(Clone, Debug, Default)]
pub struct DataTabs {
    tabs: Vec<(String, DataTab)>,
}

impl DataTabs {
    /// `files` as (tab id, JSON); returns the tabs and one message per rejected file.
    pub fn load(mut files: Vec<(String, String)>) -> (DataTabs, Vec<String>) {
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut tabs: Vec<(String, DataTab)> = Vec::new();
        let mut errors = Vec::new();
        for (id, json) in files {
            let checked = DataTab::parse(&json).and_then(|tab| {
                if tabs.iter().any(|(other, _)| *other == id) {
                    Err("duplicate id".to_owned())
                } else if tabs.iter().filter(|(_, t)| t.window == tab.window).count() >= MAX_PER_WINDOW {
                    Err(format!("the window already has {MAX_PER_WINDOW} data tabs"))
                } else {
                    Ok(tab)
                }
            });
            match checked {
                Ok(tab) => tabs.push((id, tab)),
                Err(error) => errors.push(format!("{id}: {error}")),
            }
        }
        (DataTabs { tabs }, errors)
    }

    fn get(&self, id: TabId) -> Option<&DataTab> {
        id.data_index().and_then(|i| self.tabs.get(i)).map(|(_, t)| t)
    }

    /// A window's data tabs, in the order of their slots after the registry's.
    pub fn strip(&self, window: Window) -> (Vec<StripTab>, Vec<TabId>) {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(_, (_, t))| t.window.window() == window)
            .map(|(i, (_, t))| (StripTab { icon: t.icon.clone(), title: t.title.txt(), order: t.order }, TabId::data(i)))
            .unzip()
    }

    /// The window of a data tab; `None` when it, or the hut or colonist it is about, is gone.
    pub fn view(&self, camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
        let Screen::Tab { window, target, tab_id } = screen else { return None };
        let tab = self.get(tab_id).filter(|t| t.window.window() == window)?;
        if window == Window::Colony && target != 0 {
            return None;
        }
        let subject = Subject::of(camp, screen)?;
        let mut rows = super::paper::Rows::new(camp, viewer);
        for row in &tab.rows {
            match row {
                DataRow::Header { text } => rows.push(Row::Header(text.txt())),
                DataRow::Text { text } => rows.push(Row::text(text.txt(), Tone::Ink)),
                DataRow::Stat { stat, label } => rows.push(Row::pair(label.as_ref().map_or_else(|| Txt::key(stat.label_key()), Text::txt), Txt::lit(stat.value(camp)))),
                DataRow::Rule { rule, label } => {
                    let value = camp.rt.rules.get(rule)?;
                    rows.push(Row::pair(label.as_ref().map_or_else(|| Txt::lit(rule.clone()), Text::txt), Txt::lit(value)));
                }
                DataRow::Events {} => super::build::recent_events(camp).into_iter().for_each(|line| rows.push(Row::text(line, Tone::Ink))),
            }
        }
        let slot = registry::tabs(window).len() + self.strip(window).1.iter().position(|id| *id == tab_id)?;
        let (sub, back, body): (_, _, fn(_) -> Body) = match subject {
            Subject::Colony => (Txt::lit(camp.name.clone()), Screen::Camp, Body::Zones),
            Subject::Hut(_) => (Txt::lit(camp.name.clone()), Screen::Orders, Body::Hut),
            Subject::Colonist(c) => (Txt::from(&camp.shown_name(c)), Screen::Citizens, Body::Colonist),
        };
        let sheet = Sheet { rows, title: tab.title.txt(), sub, tab: u8::try_from(slot).ok()?, row_h: ROW_H, back, body };
        Some(sheet::finish(camp, screen, viewer, scroll, sheet))
    }
}

/// What the client needs to draw one data tab in the strip.
#[derive(Clone, Debug, PartialEq)]
pub struct StripTab {
    pub icon: String,
    pub title: Txt,
    pub order: u16,
}

pub(super) fn write_strip(tabs: &[StripTab], w: &mut Writer) {
    w.u8(tabs.len().min(MAX_PER_WINDOW) as u8);
    for tab in tabs.iter().take(MAX_PER_WINDOW) {
        w.str(&tab.icon);
        tab.title.write(w);
        w.u16(tab.order);
    }
}

pub(super) fn read_strip(r: &mut Reader) -> Option<Vec<StripTab>> {
    let n = usize::from(r.u8()?);
    if n > MAX_PER_WINDOW {
        return None;
    }
    (0..n)
        .map(|_| {
            let icon = r.str()?;
            let icon = ICONS.contains(&icon.as_str()).then_some(icon)?;
            Some(StripTab { icon, title: Txt::read(r, 0)?, order: r.u16()? })
        })
        .collect()
}
