//! The ribbons of the town hall's book.

use super::build::Targets;
use super::registry::{self, Page, TabDef, Window};
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Screen};

pub const OVERVIEW: TabDef = TabDef::opens(Window::Hall, "foundry:hall/overview", "red_wax_home", "ui.foundry_settlements.tab_overview", 100, Screen::Camp);
pub const CITIZENS: TabDef = TabDef::opens(Window::Hall, "foundry:hall/citizens", "red_wax_citizens", "ui.foundry_settlements.tab_citizens", 200, Screen::Citizens);
pub const WORK: TabDef = TabDef::opens(Window::Hall, "foundry:hall/work", "red_wax_work", "screen.foundry_settlements.work_tab", 700, Screen::Work);
pub const PERMISSIONS: TabDef = TabDef::opens(Window::Hall, "foundry:hall/permissions", "red_wax_permissions", "ui.foundry_settlements.tab_permissions", 300, Screen::Permissions(Rank::Friend as u8));
pub const WORK_ORDERS: TabDef = TabDef::opens(Window::Hall, "foundry:hall/work_orders", "red_wax_work_orders", "ui.foundry_settlements.tab_work_orders", 400, Screen::WorkOrders(0));
pub const ROOMS: TabDef = TabDef::opens(Window::Hall, "foundry:hall/rooms", "red_wax_information", "ui.foundry_settlements.tab_rooms", 500, Screen::Rooms);
pub const STOCK: TabDef = TabDef::opens(Window::Hall, "foundry:hall/stock", "red_wax_actions", "ui.foundry_settlements.tab_stock", 600, Screen::Stock);
pub const ACTIVITY: TabDef = TabDef::opens(Window::Hall, "foundry:hall/activity", "red_wax_information", "ui.foundry_settlements.tab_activity", 800, Screen::Activity);

/// The click of a ribbon press. The permissions page opens at the rank the window already shows.
pub fn press(t: &Targets, row: u16) -> Option<Click> {
    let (_, tab) = registry::pressed(Window::Hall, row, t.ext.hidden_tabs)?;
    let Page::Screen(screen) = tab.page else { return None };
    Some(Click::Open(match screen {
        Screen::Permissions(_) => Screen::Permissions(t.rank),
        other => other,
    }))
}
