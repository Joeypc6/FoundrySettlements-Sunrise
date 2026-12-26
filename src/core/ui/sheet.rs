//! The colony sheets: the stock (`stock.rs`), orders and zones (`zones.rs`), trade (`trade.rs`),
//! operations (`operations.rs`) and fabrication bench (`bench.rs`) windows. They are paper windows like the hut window: a list of rows
//! with the click of each kept on the server, side tabs for the pages the old chest menus' bottom row
//! linked to, and Back and Close. Their buttons have their own actions ([`Act::SheetTab`],
//! [`Act::SheetRow`]).

use super::build::Targets;
use super::ids::{Act, Id};
use super::paper::{MAX_PAPER_ROWS, PaperView, Row, Rows, Tone, targets};
use super::registry::{self, Page, Subject, TabCtx, TabDef, Window};
use super::view::{Body, Txt, View};
use super::wire::Writer;
use crate::core::camp::Camp;
use crate::core::mobs::seller::{Held, SellerData};
use crate::core::permissions::{Action, Rank};
use crate::core::screens::{Click, Live, Screen};
use std::collections::BTreeMap;

pub const INFESTATION: TabDef = TabDef::opens(Window::Colony, "foundry:colony/infestation", "info", "screen.foundry_settlements.infest_title", 995, Screen::Infestation).visible(|ctx| !ctx.camp.infest_sites.is_empty());
pub const ROSTER: TabDef = TabDef::opens(Window::Colony, "foundry:colony/roster", "main", "screen.foundry_settlements.roster", 100, Screen::Camp);
pub const CITIZENS: TabDef = TabDef::opens(Window::Colony, "foundry:colony/citizens", "family", "ui.foundry_settlements.tab_citizens", 150, Screen::Citizens);
pub const WORK: TabDef = TabDef::opens(Window::Colony, "foundry:colony/work", "settings", "screen.foundry_settlements.work_tab", 800, Screen::Work);
pub const ORDERS: TabDef = TabDef::opens(Window::Colony, "foundry:colony/orders", "info", "screen.foundry_settlements.orders", 200, Screen::Orders);
pub const STOCK: TabDef = TabDef::opens(Window::Colony, "foundry:colony/stock", "inventory", "screen.foundry_settlements.stock", 300, Screen::Stock);
pub const REQUESTS: TabDef = TabDef::opens(Window::Colony, "foundry:colony/requests", "requests", "screen.foundry_settlements.requests", 400, Screen::Requests);
pub const RESEARCH: TabDef = TabDef::opens(Window::Colony, "foundry:colony/research", "stats", "screen.foundry_settlements.research", 500, Screen::Research);
pub const ROOMS: TabDef = TabDef::opens(Window::Colony, "foundry:colony/rooms", "happiness", "screen.foundry_settlements.rooms_button", 600, Screen::Rooms);
pub const PERMISSIONS: TabDef = TabDef::opens(Window::Colony, "foundry:colony/permissions", "workers", "screen.foundry_settlements.permissions", 700, Screen::Permissions(Rank::Friend as u8));
pub const SCHEDULE: TabDef = TabDef::opens(Window::Colony, "foundry:colony/schedule", "requests", "ui.foundry_settlements.schedule_open", 850, Screen::SCHEDULE);
pub const ACTIVITY: TabDef = TabDef::opens(Window::Colony, "foundry:colony/activity", "info", "ui.foundry_settlements.tab_activity", 900, Screen::Activity);

/// A sheet that is none of the side tabs' pages (trade, operations).
pub const NO_TAB: u8 = u8::MAX;
/// The most bytes a sheet's rows may take, under the opening's [`super::view::MAX_BYTES`].
pub const ROW_BUDGET: usize = 26_000;

/// Whether `screen` is a colony sheet.
pub fn is_sheet(screen: Screen) -> bool {
    matches!(screen, Screen::Stock | Screen::StockStorage(_) | Screen::Orders | Screen::Trade | Screen::Operations(_) | Screen::OperationPart(..) | Screen::Bench | Screen::Bills(_) | Screen::BillAdd(_) | Screen::Bill(_) | Screen::Tonics | Screen::TonicPolicy(_) | Screen::TonicRule(..) | Screen::Areas | Screen::Area(_) | Screen::Butcher(_) | Screen::Activity | Screen::Infestation | Screen::Corpse(_) | Screen::Memorials | Screen::CraftPermissions | Screen::MakeList(_) | Screen::Recipe(_) | Screen::Seller { .. })
        || matches!(screen, Screen::Tab { window: Window::Colony, target: 0, tab_id } if tab_id.data_index().is_some())
        || matches!(screen, Screen::Tab { window: Window::Colony, target: 0, tab_id } if matches!(registry::by_id(tab_id), Some(tab) if tab.window == Window::Colony && matches!(tab.page, Page::Rows { .. })))
}

