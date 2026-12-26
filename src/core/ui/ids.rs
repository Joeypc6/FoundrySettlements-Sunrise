//! The button-id scheme: what the client's press sends and the server decodes.
//!
//! One `i32` (never negative) carries
//!
//! ```text
//! bit 30      right click
//! bits 20-29  the list's scroll (rows) when the press was made, so a redraw keeps the place
//! bits 12-19  the action ([`Act`])
//! bits 0-11   the row: an index into the list the server built for this window (or an enum index)
//! ```
//!
//! An id names a row of the server's own list, never an entity: the server resolves it against the
//! [`super::build::Targets`] it kept when it opened the window, so a forged id can only reach
//! something that was on the player's window. Unknown actions and rows out of range are refused.
//!
//! Actions 1-31 are the town hall, prison and arrest windows; 32-63 the hut window and the body
//! sheet; 64-127 the work order, request, room and research windows; 128 and up the colony sheets
//! (stock, orders and zones, trade, operations).

use super::super::screens::Screen;

pub const MAX_ROW: u16 = 0xFFF;
pub const MAX_SCROLL: u16 = 0x3FF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Act {
    Close = 2,
    /// The prison's Back (to the town hall) and the arrest list's Back (to the prison).
    Back = 3,
    /// Row = the citizens list's row: open that colonist's body sheet.
    OpenCitizen = 4,
    /// Row = the rank (0..4) whose actions the permissions tab shows.
    PermRank = 5,
    /// Row = the action (0..) to toggle for the shown rank.
    PermToggle = 6,
    /// Row = the player's row: cycle their rank.
    PermPlayer = 7,
    /// Row = a [`Link`]: another page (still the chest menu until its lane converts it).
    Link = 8,
    /// Row = prisoner row * 4 + the order's index in `prison::Order::ALL`.
    PrisonerOrder = 9,
    /// Row = prisoner row: the operations page for that prisoner.
    PrisonerOps = 10,
    OpenArrest = 11,
    /// Row = the guest's row: order the arrest.
    ArrestGuest = 12,
    // 32..=63: the hut window and the body sheet (the paper windows).
    /// Row = the slot of a side tab of the hut window or the body sheet.
    PaperTab = 32,
    /// Row = a row of the paper window's list (an index into the server's own `Targets::rows`).
    PaperRow = 33,
    CargoOffer = 34,
    BatterySlot = 35,
    /// Row = `row * 8 + k`: the `k`th card or option of a row of any window's list (`Click::Many`).
    Cell = 36,
    // Lane C (work orders, requests, rooms, research) takes 64 and up; lane B's windows have 32..63.
    /// Row = the order's row * 2 + 1 to raise its priority by one, + 0 to lower it.
    OrderStep = 64,
    /// Row = the order's row: cancel it (the first press arms, a second confirms).
    OrderCancel = 65,
    /// Row = the order's row: open its builder's body sheet.
    OrderBuilder = 66,
    /// Row = 0: the work orders list, 1: the requests list (the two tabs of that page).
    WorkTab = 67,
    /// Row = the request's row: hand it in (a decor request orders it made).
    RequestHandIn = 68,
    /// Row = the request's row: withdraw it.
    RequestWithdraw = 69,
    /// Row = the room's row in the list: show its details.
    RoomSelect = 70,
    /// Row = the shown room's owner (sleeper): open their body sheet.
    RoomOwner = 71,
    /// Row = a research branch (tab).
    ResearchTab = 72,
    /// Row = a node of the shown branch: show its details.
    ResearchSelect = 73,
    /// Start the selected research.
    ResearchStart = 74,
    /// Cancel the selected research (if it runs).
    ResearchCancel = 75,
    /// Row = a node of the shown branch: queue it (shift + click).
    ResearchQueue = 83,
    /// Row = a queued topic: take it out.
    ResearchUnqueue = 84,
    // REPAIR-RP5: damaged-building rows in the work orders window.
    DamageRepair = 76,
    /// Row = the order's row: what it is short of.
    OrderRecipe = 81,
    /// Row = the request's row: how its item is made.
    RequestRecipe = 82,
    // FACTIONS-EVO U1 (begin)
    FactionSelect = 78,
    FactionPane = 79,
    FactionGift = 80,
    // FACTIONS-EVO U1 (end)
    // 128 and up: the colony sheets (stock, orders and zones, trade, operations).
    /// Row = the slot of a side tab of a colony sheet (`registry::tabs(Window::Colony)`).
    SheetTab = 128,
    /// Row = a row of the sheet's list (an index into the server's own `Targets::rows`). The right bit
    /// is the second action of a row that has one (sell all, cancel a bill).
    SheetRow = 129,
    /// Row = `(colonist row - scroll) * WORKS + work` in the Work window.
    WorkCell = 130,
    /// The Work window's manual priorities switch.
    WorkMode = 131,
    /// Row = `row * 8 + op` in the Trade window (op: 0=-all, 1=-10, 2=-1, 3=+1, 4=+10, 5=+all).
    TradeStep = 132,
    ScheduleCell = 133,
    ScheduleName = 134,
    SchedulePreset = 135,
    ScheduleCopy = 136,
    ScheduleOpen = 137,
    /// Row = the hour kind's place in `HourKind::ALL`: take it as the brush, or put it down.
    ScheduleBrush = 138,
    /// Row = `schedule::span_row`: paint hours of one colonist with the brush. The right bit clears them.
    ScheduleFill = 139,
}

