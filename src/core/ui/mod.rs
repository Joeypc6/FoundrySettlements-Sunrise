//! Real drawn windows in MineColonies' style, replacing the chest menus page by page.
//!
//! - `view`/`wire`: the compact versioned view model the server sends as the menu's opening bytes.
//! - `ids`: the button-id scheme (action + row + scroll + right click) the client's press sends.
//! - `build`: the server's view for one player, and the `Targets` that resolve an id to a `Click`.
//! - `layout`/`compose`/`list`: the geometry, the draw commands and hit rectangles, the scroll math.
//! - `paper`/`hut`/`body`: the parchment windows with side tabs (the hut window, the body sheet).
//! - `sheet`/`stock`/`zones`/`trade`/`operations`: the colony sheets, parchment windows too.
//! - `registry`: every window's side tabs and the sections that add rows to them.
//!
//! Nothing here names an engine type: the client executes `compose`'s commands on the game's draw
//! context (`engine/window.rs`) and the offline preview (`tools/ui_preview.py`) executes them too.

pub mod activity;
pub(crate) mod areas;
pub mod ark;
pub mod bench;
pub mod bills;
pub mod body;
pub mod build;
pub mod butcher;
pub mod build_window;
pub mod caravan;
pub mod comms;
pub mod compose;
pub mod factions;
pub mod craft;
pub mod data_tabs;
pub mod event_log;
pub mod faction_demand;
pub mod graveyard;
pub mod hut;
mod mine;
mod quarry;
pub mod ids;
pub mod lane_c;
pub mod layout;
pub mod letter;
pub mod list;
pub mod operations;
pub mod orders;
pub mod paper;
pub mod power_section;
pub mod power_tab;
pub mod person;
pub mod registry;
pub mod research;
pub mod research_layout;
pub mod research_search;
pub mod rooms;
pub mod roster;
pub mod schedule;
pub mod sheet;
pub mod social;
pub mod state;
pub mod stock;
pub mod queue;
pub mod recipe_tree;
pub mod quests;
mod loadout;
mod device;
mod medicine;
pub mod pvp;
pub mod threat;
pub mod tonics;
pub mod trade;
pub mod tutorial;
pub mod view;
pub mod wire;
pub mod work;
pub mod zones;

use crate::core::screens::{Click, Screen};

/// Whether `screen` is the hut window or the body sheet (both are paper windows).
pub fn paper_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Hut(_) | Screen::HutTab(..) | Screen::Colonist(_) | Screen::ColonistTab(..) | Screen::Build(_) | Screen::Person(_) | Screen::Tab { window: registry::Window::Hut | registry::Window::Body | registry::Window::Build, .. })
}

/// The click a button id stands for in a paper window: a side tab, Back, Close, or a row of the
/// server's own list. Anything else (another window's action, a row out of range, a row that isn't
/// a button) is `None`.
pub fn paper_resolve(t: &build::Targets, id: ids::Id) -> Option<Click> {
    use ids::Act;
    use registry::Window;
    let row = usize::from(id.row);
    let (window, who) = match t.screen {
        Screen::Hut(w) | Screen::HutTab(w, _) | Screen::Tab { window: Window::Hut, target: w, .. } => (Window::Hut, w),
        Screen::Colonist(c) | Screen::ColonistTab(c, _) => (Window::Body, c.0),
        Screen::Tab { window: Window::Body, target, .. } => (Window::Body, target),
        Screen::Build(_) | Screen::Tab { window: Window::Build, .. } => (Window::Build, 0),
        Screen::Person(_) => return match id.act { Act::Close => Some(Click::Close), _ => None },
        _ => return None,
    };
    match id.act {
        Act::Close => Some(Click::Close),
        // Back: the hut returns to the workplace list, the body sheet to the town hall's citizens.
        Act::Back => {
            if window == Window::Build {
                return None;
            }
            if window == Window::Body && registry::shown(window, t.ext.hidden_tabs).next().is_none() {
                return None;
            }
            Some(Click::Open(if window == Window::Hut { Screen::Orders } else { Screen::Citizens }))
        }
        Act::PaperTab => registry::pressed(window, id.row, t.ext.hidden_tabs).map(|(slot, _)| {
            Click::Open(match window {
                Window::Hut => Screen::HutTab(who, slot),
                Window::Body => Screen::ColonistTab(crate::core::ColonistId(who), slot),
                Window::Build => Screen::Build(slot),
                Window::Colony => Screen::Camp,
            })
        }),
        Act::PaperRow => t.rows.get(row).filter(|c| **c != Click::Nothing).cloned(),
        Act::OrderStep if t.screen == Screen::Build(build_window::PLACED_SLOT) => {
            t.ext.orders.get(row / 2).copied().filter(|&id| id != 0).map(|id| Click::OrderStep { id, up: row % 2 == 1 })
        }
        Act::OrderCancel if t.screen == Screen::Build(build_window::PLACED_SLOT) => {
            t.ext.orders.get(row).copied().filter(|&id| id != 0).map(|id| Click::BuildOrderCancel { id })
        }
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod paper_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub(crate) mod lane_c_tests;
#[cfg(test)]
pub(crate) mod sheet_tests;
#[cfg(test)]
mod tab_snapshot_tests;
#[cfg(test)]
pub(crate) mod rtl_tests;
#[cfg(test)]
mod registry_tests;
#[cfg(test)]
mod data_tabs_tests;
#[cfg(test)]
mod work_tests;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod no_cut_tests;
#[cfg(test)]
pub(crate) mod kit_tests;
#[cfg(test)]
mod roster_tests;
#[cfg(test)]
pub(crate) mod world_tests;
