//! The colony sheets: the stock (`stock.rs`), orders and zones (`zones.rs`), trade (`trade.rs`),
//! operations (`operations.rs`) and fabrication bench (`bench.rs`) windows. They are paper windows like the hut window: a list of rows
//! with the click of each kept on the server, side tabs for the pages the old chest menus' bottom row
//! linked to, and Back and Close. Their buttons have their own actions ([`Act::SheetTab`],
//! [`Act::SheetRow`]).

use super::build::Targets;
use super::ids::{Act, Id};
use super::paper::{MAX_PAPER_ROWS, PaperView, Row, Rows, Tone, targets};
use super::view::{Body, Txt, View};
use super::wire::Writer;
use crate::core::camp::Camp;
use crate::core::permissions::{Action, Rank};
use crate::core::screens::{Click, Live, Screen};

/// What the side tabs open, in the order of `paper::tabs(Paper::Colony)`.
pub const TAB_SCREENS: [Screen; 7] = [Screen::Camp, Screen::Orders, Screen::Stock, Screen::Requests, Screen::Research, Screen::Rooms, Screen::Permissions(Rank::Friend as u8)];
/// A sheet that is none of the side tabs' pages (trade, operations).
pub const NO_TAB: u8 = u8::MAX;
/// The most bytes a sheet's rows may take, under the opening's [`super::view::MAX_BYTES`].
pub const ROW_BUDGET: usize = 26_000;

/// Whether `screen` is a colony sheet.
pub fn is_sheet(screen: Screen) -> bool {
    matches!(screen, Screen::Stock | Screen::Orders | Screen::Trade | Screen::Operations(_) | Screen::OperationPart(..) | Screen::Bench)
}

/// The side tab that opens `screen` ([`NO_TAB`] for none).
pub fn tab_of(screen: Screen) -> u8 {
    TAB_SCREENS.iter().position(|s| *s == screen).map_or(NO_TAB, |i| i as u8)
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
    let rows = Rows::new(camp, viewer);
    let sheet = match screen {
        Screen::Stock => super::stock::page(rows, live),
        Screen::Orders => super::zones::page(rows),
        Screen::Trade => super::trade::page(rows),
        Screen::Bench => super::bench::page(rows, live),
        Screen::Operations(id) => super::operations::page(rows, id, live)?,
        Screen::OperationPart(id, part) => super::operations::part_page(rows, id, part, live)?,
        _ => return None,
    };
    Some(finish(camp, screen, viewer, scroll, sheet))
}

/// A row with an item's icon and no button.
pub fn goods(icon: &str, title: Txt, sub: Txt, value: Txt) -> Row {
    Row::Goods { icon: icon.to_owned(), title, sub, value, tone: Tone::Muted, buttons: Vec::new() }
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

fn finish(camp: &Camp, screen: Screen, viewer: u128, scroll: u16, s: Sheet) -> (View, Targets) {
    let Sheet { rows: mut b, title, sub, tab, row_h, back, body } = s;
    let keep = fitting(&b.rows);
    if keep < b.rows.len() {
        let more = b.rows.len() - keep;
        b.rows.truncate(keep);
        b.clicks.truncate(keep);
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.sheet_more".into(), args: vec![Txt::lit(more.to_string())] }, Tone::Muted));
    }
    let paper = PaperView { tab, title: title.clone(), sub, row_h, rows: std::mem::take(&mut b.rows), back: true };
    let view = View { title, scroll, manage: camp.can(viewer, Action::ManageHuts), edit_perms: camp.can(viewer, Action::EditPermissions), body: body(paper) };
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
        Act::SheetTab => TAB_SCREENS.get(row).copied().map(Click::Open),
        Act::SheetRow => t.rows.get(row).filter(|c| **c != Click::Nothing).cloned(),
        _ => None,
    }
}