impl Act {
    pub const ALL: [Act; 48] = [
        Act::Close,
        Act::Back,
        Act::OpenCitizen,
        Act::PermRank,
        Act::PermToggle,
        Act::PermPlayer,
        Act::Link,
        Act::PrisonerOrder,
        Act::PrisonerOps,
        Act::OpenArrest,
        Act::ArrestGuest,
        Act::PaperTab,
        Act::PaperRow,
        Act::CargoOffer,
        Act::BatterySlot,
        Act::Cell,
        Act::OrderStep,
        Act::OrderCancel,
        Act::OrderBuilder,
        Act::WorkTab,
        Act::RequestHandIn,
        Act::RequestWithdraw,
        Act::RoomSelect,
        Act::RoomOwner,
        Act::ResearchTab,
        Act::ResearchSelect,
        Act::ResearchStart,
        Act::ResearchCancel,
        Act::DamageRepair,
        // FACTIONS-EVO U1 (begin)
        Act::FactionSelect,
        Act::FactionPane,
        Act::FactionGift,
        // FACTIONS-EVO U1 (end)
        Act::OrderRecipe,
        Act::RequestRecipe,
        Act::ResearchQueue,
        Act::ResearchUnqueue,
        Act::SheetTab,
        Act::SheetRow,
        Act::WorkCell,
        Act::WorkMode,
        Act::TradeStep,
        Act::ScheduleCell,
        Act::ScheduleName,
        Act::SchedulePreset,
        Act::ScheduleCopy,
        Act::ScheduleOpen,
        Act::ScheduleBrush,
        Act::ScheduleFill,
    ];

    pub fn from_u8(v: u8) -> Option<Act> {
        Act::ALL.into_iter().find(|a| *a as u8 == v)
    }
}

/// The pages the town hall links to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    WorkOrders,
    Rooms,
    Stock,
    Orders,
    Research,
    Requests,
    Prison,
    // FACTIONS-EVO U1 (begin)
    Factions,
    // FACTIONS-EVO U1 (end)
}

impl Link {
    pub const ALL: [Link; 8] = [Link::WorkOrders, Link::Rooms, Link::Stock, Link::Orders, Link::Research, Link::Requests, Link::Prison, Link::Factions];

    pub fn from_row(row: u16) -> Option<Link> {
        Link::ALL.get(usize::from(row)).copied()
    }

    pub fn row(self) -> u16 {
        Link::ALL.iter().position(|l| *l == self).unwrap_or(0) as u16
    }

    pub fn screen(self) -> Screen {
        match self {
            Link::WorkOrders => Screen::WorkOrders(0),
            Link::Rooms => Screen::Rooms,
            Link::Stock => Screen::Stock,
            Link::Orders => Screen::Orders,
            Link::Research => Screen::Research,
            Link::Requests => Screen::Requests,
            Link::Prison => Screen::Prison,
            // FACTIONS-EVO U1 (begin)
            Link::Factions => Screen::Factions { faction: 0, pane: 0 },
            // FACTIONS-EVO U1 (end)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id {
    pub act: Act,
    pub row: u16,
    pub scroll: u16,
    pub right: bool,
}

impl Id {
    pub fn new(act: Act, row: u16) -> Id {
        Id { act, row, scroll: 0, right: false }
    }

    pub fn with_scroll(mut self, scroll: u16) -> Id {
        self.scroll = scroll.min(MAX_SCROLL);
        self
    }

    pub fn with_right(mut self, right: bool) -> Id {
        self.right = right;
        self
    }

    pub fn encode(self) -> i32 {
        (i32::from(self.right) << 30) | (i32::from(self.scroll.min(MAX_SCROLL)) << 20) | (i32::from(self.act as u8) << 12) | i32::from(self.row.min(MAX_ROW))
    }

    /// `None` for a negative id, an unknown action, or stray high bits.
    pub fn decode(id: i32) -> Option<Id> {
        if id < 0 {
            return None;
        }
        let act = Act::from_u8(((id >> 12) & 0xFF) as u8)?;
        Some(Id { act, row: (id & 0xFFF) as u16, scroll: ((id >> 20) & 0x3FF) as u16, right: (id >> 30) & 1 == 1 })
    }
}