fn tab_opening(screen: Screen) -> Option<&'static TabDef> {
    registry::tab_of_screen(screen).filter(|t| t.window == Window::Colony)
}

/// The side tab that opens `screen` ([`NO_TAB`] for none).
pub fn tab_of(screen: Screen) -> u8 {
    tab_opening(screen).map_or(NO_TAB, registry::slot)
}

/// One sheet as its builder leaves it.
pub struct Sheet<'a> {
    pub rows: Rows<'a>,
    pub title: Txt,
    pub sub: Txt,
    /// The side tab shown ([`NO_TAB`]: none).
    pub tab: u8,
    pub row_h: u8,
    /// Where the Back button goes (where the chest page's arrow went).
    pub back: Screen,
    pub body: fn(PaperView) -> Body,
}

/// The window for `screen` if it is a colony sheet (`None` for another screen, or a colonist or part
/// that is gone).
pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if let Screen::Tab { window: Window::Colony, target: 0, tab_id } = screen {
        return tab_view_in(registry::TABS, registry::SECTIONS, camp, screen, tab_id, viewer, live, scroll);
    }
    let rows = Rows::new(camp, viewer);
    let mut sheet = match screen {
        Screen::Stock => super::stock::page(rows, live),
        Screen::StockStorage(page) => super::stock::storage_page(rows, live, page),
        Screen::Orders => super::zones::page(rows),
        Screen::Trade => super::trade::page(rows, live),
        Screen::Bench => super::bench::page(rows, live),
        Screen::Bills(bench) => super::bills::page(rows, bench),
        Screen::BillAdd(bench) => super::bills::add_page(rows, bench),
        Screen::Bill(id) => super::bills::bill_page(rows, id)?,
        Screen::Tonics => super::tonics::page(rows),
        Screen::TonicPolicy(id) => super::tonics::policy_page(rows, id)?,
        Screen::TonicRule(id, kind) => super::tonics::rule_page(rows, id, kind)?,
        Screen::Areas => super::areas::page(rows),
        Screen::Area(id) => super::areas::area_page(rows, id)?,
        Screen::Butcher(table) => super::butcher::page(rows, live, table),
        Screen::Activity => super::activity::page(rows, live),
        Screen::Corpse(id) => super::graveyard::corpse_page(rows, id, live)?,
        Screen::Memorials => super::graveyard::memorials_page(rows, live),
        Screen::CraftPermissions => super::craft::page(rows),
        Screen::MakeList(order) => super::recipe_tree::list_page(rows, order),
        Screen::Recipe(target) => super::recipe_tree::page(rows, live.make.as_ref(), target)?,
        Screen::Operations(id) => super::operations::page(rows, id, live)?,
        Screen::OperationPart(id, part) => super::operations::part_page(rows, id, part, live)?,
        _ => return None,
    };
    if let Some(tab) = tab_opening(screen) {
        registry::sections(tab.id, &mut sheet.rows, &TabCtx { camp, viewer, live, subject: Subject::Colony });
    }
    Some(finish(camp, screen, viewer, scroll, sheet))
}

pub(super) fn tab_view_in(
    defs: &[&TabDef],
    sections: &[&registry::SectionDef],
    camp: &Camp,
    screen: Screen,
    tab_id: registry::TabId,
    viewer: u128,
    live: &Live,
    scroll: u16,
) -> Option<(View, Targets)> {
    let ctx = TabCtx { camp, viewer, live, subject: Subject::Colony };
    let (slot, tab, row_h, rows) = registry::page_of(defs, sections, Window::Colony, tab_id, &ctx)?;
    let sheet = Sheet {
        rows,
        title: Txt::key(tab.title),
        sub: Txt::lit(camp.name.clone()),
        tab: slot,
        row_h,
        back: Screen::Camp,
        body: Body::Zones,
    };
    Some(finish(camp, screen, viewer, scroll, sheet))
}

