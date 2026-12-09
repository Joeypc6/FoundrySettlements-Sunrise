//! The windows of the work orders, requests, rooms and research pages: what the server keeps beside their
//! views (`Ext`), which screens they draw, and the map from a button id to the click it stands for.
//! `build.rs` hands these screens to this file; nothing else of the town hall, prison or arrest windows
//! is touched.

use super::build::Targets;
use super::ids::{Act, Id, Link};
use super::view::{Body, Txt};
use super::{orders, research, rooms};
use crate::core::{ColonistId, Pos};
use crate::core::camp::Camp;
use crate::core::room_info::RoomKey;
use crate::core::screens::{Click, Live, Screen};

/// What the rows of these windows stand for, kept on the server (never sent).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ext {
    /// The work orders' ids, in the rows' order, and each one's builder.
    pub orders: Vec<u32>,
    pub builders: Vec<Option<ColonistId>>,
    // REPAIR-RP5: damaged buildings' origins in the work orders window's Damaged section.
    pub damaged: Vec<Pos>,
    pub requests: Vec<u32>,
    /// The rooms' keys, in the table's order, and the shown room's sleepers.
    pub rooms: Vec<RoomKey>,
    pub owners: Vec<ColonistId>,
    /// The colonist the rooms window's Back returns to.
    pub back: Option<ColonistId>,
    /// How many branch tabs the research window has, the shown one, and the topics of the shown branch.
    pub branches: usize,
    pub branch: u8,
    pub nodes: Vec<&'static str>,
    pub selected: Option<usize>,
    /// Where the Back button of a colony sheet leads (`sheet.rs`).
    pub sheet_back: Option<Screen>,
    /// The strip's slots left out of the window (`registry::hidden`).
    pub hidden_tabs: u32,
}

/// Whether `screen` is one of these windows.
pub fn is_window(screen: Screen) -> bool {
    matches!(screen, Screen::WorkOrders(_) | Screen::Requests | Screen::Rooms | Screen::Room(_) | Screen::Research)
}

/// The window's title and body for `screen`, filling `t`; `None` for a screen that isn't one of these.
pub fn view(camp: &Camp, screen: Screen, live: &Live, t: &mut Targets, camp_title: Txt) -> Option<(Txt, Body)> {
    Some(match screen {
        Screen::WorkOrders(_) => (camp_title, Body::Orders(orders::orders(camp, live, &mut t.ext))),
        Screen::Requests => (camp_title, Body::Requests(orders::requests(camp, &mut t.ext))),
        Screen::Rooms | Screen::Room(_) => (camp_title, Body::Rooms(rooms::rooms(camp, screen, &mut t.ext))),
        Screen::Research => {
            let (title, body) = research::research(camp, &mut t.ext);
            (title, Body::Research(body))
        }
        _ => return None,
    })
}

/// The click for a button of one of these windows: `None` when `t.screen` isn't one of them; `Some(None)`
/// for an id the window doesn't have (another window's action, a row out of range).
pub fn resolve(t: &Targets, id: Id) -> Option<Option<Click>> {
    if !is_window(t.screen) {
        return None;
    }
    let e = &t.ext;
    let row = usize::from(id.row);
    let hall = !matches!(t.screen, Screen::Research | Screen::Rooms | Screen::Room(_));
    let rooms = matches!(t.screen, Screen::Rooms | Screen::Room(_));
    Some((|| {
        Some(match id.act {
            // The town hall's side tabs and links (the research window is a book without them).
            Act::Tab if hall => super::hall::press(t, id.row)?,
            Act::Link if hall => Click::Open(Link::from_row(id.row)?.screen()),
            Act::SheetTab if rooms => super::registry::pressed(super::registry::Window::Colony, id.row, e.hidden_tabs).and_then(|(_, tab)| match tab.page {
                super::registry::Page::Screen(s) => Some(Click::Open(s)),
                _ => None,
            })?,
            Act::Close => Click::Close,
            Act::Back if rooms => Click::Open(e.back.map_or(Screen::Camp, Screen::Colonist)),
            Act::Back if !hall => Click::Open(Screen::Camp),
            // Work orders and requests.
            Act::WorkTab if matches!(t.screen, Screen::WorkOrders(_) | Screen::Requests) => Click::Open(match id.row {
                0 => Screen::WorkOrders(0),
                1 => Screen::Requests,
                _ => return None,
            }),
            Act::OrderStep if matches!(t.screen, Screen::WorkOrders(_)) => Click::OrderStep { id: *e.orders.get(row / 2)?, up: row % 2 == 1 },
            Act::OrderCancel if matches!(t.screen, Screen::WorkOrders(_)) => Click::OrderCancel { id: *e.orders.get(row)? },
            Act::OrderBuilder if matches!(t.screen, Screen::WorkOrders(_)) => Click::Open(Screen::Colonist((*e.builders.get(row)?)?)),
            // REPAIR-RP5
            Act::DamageRepair if matches!(t.screen, Screen::WorkOrders(_)) => Click::DamageRepair { building: *e.damaged.get(row)? },
            Act::DamageClear if matches!(t.screen, Screen::WorkOrders(_)) => Click::DamageClear { building: *e.damaged.get(row)? },
            Act::RequestHandIn if t.screen == Screen::Requests => Click::RequestHandIn(*e.requests.get(row)?),
            Act::RequestWithdraw if t.screen == Screen::Requests => Click::RequestWithdraw(*e.requests.get(row)?),
            // Rooms.
            Act::RoomSelect if matches!(t.screen, Screen::Rooms | Screen::Room(_)) => Click::Open(Screen::Room(rooms::key_at(e, row)?)),
            Act::RoomOwner if matches!(t.screen, Screen::Rooms | Screen::Room(_)) => Click::Open(Screen::Colonist(*e.owners.get(row)?)),
            // Research.
            Act::ResearchTab if t.screen == Screen::Research && row < e.branches => Click::ResearchView { tab: u8::try_from(row).ok()?, page: 0 },
            Act::ResearchSelect if t.screen == Screen::Research && row < e.nodes.len() => Click::ResearchView { tab: e.branch, page: u8::try_from(row + 1).ok()? },
            Act::ResearchStart if t.screen == Screen::Research => Click::ResearchStart(e.nodes.get(e.selected?)?),
            Act::ResearchCancel if t.screen == Screen::Research => Click::ResearchCancel(e.nodes.get(e.selected?)?),
            _ => return None,
        })
    })())
}