/// A mob seller's window; it has no colony, so the side tabs are all hidden.
pub fn seller_view(screen: Screen, data: &SellerData, cart: &BTreeMap<String, i32>, slots: &[Option<Held>], viewer: u128, scroll: u16) -> (View, Targets) {
    let camp = Camp::new(0, "", [0, 0, 0]);
    let sheet = super::trade::seller_page(Rows::new(&camp, viewer), data, cart, slots);
    let (mut view, mut t) = finish(&camp, screen, viewer, scroll, sheet);
    view.hidden_tabs = u32::MAX;
    t.ext.hidden_tabs = u32::MAX;
    (view, t)
}

/// A row with an item's icon and no button.
pub fn goods(icon: &str, title: Txt, sub: Txt, value: Txt) -> Row {
    Row::Goods { icon: icon.to_owned(), title, sub, value, tone: Tone::Muted, buttons: Vec::new(), tip: None }
}

/// A row with an item's icon, no button, and a hover tooltip.
pub fn goods_tip(icon: &str, title: Txt, sub: Txt, value: Txt, tone: Tone, tip: Option<Txt>) -> Row {
    Row::Goods { icon: icon.to_owned(), title, sub, value, tone, buttons: Vec::new(), tip }
}

/// How many of the rows fit the wire: the byte budget and the paper window's row limit (one is kept
/// for the "more" line).
fn fitting(rows: &[Row]) -> usize {
    let mut w = Writer::default();
    for (i, row) in rows.iter().enumerate() {
        row.write(&mut w);
        if w.buf.len() > ROW_BUDGET || (i + 1 >= MAX_PAPER_ROWS && rows.len() > MAX_PAPER_ROWS) {
            return i;
        }
    }
    rows.len()
}

pub(crate) fn finish(camp: &Camp, screen: Screen, viewer: u128, scroll: u16, s: Sheet) -> (View, Targets) {
    let Sheet { rows: mut b, title, sub, tab, row_h, back, body } = s;
    let keep = fitting(&b.rows);
    if keep < b.rows.len() {
        let more = b.rows.len() - keep;
        b.rows.truncate(keep);
        b.clicks.truncate(keep);
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.sheet_more".into(), args: vec![Txt::lit(more.to_string())] }, Tone::Muted));
    }
    let paper = PaperView { offer_base: 0, tab, title: title.clone(), sub, row_h, rows: std::mem::take(&mut b.rows), back: true };
    let view = View { title, scroll, manage: camp.can(viewer, Action::ManageHuts), edit_perms: camp.can(viewer, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: body(paper) };
    let mut t = targets(screen, std::mem::take(&mut b.clicks));
    t.ext.sheet_back = Some(back);
    (view, t)
}

/// The click a button id stands for in a colony sheet: a side tab, Back, Close, or a row of the
/// server's own list. Anything else is `None`.
pub fn resolve(t: &Targets, id: Id) -> Option<Click> {
    let row = usize::from(id.row);
    match id.act {
        Act::Close => Some(Click::Close),
        Act::Back => t.ext.sheet_back.map(Click::Open),
        Act::SheetTab => registry::colony_tab_click(id.row, t.ext.hidden_tabs, None),
        Act::SheetRow => t.rows.get(row).filter(|c| **c != Click::Nothing).cloned(),
        Act::TradeStep => {
            let r = row / 8;
            let op = (row % 8) as u8;
            resolve_trade_step(t.rows.get(r)?, op)
        }
        _ => None,
    }
}

fn resolve_trade_step(base: &Click, op: u8) -> Option<Click> {
    use crate::core::traders::Act as Deal;
    if op > 5 {
        return None;
    }
    let delta = [-1_000_000, -10, -1, 1, 10, 1_000_000][usize::from(op)];
    match base {
        Click::Trade(Deal::AdjustItem { item, .. }) => Some(Click::Trade(Deal::AdjustItem { item: item.clone(), delta })),
        Click::Seller(Deal::AdjustItem { item, .. }) => Some(Click::Seller(Deal::AdjustItem { item: item.clone(), delta })),
        Click::Trade(Deal::TogglePrisoner(id)) => (op <= 2 || op >= 3).then_some(Click::Trade(Deal::TogglePrisoner(*id))),
        Click::Trade(Deal::ToggleAnimal(u)) => (op <= 2 || op >= 3).then_some(Click::Trade(Deal::ToggleAnimal(*u))),
        Click::Trade(Deal::ToggleCaptive(i)) => (op <= 2 || op >= 3).then_some(Click::Trade(Deal::ToggleCaptive(*i))),
        _ => None,
    }
}
