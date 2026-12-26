//! Composes a window: a [`View`] plus the client's scroll, pointer and font become draw commands and
//! the rectangles that react to a press. Pure (the font and the translation come in through
//! [`Env`]), so the unit tests and the offline preview (`tools/ui_preview.py`) run the very code the
//! client runs; the engine only executes the commands on the game's `DrawContext`.

mod paper;
pub use paper::LANGUAGE_CODE;
pub mod build_palette;
pub mod research_map;
pub mod work;
pub mod schedule;

use super::ids::{Act, Id, Link};
use super::layout::*;
use super::list::{ListGeom, Rect, ellipsize, inside};
use super::paper::{Row, Tone};
use super::registry::Window;
use super::view::{Body, CitizenRow, GuestRow, Kind, Overview, Permissions, PrisonerRow, Txt, View};
use crate::core::people;
use paper::Page;
use crate::core::prison::Order;

/// One thing to draw, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// The whole texture `tex` (a file name in `textures/gui/window/`) stretched into `dst`.
    Sprite { tex: String, dst: Rect },
    Fill { rect: Rect, argb: u32 },
    /// Text whose top left is `at`.
    Text { text: String, at: [f32; 2], argb: u32, shadow: bool, scale: f32 },
    /// Item `item`'s icon, `size` square with its top left at `at`.
    Item { item: String, at: [f32; 2], size: f32 },
    /// A tooltip at the pointer.
    Tooltip(Vec<String>),
    /// Text falling to the right at 45 degrees, its right end (vertically centred) at `end`.
    Slanted { text: String, end: [f32; 2], argb: u32 },
}

/// What a press on a rectangle does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Send this button to the server (the client adds the scroll and the right-click bit).
    Send(Id),
    /// Scroll the list by rows (an arrow).
    Scroll(i64),
    /// A press on the scrollbar's track: page toward the press.
    Track,
    /// Move the sideways columns by this many.
    Pan(i64),
    /// Only a tooltip: a press does nothing.
    Info,
    /// Focus the Stock tab's search box.
    StockSearch,
    /// Clear the Stock tab's search box.
    StockClear,
    /// Toggle the Stock tab's sort order (Count / Name).
    StockSort,
    ResearchJumpRunning,
    ResearchCloseNote,
    /// Focus the research window's search box.
    ResearchSearch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StockSort {
    #[default]
    Count,
    Name,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StockFilter<'a> {
    pub query: &'a str,
    pub sort: StockSort,
    pub focused: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub target: Target,
    /// A disabled button still takes the press (and sends nothing).
    pub enabled: bool,
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListInfo {
    pub geom: ListGeom,
    pub track: Rect,
}

/// One ellipsized text draw, recorded so tests can reject unintended cuts and verify table-cell tooltips.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub rect: Rect,
    pub shown: String,
    pub full: String,
    pub table_cell: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub size: [f32; 2],
    pub cmds: Vec<Cmd>,
    pub hits: Vec<Hit>,
    pub list: Option<ListInfo>,
    /// The scroll after clamping.
    pub scroll: usize,
    /// The sideways columns, for a window that has them.
    pub pan: Option<ColumnScroll>,
    /// Any text that had to be ellipsized while composing this frame.
    pub cuts: Vec<Cut>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnScroll {
    /// The first column shown.
    pub column: usize,
    pub max: usize,
}

impl ColumnScroll {
    pub fn moved(self, delta: i64) -> usize {
        (self.column as i64 + delta).clamp(0, self.max as i64) as usize
    }
}

impl Frame {
    /// The topmost reactive rectangle under `at`.
    pub fn hit_at(&self, at: [f32; 2]) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| inside(h.rect, at))
    }
}

/// The font, the translation and the client's pointer.
pub struct Env<'a> {
    pub measure: &'a dyn Fn(&str) -> f32,
    pub tr: &'a dyn Fn(&str) -> Option<String>,
    /// The pointer from the window's top left.
    pub pointer: [f32; 2],
    /// The button (encoded id) pressed a moment ago: it draws pressed until the server redraws.
    pub pressed: Option<i32>,
}

/// A window's size.
pub fn size(_kind: Kind) -> [f32; 2] {
    paper::SIZE
}

/// The left edge of the page's content.
/// The widest line of a tooltip; it fits beside the pointer on the smallest window (427 wide).
const TIP_W: f32 = 200.0;
const LEFT: f32 = paper::PX + 26.0;

/// A left column of `full` pixels on the design's 348; a narrower page gives it the same share.
fn column(page: Page, full: f32) -> f32 {
    if page.narrow() { (page.inner_w() * full / 348.0).floor() } else { full }
}

/// The Citizens page's detail column.
fn citizen_column(page: Page) -> f32 {
    if page.narrow() { (page.inner_w() * 0.42).floor() } else { 156.0 }
}

const OVERVIEW_ROW_H: f32 = 11.0;

/// The overview's lower right: where section rows and events scroll.
fn overview_list(page: Page) -> Rect {
    let col_w = column(page, 178.0);
    let w = page.inner_w() - col_w - 16.0 - ARROW[0] - 4.0;
    [LEFT + col_w + 16.0, 146.0, w, page.footer_y() - 3.0 - 146.0]
}

/// The list a view scrolls: its geometry (`None` for a view without one).
pub fn list_geom(view: &View) -> Option<ListGeom> {
    list_geom_on(view, Page::FULL)
}

fn list_geom_on(view: &View, page: Page) -> Option<ListGeom> {
    let iw = page.inner_w();
    match &view.body {
        Body::Overview(o) => (!o.rows.is_empty()).then(|| ListGeom::fixed(overview_list(page), OVERVIEW_ROW_H, o.rows.len() + 1 + o.events.len().clamp(1, 3))),
        Body::BatteryBuffer(_) => None,
        Body::Citizens(rows) => {
            let col = citizen_column(page);
            Some(ListGeom::fixed([LEFT + col + 10.0, 40.0, iw - col - 28.0, 153.0], 17.0, rows.len()))
        }
        Body::Permissions(p) => {
            let col = column(page, 140.0);
            Some(ListGeom::fixed([LEFT + col + 12.0, 38.0, iw - col - 30.0, 168.0], 14.0, p.actions.len()))
        }
        Body::Prison(rows) => Some(ListGeom::fixed([LEFT, 42.0, iw - 18.0, 140.0], if page.narrow() { 64.0 } else { 46.0 }, rows.len())),
        Body::Arrest(rows) => Some(ListGeom::fixed([LEFT, 42.0, iw - 18.0, 154.0], 22.0, rows.len())),
        Body::Stock(p) => Some(page.stock_geom(p)),
        Body::BuildPalette(p) => Some(build_palette::geom_default(p)),
        Body::Hut(p) | Body::Colonist(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Letter(p) | Body::Activity(p) | Body::Build(p) | Body::Person(p) => Some(page.geom(p)),
        Body::Orders(_) | Body::Requests(_) | Body::Rooms(_) => draw_c::geom(view),
        Body::Research(_) => None,
        // FACTIONS-EVO U1 (begin)
        Body::Factions(f) => {
            let col = column(page, 152.0);
            let w = if page.narrow() { iw - col - 32.0 } else { 152.0 };
            Some(ListGeom::fixed([LEFT + col + 14.0, 116.0, w, 88.0], 11.0, f.pane_rows()))
        }
        // FACTIONS-EVO U1 (end)
        Body::Work(w) => Some(work::geom(w)),
        Body::Schedule(s) => Some(schedule::geom(s)),
    }
}

/// Whether the window lays itself out for the screen; the others keep their own size and place.
pub fn reflows(view: &View) -> bool {
    !matches!(view.body, Body::Work(_) | Body::Schedule(_) | Body::Orders(_) | Body::Requests(_) | Body::Rooms(_) | Body::Research(_) | Body::BuildPalette(_))
}

/// The window's top left on the screen: where the menu centred it, unless it had to shrink to the screen.
pub fn paper_origin(view: &View, centred: [f32; 2], viewport: [f32; 2]) -> [f32; 2] {
    if !reflows(view) {
        return centred;
    }
    let size = Page::fitted(viewport).size;
    std::array::from_fn(|i| if size[i] < paper::SIZE[i] { ((viewport[i] - size[i]) / 2.0).floor() } else { centred[i] })
}

pub fn compose(view: &View, scroll: usize, env: &Env) -> Frame {
    compose_at(view, scroll, 0, env)
}

/// [`compose`] with the Stock tab's client-side search and sort filter.
pub fn compose_stock(view: &View, scroll: usize, filter: StockFilter<'_>, env: &Env) -> Frame {
    compose_stock_sized(view, scroll, filter, paper::SIZE, env)
}

/// [`compose_stock`] on a screen of `viewport` GUI pixels.
pub fn compose_stock_sized(view: &View, scroll: usize, filter: StockFilter<'_>, viewport: [f32; 2], env: &Env) -> Frame {
    if let Body::Stock(p) = &view.body {
        return paper::compose_stock(view, p, scroll, filter, Page::fitted(viewport), env);
    }
    compose_at_sized(view, scroll, 0, viewport, env)
}

pub fn research_map_bounds(size: [f32; 2]) -> Rect {
    [46.0, 56.0, (size[0] - 62.0).max(1.0), (size[1] - 92.0).max(1.0)]
}

pub fn research_note_bounds(size: [f32; 2]) -> Rect {
    let map = research_map_bounds(size);
    [map[0] + map[2] - 190.0, map[1], 190.0, map[3]]
}

/// Compose with the client-owned research graph viewport.
pub fn compose_research(view: &View, scroll: usize, viewport: research_map::Viewport, env: &Env) -> Frame {
    if matches!(&view.body, Body::Research(_)) { return draw_c::compose_research(view, scroll, viewport, paper::SIZE, Default::default(), env); }
    compose_at(view, scroll, 0, env)
}

pub fn compose_research_sized(view: &View, scroll: usize, viewport: research_map::Viewport, size: [f32; 2], env: &Env) -> Frame {
    compose_research_searched(view, scroll, viewport, size, Default::default(), env)
}

/// [`compose_research_sized`] with the client's search box.
pub fn compose_research_searched(view: &View, scroll: usize, viewport: research_map::Viewport, size: [f32; 2], search: crate::core::ui::research_search::Search<'_>, env: &Env) -> Frame {
    if matches!(&view.body, Body::Research(_)) { return draw_c::compose_research(view, scroll, viewport, size, search, env); }
    compose_at(view, scroll, 0, env)
}

/// [`compose`] with the first sideways column to show (the Work window).
pub fn compose_at(view: &View, scroll: usize, column: usize, env: &Env) -> Frame {
    compose_at_sized(view, scroll, column, paper::SIZE, env)
}

/// [`compose_at`] on a screen of `viewport` GUI pixels: a window that [`reflows`] fits itself to it.
pub fn compose_at_sized(view: &View, scroll: usize, column: usize, viewport: [f32; 2], env: &Env) -> Frame {
    let page = Page::fitted(viewport);
    if let Body::BatteryBuffer(buffer) = &view.body {
        let n = buffer.slots.len();
        let columns = (n as f32).sqrt() as usize;
        let cell_width = if n == 1 { 112.0 } else { 92.0 };
        let cell_height = match columns {
            4 => 34.0,
            3 => 48.0,
            _ => 68.0,
        };
        let gap = 8.0;
        let width = columns as f32 * cell_width + (columns.saturating_sub(1)) as f32 * gap;
        let left = (paper::SIZE[0] - width) / 2.0;
        let top = 68.0;
        let mut cmds = vec![Cmd::Text { text: view.title.render(env.tr), at: [left, 40.0], argb: 0xFF302418, shadow: false, scale: 1.0 }, Cmd::Text { text: format!("{} • {}/{} EU", format!("{:?}", buffer.tier).to_uppercase(), buffer.slots.iter().flatten().map(|v| v.0).sum::<u64>(), buffer.slots.iter().flatten().map(|v| v.1).sum::<u64>()), at: [left, 54.0], argb: 0xFF514533, shadow: false, scale: 0.8 }];
        let mut hits = Vec::new();
        for (i, charge) in buffer.slots.iter().enumerate() {
            let row = i / columns;
            let col = i % columns;
            let rect = [left + col as f32 * (cell_width + gap), top + row as f32 * (cell_height + gap), cell_width, cell_height];
            cmds.push(Cmd::Fill { rect, argb: if charge.is_some() { 0xFF665437 } else { 0xFFB9AA89 } });
            cmds.push(Cmd::Fill { rect: [rect[0] + 2.0, rect[1] + 2.0, cell_width - 4.0, cell_height - 4.0], argb: 0xFFE6D9B9 });
            let label = match charge { Some((eu, cap)) => format!("{eu}/{cap} EU"), None => Txt::key("screen.foundry_settlements.battery_buffer_empty").render(env.tr) };
            cmds.push(Cmd::Text { text: label, at: [rect[0] + 6.0, rect[1] + cell_height / 2.0 - 4.0], argb: 0xFF302418, shadow: false, scale: if n == 16 { 0.65 } else { 0.8 } });
            if (charge.is_some() && buffer.can_extract) || (charge.is_none() && buffer.can_insert) {
                hits.push(Hit { rect, target: Target::Send(Id::new(Act::BatterySlot, i as u16)), enabled: true, tip: None });
            }
        }
        return Frame { size: paper::SIZE, cmds, hits, list: None, scroll: 0, pan: None, cuts: Vec::new() };
    }
    if let Body::BuildPalette(p) = &view.body {
        return build_palette::compose_default(p, view.hidden_tabs, scroll, env);
    }
    if let Body::Work(w) = &view.body {
        return work::compose(view, w, scroll, column, env);
    }
    if let Body::Schedule(s) = &view.body {
        return schedule::compose(view, s, scroll, env);
    }
    if matches!(&view.body, Body::Research(_)) {
        let bounds = research_map_bounds(paper::SIZE);
        let viewport = research_map::Viewport { pan: [bounds[0] + 4.0, bounds[1] + 14.0], zoom: 1.0 };
        return draw_c::compose_research(view, scroll, viewport, paper::SIZE, Default::default(), env);
    }
    if matches!(&view.body, Body::Orders(_) | Body::Requests(_) | Body::Rooms(_)) {
        return draw_c::compose(view, scroll, env);
    }
    if let Body::Stock(p) = &view.body {
        return paper::compose_stock(view, p, scroll, StockFilter::default(), page, env);
    }
    // The hut window, the body sheet and the colony sheets are paper windows (`compose/paper.rs`).
    if let Body::Hut(p) | Body::Colonist(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Letter(p) | Body::Activity(p) | Body::Build(p) | Body::Person(p) = &view.body {
        return paper::compose(view, p, scroll, page, env);
    }
    compose_colony_core(view, scroll, page, env)
}

// Lane C's drawing (work orders, requests, rooms, research): a child, so it uses `C`'s helpers as they are.
#[path = "draw_c.rs"]
mod draw_c;
#[path = "research_strip.rs"]
mod research_strip;

fn compose_colony_core(view: &View, scroll: usize, page: Page, env: &Env) -> Frame {
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: view.extra_tabs.clone(), scroll: 0 };
    let mut geom = list_geom_on(view, page);
    // On a narrow page an action's name wraps, and its row grows with it.
    if let (Body::Permissions(p), Some(g), true) = (&view.body, &mut geom, page.narrow()) {
        let heights = p.actions.iter().map(|a| (c.wrap(&c.txt(&a.name), g.rect[2] - 17.0).len() as f32 * 10.0 + 3.0).max(g.row_h)).collect();
        *g = ListGeom::variable(g.rect, g.row_h, heights);
    }
    let requested = scroll;
    let mut scroll = geom.as_ref().map_or(0, |g| g.clamp(requested as i64));
    c.scroll = scroll as u16;
    let list = match &view.body {
        Body::Overview(o) => {
            let tab = super::sheet::tab_of(crate::core::screens::Screen::Camp);
            c.paper_page_on(page, Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &Txt::lit(o.name.clone()));
            let list = c.overview(o, scroll, page);
            if let Some((_, at)) = &list {
                scroll = *at;
            }
            c.paper_footer_on(page, false);
            list.and_then(|(geom, at)| c.scrollbar(geom, at))
        }
        Body::Citizens(rows) => {
            let tab = super::sheet::tab_of(crate::core::screens::Screen::Citizens);
            let title = Txt::Key { key: "ui.foundry_settlements.citizens_title".into(), args: vec![Txt::lit(rows.len().to_string())] };
            c.paper_page_on(page, Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &title);
            let info = c.citizens(rows, geom.unwrap_or_else(empty_geom), scroll, page);
            c.paper_footer_on(page, true);
            info
        }
        Body::Permissions(p) => {
            let tab = super::sheet::tab_of(crate::core::screens::Screen::Permissions(crate::core::permissions::Rank::Friend as u8));
            let shown = p.ranks.get(usize::from(p.rank)).map(|t| c.txt(t)).unwrap_or_default();
            let title = Txt::Key { key: "ui.foundry_settlements.perms_title".into(), args: vec![Txt::lit(shown)] };
            c.paper_page_on(page, Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &title);
            let info = c.permissions(view, p, geom.unwrap_or_else(empty_geom), scroll, page);
            c.paper_footer_on(page, true);
            info
        }
        Body::Prison(rows) => {
            c.paper_page_on(page, None, 0, 0, Act::SheetTab, &view.title);
            let info = c.prison(view, rows, geom.unwrap_or_else(empty_geom), scroll, page);
            c.paper_footer_on(page, true);
            info
        }
        Body::Arrest(rows) => {
            c.paper_page_on(page, None, 0, 0, Act::SheetTab, &view.title);
            let info = c.arrest(view, rows, geom.unwrap_or_else(empty_geom), scroll, page);
            c.paper_footer_on(page, true);
            info
        }
        // FACTIONS-EVO U1 (begin)
        Body::Factions(f) => {
            c.paper_page_on(page, None, 0, 0, Act::SheetTab, &Txt::key("ui.foundry_settlements.factions_title"));
            // This list is only sized as it is drawn, so the requested scroll is clamped there.
            let (info, shown) = c.factions(view, f, geom.unwrap_or_else(empty_geom), requested, page);
            scroll = shown;
            c.paper_footer_on(page, f.has_camp);
            info
        }
        // FACTIONS-EVO U1 (end)
        _ => None,
    };
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame { size: page.size, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

fn empty_geom() -> ListGeom {
    ListGeom::fixed([0.0; 4], 1.0, 0)
}

/// Whether `c` belongs to the character before it: combining marks, Arabic and Thai vowel signs, joiners, variation selectors.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}' | '\u{670}' | '\u{6D6}'..='\u{6ED}' | '\u{E31}' | '\u{E34}'..='\u{E3A}' | '\u{E47}'..='\u{E4E}' | '\u{200C}' | '\u{200D}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}')
}

/// A word in the pieces a line may break between: each character with the marks and joiners that follow it.
fn clusters(word: &str) -> Vec<&str> {
    let (mut out, mut start, mut before) = (Vec::new(), 0, '\0');
    for (i, c) in word.char_indices() {
        if i > start && !joins(c) && before != '\u{200D}' {
            out.push(&word[start..i]);
            start = i;
        }
        before = c;
    }
    out.push(&word[start..]);
    out
}

struct C<'a> {
    env: &'a Env<'a>,
    cmds: Vec<Cmd>,
    hits: Vec<Hit>,
    cuts: Vec<Cut>,
    extra_tabs: Vec<super::data_tabs::StripTab>,
    scroll: u16,
}

impl C<'_> {
    fn key(&self, key: &str) -> String {
        Txt::key(key).render(self.env.tr)
    }

    fn txt(&self, t: &Txt) -> String {
        t.render(self.env.tr)
    }

    fn w(&self, s: &str) -> f32 {
        (self.env.measure)(s)
    }

    fn hovered(&self, r: Rect) -> bool {
        inside(r, self.env.pointer)
    }

    fn sprite(&mut self, tex: &str, dst: Rect) {
        self.cmds.push(Cmd::Sprite { tex: tex.to_owned(), dst });
    }

    fn fill(&mut self, rect: Rect, argb: u32) {
        self.cmds.push(Cmd::Fill { rect, argb });
    }

    fn text(&mut self, s: &str, x: f32, y: f32, argb: u32, shadow: bool) {
        if !s.is_empty() {
            self.cmds.push(Cmd::Text { text: s.to_owned(), at: [x, y], argb, shadow, scale: 1.0 });
        }
    }

    fn record_cut(&mut self, full: &str, shown: &str, rect: Rect, table_cell: bool) {
        if shown != full {
            self.cuts.push(Cut { rect, shown: shown.to_owned(), full: full.to_owned(), table_cell });
        }
    }

    /// Text cut to `max_w`, left aligned.
    fn fit(&mut self, s: &str, x: f32, y: f32, max_w: f32, argb: u32) -> String {
        let cut = ellipsize(s, max_w, self.env.measure);
        self.record_cut(s, &cut, [x, y, max_w.max(0.0), 8.0], false);
        self.text(&cut, x, y, argb, false);
        cut
    }

    /// Fixed-width table cell text: may cut to `max_w` when covered by a hover tooltip.
    fn table_cell(&mut self, s: &str, x: f32, y: f32, max_w: f32, argb: u32) -> bool {
        let cut = ellipsize(s, max_w, self.env.measure);
        self.record_cut(s, &cut, [x, y, max_w.max(0.0), 8.0], true);
        self.text(&cut, x, y, argb, false);
        cut != s
    }

    /// Right-aligned fixed-width table cell text: may cut to `max_w` when covered by a hover tooltip.
    fn table_cell_right(&mut self, s: &str, right_x: f32, y: f32, max_w: f32, argb: u32) -> bool {
        let cut = ellipsize(s, max_w, self.env.measure);
        let tw = self.w(&cut);
        self.record_cut(s, &cut, [right_x - tw, y, tw.max(1.0), 8.0], true);
        self.text(&cut, right_x - tw, y, argb, false);
        cut != s
    }

    fn center(&mut self, s: &str, x: f32, w: f32, y: f32, argb: u32, shadow: bool) {
        let cut = ellipsize(s, w, self.env.measure);
        self.record_cut(s, &cut, [x, y, w.max(0.0), 8.0], false);
        let tw = self.w(&cut);
        self.text(&cut, x + (w - tw) / 2.0, y, argb, shadow);
    }

    /// A line cut to `w` on the full page, wrapped on a narrow one; the height the wrapping added.
    fn fit_or_wrap(&mut self, page: Page, s: &str, x: f32, y: f32, w: f32, argb: u32) -> f32 {
        if !page.narrow() {
            self.fit(s, x, y, w, argb);
            return 0.0;
        }
        let lines = self.wrap(s, w);
        for (i, line) in lines.iter().enumerate() {
            self.text(line, x, y + 10.0 * i as f32, argb, false);
        }
        10.0 * lines.len().saturating_sub(1) as f32
    }

    fn right(&mut self, s: &str, right_x: f32, y: f32, argb: u32) {
        let tw = self.w(s);
        self.text(s, right_x - tw, y, argb, false);
    }

    fn hit(&mut self, rect: Rect, target: Target, enabled: bool, tip: Option<String>) {
        self.hits.push(Hit { rect, target, enabled, tip });
    }

    /// A rectangle that only shows `tip` under the pointer (pushed before the buttons on top of it).
    fn info(&mut self, rect: Rect, tip: String) {
        self.hit(rect, Target::Info, true, Some(tip));
    }

    fn id(&self, act: Act, row: u16) -> Id {
        Id::new(act, row).with_scroll(self.scroll)
    }

    /// A labelled button. `marked` draws the chosen one with a gold frame.
    fn button(&mut self, rect: Rect, label: &str, enabled: bool, target: Target, tip: Option<String>, marked: bool) {
        let refused = (!enabled).then(|| self.key("ui.foundry_settlements.no_rights"));
        self.button_unless(rect, label, refused, target, tip, marked);
    }

    /// A button that is disabled when `refused` holds the reason, which then replaces `tip`.
    fn button_unless(&mut self, rect: Rect, label: &str, refused: Option<String>, target: Target, tip: Option<String>, marked: bool) {
        let enabled = refused.is_none();
        let (tex, _) = button_texture(rect[2], enabled);
        self.sprite(tex, rect);
        let pressed = matches!(target, Target::Send(id) if enabled && self.env.pressed == Some(id.encode()));
        if enabled && !pressed && self.hovered(rect) {
            self.fill(rect, 0x30FFFFFF);
        }
        if pressed {
            self.fill(rect, 0x30000000);
        }
        if marked {
            self.frame(rect, 0xFFB8860B);
        }
        let colour = if enabled { INK } else { OFF_LABEL };
        let inner_w = rect[2] - 4.0;
        let press_dy = if pressed { 0.0 } else { -1.0 };
        if rect[3] >= 22.0 && self.w(label) > inner_w {
            let lines = self.wrap(label, inner_w);
            let step = 9.0;
            let total_h = (lines.len().saturating_sub(1) as f32) * step + 8.0;
            let top = rect[1] + ((rect[3] - total_h) / 2.0).floor() + press_dy;
            for (i, line) in lines.iter().enumerate() {
                self.center(line, rect[0] + 2.0, inner_w, top + i as f32 * step, colour, false);
            }
        } else {
            self.center(label, rect[0] + 2.0, inner_w, rect[1] + (rect[3] - 8.0) / 2.0 + press_dy, colour, false);
        }
        self.hit(rect, target, enabled, refused.or(tip));
    }

    /// A one pixel outline.
    fn frame(&mut self, [x, y, w, h]: Rect, argb: u32) {
        for r in [[x, y, w, 1.0], [x, y + h - 1.0, w, 1.0], [x, y, 1.0, h], [x + w - 1.0, y, 1.0, h]] {
            self.fill(r, argb);
        }
    }

    fn face(&mut self, mood: i32, x: f32, y: f32, size: f32) {
        let tex = match mood {
            i32::MIN..=-40 => "unhappy_icon",
            -39..=-10 => "unsatisfied_icon",
            -9..=19 => "satisfied_icon",
            _ => "happy_icon",
        };
        self.sprite(tex, [x, y, size, size]);
    }

    fn mood_word(&self, mood: i32) -> String {
        self.txt(&Txt::from(people::mood_line(mood)))
    }

    /// A horizontal meter: a dark frame, a paper well and the filled part.
    fn bar(&mut self, rect: Rect, frac: f32, colour: u32) {
        let [x, y, w, h] = rect;
        self.fill(rect, 0xFF3B2F1A);
        self.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xFFE9DDBE);
        let fw = ((w - 2.0) * frac.clamp(0.0, 1.0)).round();
        if fw > 0.0 {
            self.fill([x + 1.0, y + 1.0, fw, h - 2.0], colour);
        }
    }

    /// The scrollbar beside a list: an arrow above and below and a track with its thumb. Nothing
    /// when every row fits.
    fn scrollbar(&mut self, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let [lx, ly, lw, lh] = geom.rect;
        let ax = lx + lw + 4.0;
        let track = [ax + (ARROW[0] - TRACK_W) / 2.0, ly + ARROW[1] + 2.0, TRACK_W, lh - 2.0 * ARROW[1] - 4.0];
        if geom.max_scroll() == 0 {
            return None;
        }
        let up = [ax, ly, ARROW[0], ARROW[1]];
        let down = [ax, ly + lh - ARROW[1], ARROW[0], ARROW[1]];
        for (rect, dir) in [(up, -1i64), (down, 1)] {
            let live = if dir < 0 { scroll > 0 } else { scroll < geom.max_scroll() };
            let (tex, _) = button_texture(ARROW[0], live);
            self.sprite(tex, rect);
            if live && self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            // A triangle of three bars.
            let cx = rect[0] + rect[2] / 2.0;
            let cy = rect[1] + rect[3] / 2.0;
            let colour = if live { INK } else { OFF };
            for k in 0..3 {
                let half = if dir < 0 { k } else { 2 - k } as f32;
                self.fill([cx - half - 0.5, cy - 2.0 + k as f32 * 2.0 - 1.0, 2.0 * half + 1.0, 2.0], colour);
            }
            self.hit(rect, Target::Scroll(dir), live, None);
        }
        self.fill(track, 0x40000000);
        let thumb = geom.thumb(track, scroll);
        self.fill(thumb, 0xFF6E1B1B);
        self.hit(track, Target::Track, true, None);
        Some(ListInfo { geom, track })
    }

    // ------------------------------------------------------------------ town hall

    /// An overview line's caption, and where its value goes: beside it, or below it on a narrow column.
    fn caption(&mut self, page: Page, key: &str, value_w: f32, col_w: f32, y: f32) -> f32 {
        let s = self.key(key);
        self.text(&s, LEFT, y, MUTED, false);
        if page.narrow() && self.w(&s) + 4.0 + value_w > col_w { y + 10.0 } else { y }
    }

    /// Draws the page; with section rows, returns the scrolled list holding them and the events.
    fn overview(&mut self, o: &Overview, scroll: usize, page: Page) -> Option<(ListGeom, usize)> {
        let lx = LEFT;
        let col_w = column(page, 178.0);
        let right = lx + col_w;
        let mut y = 38.0;
        let count = self.txt(&Txt::ratio(o.colonists, o.cap));
        y = self.caption(page, "ui.foundry_settlements.overview_colonists", self.w(&count), col_w, y);
        self.right(&count, right, y, INK);
        y += 16.0;
        let word = self.mood_word(o.mood);
        let ww = self.w(&word);
        y = self.caption(page, "ui.foundry_settlements.overview_happiness", ww + 14.0, col_w, y);
        self.face(o.mood, right - ww - 14.0, y - 2.0, 11.0);
        self.right(&word, right, y, INK);
        y += 16.0;
        let food_top = y;
        let short = o.food < 30 || o.food_days == Some(0);
        let (key, args) = match o.food_days {
            None => ("food_value_none", vec![]),
            Some(0) => ("food_value_short", vec![]),
            Some(1) => ("food_value_day", vec![]),
            Some(d) => ("food_value", vec![Txt::lit(d.to_string())]),
        };
        let args = std::iter::once(Txt::lit(o.food.to_string())).chain(args).collect();
        let value = self.txt(&Txt::Key { key: format!("ui.foundry_settlements.{key}"), args });
        y = self.caption(page, "ui.foundry_settlements.overview_food", self.w(&value), col_w, y);
        self.right(&value, right, y, if short { BAD } else { INK });
        self.bar([lx, y + 9.0, col_w, 5.0], f32::from(o.food) / 100.0, if short { BAD } else { GOOD });
        let line = |key: &str, args: &[String]| Txt::Key { key: format!("ui.foundry_settlements.{key}"), args: args.iter().map(Txt::lit).collect() };
        let tip = [
            line("food_tip_stock", &[o.meals.to_string(), o.meal_target.to_string()]),
            match o.food_days {
                None => line("food_tip_nobody", &[]),
                Some(0) => line("food_tip_short", &[]),
                Some(1) => line("food_tip_day", &[]),
                Some(d) => line("food_tip_days", &[d.to_string()]),
            },
            line("food_tip_fed", &[o.fed.to_string()]),
        ];
        let tip = tip.iter().map(|t| self.txt(t)).collect::<Vec<_>>().join("\n");
        self.info([lx, food_top - 1.0, col_w, y - food_top + 16.0], tip);
        y += 20.0;
        let beds = self.txt(&Txt::ratio(o.beds, o.colonists));
        y = self.caption(page, "ui.foundry_settlements.overview_beds", self.w(&beds), col_w, y);
        self.right(&beds, right, y, if o.beds < o.colonists { BAD } else { INK });
        y += 16.0;
        let running = Txt::Key { key: "ui.foundry_settlements.overview_running".into(), args: vec![Txt::lit(o.researching.to_string())] }.render(self.env.tr);
        y = self.caption(page, "ui.foundry_settlements.overview_research", self.w(&running), col_w, y);
        self.right(&running, right, y, INK);
        y += 14.0;
        let caption = self.key("ui.foundry_settlements.overview_current");
        self.text(&caption, lx, y, MUTED, false);
        let cw = self.w(&caption) + 6.0;
        match &o.studying {
            Some((id, pct)) => {
                let topic = self.txt(&super::research::title(id));
                let done = format!(" {pct}%");
                let dw = self.w(&done);
                self.right(&done, right, y, INK);
                self.table_cell_right(&topic, right - dw, y, (col_w - cw - dw).max(0.0), INK);
                self.bar([lx, y + 11.0, col_w, 9.0], f32::from(*pct) / 100.0, 0xFF3A6EA5);
                let tip = Txt::Key { key: "ui.foundry_settlements.research_tip".into(), args: vec![Txt::lit(topic), Txt::lit(pct.to_string())] };
                let tip = self.txt(&tip);
                self.info([lx, y - 1.0, col_w, 21.0], tip);
            }
            None => {
                let s = self.key("ui.foundry_settlements.overview_no_topic");
                self.right(&s, right, y, OFF);
            }
        }
        let mut ay = y + 26.0;
        let season = self.txt(&o.season);
        for line in self.wrap(&season, col_w) {
            self.text(&line, lx, ay, MUTED, false);
            ay += 10.0;
        }
        ay += 2.0;
        if o.spoiled > 0 {
            let spoiled = Txt::Key { key: "screen.foundry_settlements.spoiled".into(), args: vec![Txt::lit(o.spoiled.to_string())] };
            let s = self.txt(&spoiled);
            for line in self.wrap(&s, col_w) {
                self.text(&line, lx, ay, BAD, false);
                ay += 10.0;
            }
            ay += 2.0;
        }
        if o.abandoned > 0 {
            let key = if o.abandoned >= 2 {
                "ui.foundry_settlements.overview_fully_abandoned"
            } else {
                "ui.foundry_settlements.overview_abandoned"
            };
            let s = self.key(key);
            for line in self.wrap(&s, col_w) {
                self.text(&line, lx, ay, BAD, false);
                ay += 10.0;
            }
            ay += 2.0;
        }
        if o.away_hours > 0 {
            let away = Txt::Key {
                key: "ui.foundry_settlements.overview_away_hours".into(),
                args: vec![Txt::lit(o.away_hours.to_string())],
            };
            let s = self.txt(&away);
            for line in self.wrap(&s, col_w) {
                self.text(&line, lx, ay, MUTED, false);
                ay += 10.0;
            }
        }
        // Wrapped notes push the defence line down.
        let dy = ay.max(194.0);
        let def_lbl = self.key("ui.foundry_settlements.overview_defence");
        self.text(&def_lbl, lx, dy, MUTED, false);
        let defence = Txt::Key { key: "ui.foundry_settlements.defence_value".into(), args: vec![Txt::lit(o.guards.to_string()), Txt::lit(o.threats.to_string())] };
        let defence = self.txt(&defence);
        let def_col = if o.threats > 0 { BAD } else { INK };
        let avail_def = col_w - self.w(&def_lbl) - 6.0;
        if self.w(&defence) <= avail_def {
            self.right(&defence, right, dy, def_col);
        } else {
            self.right(&defence, right, dy + 10.0, def_col);
        }
        self.fill([right + 8.0, 36.0, 1.0, 170.0], 0x30000000);
        let rx = right + 16.0;
        let rw = page.inner_w() - col_w - 16.0;
        let title = self.key("ui.foundry_settlements.actions_title");
        self.text(&title, rx, 36.0, TITLE, false);
        let buttons = [
            ("ui.foundry_settlements.link_orders", Link::Orders),
            ("ui.foundry_settlements.link_research", Link::Research),
            ("ui.foundry_settlements.link_requests", Link::Requests),
            ("ui.foundry_settlements.link_prison", Link::Prison),
            ("ui.foundry_settlements.link_factions", Link::Factions),
        ];
        for (i, (key, link)) in buttons.into_iter().enumerate() {
            let label = self.key(key);
            let target = Target::Send(self.id(Act::Link, link.row()));
            self.button([rx, 48.0 + i as f32 * 19.0, rw, BUTTON_H], &label, true, target, None, false);
        }
        if !o.rows.is_empty() {
            return Some(self.overview_list_rows(o, scroll, page));
        }
        let caption = self.key("ui.foundry_settlements.events_title");
        let ey = 148.0;
        self.text(&caption, rx, ey, MUTED, false);
        if o.events.is_empty() {
            let s = self.key("ui.foundry_settlements.events_none");
            for (i, line) in self.wrap(&s, rw).into_iter().enumerate() {
                self.text(&line, rx, ey + 11.0 + 9.5 * i as f32, OFF, false);
            }
        }
        let mut cur_y = ey + 11.0;
        for e in o.events.iter().take(3) {
            let s = self.txt(e);
            let lines = self.wrap(&s, rw);
            if cur_y + (lines.len().max(1) as f32) * 9.5 > page.footer_y() - 3.0 {
                break;
            }
            for line in lines {
                self.text(&line, rx, cur_y, INK, false);
                cur_y += 9.5;
            }
        }
        None
    }

    /// The section rows, then the recent events, scrolled together.
    fn overview_list_rows(&mut self, o: &Overview, scroll: usize, page: Page) -> (ListGeom, usize) {
        let mut rows = o.rows.clone();
        rows.push(Row::Header(Txt::key("ui.foundry_settlements.events_title")));
        if o.events.is_empty() {
            rows.push(Row::text(Txt::key("ui.foundry_settlements.events_none"), Tone::Off));
        }
        rows.extend(o.events.iter().take(3).map(|e| Row::text(e.clone(), Tone::Ink)));
        let rect = overview_list(page);
        let heights = rows.iter().map(|row| self.paper_row_height(row, rect[2], OVERVIEW_ROW_H)).collect();
        let geom = ListGeom::variable(rect, OVERVIEW_ROW_H, heights);
        let scroll = geom.clamp(scroll as i64);
        self.scroll = scroll as u16;
        for i in geom.window(scroll) {
            if let Some(r) = geom.row_rect(i, scroll) {
                self.list_row(&rows[i], (Act::SheetRow, i), r, geom.row_height(i));
            }
        }
        (geom, scroll)
    }

    fn citizens(&mut self, rows: &[CitizenRow], geom: ListGeom, scroll: usize, page: Page) -> Option<ListInfo> {
        let lx = LEFT;
        let col_w = citizen_column(page);
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let c = &rows[row];
            let button = [r[0], r[1], r[2], BUTTON_H];
            let target = Target::Send(self.id(Act::OpenCitizen, row as u16));
            let job_full = self.txt(&c.job);
            let name = self.txt(&c.name);
            self.button(button, "", true, target, Some(format!("{name} - {job_full}")), false);
            self.face(c.mood, button[0] + 4.0, button[1] + 3.0, 11.0);
            let job = self.txt(&c.job);
            let jw = self.w(&job).min(48.0);
            let name_w = r[2] - 18.0 - jw - 6.0;
            self.table_cell(&name, button[0] + 18.0, button[1] + 5.0, name_w, INK);
            self.table_cell_right(&job, button[0] + r[2] - 4.0, button[1] + 5.0, 48.0, MUTED);
        }
        let hover = geom.row_at(self.env.pointer, scroll).and_then(|i| rows.get(i));
        let info = self.scrollbar(geom, scroll);
        let mut y = 42.0;
        match hover {
            Some(c) => {
                let name = self.txt(&c.name);
                y += self.fit_or_wrap(page, &name, lx, y, col_w, TITLE) + 16.0;
                let job = Txt::Key { key: "ui.foundry_settlements.detail_job".into(), args: vec![c.job.clone()] };
                let s = self.txt(&job);
                y += self.fit_or_wrap(page, &s, lx, y, col_w, INK) + 14.0;
                self.face(c.mood, lx, y - 2.0, 11.0);
                let mood = self.mood_word(c.mood);
                y += self.fit_or_wrap(page, &mood, lx + 15.0, y, col_w - 15.0, INK) + 14.0;
                if let Some((h, m)) = c.health {
                    let s = Txt::Key { key: "ui.foundry_settlements.detail_health".into(), args: vec![Txt::lit(h.to_string()), Txt::lit(m.to_string())] };
                    let s = self.txt(&s);
                    y += self.fit_or_wrap(page, &s, lx, y, col_w, INK);
                    self.bar([lx, y + 11.0, col_w, 7.0], f32::from(h) / f32::from(m.max(1)), if h * 3 < m { BAD } else { GOOD });
                    y += 24.0;
                }
                let s = Txt::Key { key: "ui.foundry_settlements.detail_food".into(), args: vec![Txt::lit(c.food.to_string())] };
                let s = self.txt(&s);
                y += self.fit_or_wrap(page, &s, lx, y, col_w, INK);
                self.bar([lx, y + 11.0, col_w, 7.0], f32::from(c.food) / 100.0, if c.food < 30 { BAD } else { GOOD });
            }
            None => {
                let key = if rows.is_empty() { "ui.foundry_settlements.citizens_empty" } else { "ui.foundry_settlements.citizens_hint" };
                let s = self.key(key);
                for (i, line) in self.wrap(&s, col_w).into_iter().enumerate() {
                    self.text(&line, lx, y + 12.0 * i as f32, MUTED, false);
                }
            }
        }
        info
    }

    /// A tooltip's lines, long ones wrapped: the game draws each as it is, past the screen's edge.
    fn tip_lines(&self, tip: &str) -> Vec<String> {
        tip.split('\n').flat_map(|line| if self.w(line) <= TIP_W { vec![line.to_owned()] } else { self.wrap(line, TIP_W) }).collect()
    }

    /// `s` broken into lines no wider than `w`: between words, and inside a word too long for a line.
    fn wrap(&self, s: &str, w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in s.split_whitespace() {
            let cand = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if self.w(&cand) <= w {
                line = cand;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for cluster in clusters(word) {
                line.push_str(cluster);
                if self.w(&line) > w && line.len() > cluster.len() {
                    line.truncate(line.len() - cluster.len());
                    lines.push(std::mem::replace(&mut line, cluster.to_owned()));
                }
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// `text` wrapped into at most `height` of lines, the last one cut and the whole shown on hover; returns the height used.
    fn capped(&mut self, text: &str, x: f32, y: f32, w: f32, height: f32, argb: u32) -> f32 {
        let lines = self.wrap(text, w);
        let fits = ((height / 9.5).floor().max(1.0) as usize).min(lines.len());
        for (i, line) in lines.iter().take(fits).enumerate() {
            let y = y + 9.5 * i as f32;
            if i + 1 == fits && fits < lines.len() {
                self.table_cell(&lines[i..].join(" "), x, y, w, argb);
            } else {
                self.text(line, x, y, argb, false);
            }
        }
        let used = 9.5 * fits as f32;
        if fits < lines.len() {
            self.info([x, y, w, used], text.to_owned());
        }
        used
    }

    fn permissions(&mut self, view: &View, p: &Permissions, geom: ListGeom, scroll: usize, page: Page) -> Option<ListInfo> {
        let lx = LEFT;
        let left_w = column(page, 140.0);
        let can = view.edit_perms;
        let rank_w = ((left_w - 2.0) / 2.0).floor();
        for (i, rank) in p.ranks.iter().enumerate() {
            let label = self.txt(rank);
            let target = Target::Send(self.id(Act::PermRank, i as u16));
            // Two to a line, so the players below keep their place on the page.
            let (x, y) = (lx + (i % 2) as f32 * (rank_w + 2.0), 38.0 + (i / 2) as f32 * 17.0);
            self.button([x, y, rank_w, BUTTON_H], &label, true, target, None, usize::from(p.rank) == i);
        }
        let caption = self.key("ui.foundry_settlements.perms_players");
        let py = 38.0 + p.ranks.len().div_ceil(2) as f32 * 17.0 + 4.0;
        self.text(&caption, lx, py, MUTED, false);
        for (i, (who, rank)) in p.players.iter().take(4).enumerate() {
            let rank = self.txt(rank);
            let who_w = (left_w - 4.0 - self.w(&format!(": {rank}"))).min(64.0);
            let label = format!("{}: {rank}", ellipsize(who, who_w, self.env.measure));
            let target = Target::Send(self.id(Act::PermPlayer, i as u16));
            self.button([lx, py + 11.0 + i as f32 * 16.0, left_w, BUTTON_H], &label, can, target, None, false);
        }
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let a = &p.actions[row];
            let hover = can && self.hovered([r[0], r[1], r[2], r[3]]);
            if hover {
                self.fill([r[0], r[1], r[2], r[3] - 1.0], 0x30FFFFFF);
            }
            self.sprite(if a.on { "green_icon" } else { "red_icon" }, [r[0] + 2.0, r[1] + 2.0, 9.0, 9.0]);
            let colour = if !a.enforced { OFF } else { INK };
            let name = self.txt(&a.name);
            self.fit_or_wrap(page, &name, r[0] + 15.0, r[1] + 3.0, r[2] - 17.0, colour);
            let tip = (!a.enforced).then(|| self.key("screen.foundry_settlements.perm_not_enforced"));
            let target = Target::Send(self.id(Act::PermToggle, row as u16));
            let tip = if can { tip } else { Some(self.key("ui.foundry_settlements.no_rights")) };
            self.hit([r[0], r[1], r[2], r[3] - 1.0], target, can, tip);
        }
        self.scrollbar(geom, scroll)
    }

    // ------------------------------------------------------------------ prison and arrest

    fn prison(&mut self, view: &View, rows: &[PrisonerRow], geom: ListGeom, scroll: usize, page: Page) -> Option<ListInfo> {
        let narrow = page.narrow();
        let manage = view.manage;
        let tip_of = |c: &C, key: &str| Some(c.key(key));
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let p = &rows[row];
            let [x, y, w, h] = r;
            self.fill([x, y + h - 1.0, w, 1.0], 0x40000000);
            self.info([x, y + 1.0, w - 4.0, 11.0], format!("{} - {}", p.name, p.faction));
            // Line 1: name, faction, guilt.
            let guilt_key = if p.guilty { "screen.foundry_settlements.prisoner_guilty" } else { "screen.foundry_settlements.prisoner_innocent" };
            let guilt = self.key(guilt_key);
            let gw = self.w(&guilt);
            let name_w = if narrow { (w * 0.4).floor() } else { 120.0 };
            self.table_cell(&p.name, x, y + 2.0, name_w, TITLE);
            self.table_cell(&p.faction, x + name_w + 6.0, y + 2.0, w - name_w - 6.0 - gw - 6.0, MUTED);
            self.right(&guilt, x + w, y + 2.0, if p.guilty { BAD } else { GOOD });
            // Line 2: resistance bar, mood, food.
            let res = f32::from(p.resistance) / 10.0;
            let bar_w = if narrow { 64.0 } else { 96.0 };
            self.bar([x, y + 15.0, bar_w, 9.0], f32::from(p.resistance) / f32::from(p.resistance_max.max(1)), 0xFF9B1C1C);
            self.text(&format!("{res:.1}"), x + bar_w + 4.0, y + 16.0, INK, false);
            self.face(p.mood, x + bar_w + 30.0, y + 14.0, 11.0);
            let fed = Txt::Key { key: "ui.foundry_settlements.prisoner_fed".into(), args: vec![Txt::lit(format!("{}%", p.fed))] };
            let fed = self.txt(&fed);
            let mood = self.mood_word(p.mood);
            let mood_w = if narrow { w - bar_w - 48.0 - self.w(&fed) } else { 70.0 };
            self.fit(&mood, x + bar_w + 44.0, y + 16.0, mood_w, INK);
            self.right(&fed, x + w, y + 16.0, INK);
            // Line 3: the four orders and the body page.
            let orders = [
                ("ui.foundry_settlements.order_recruit", "screen.foundry_settlements.order_recruit_lore"),
                ("ui.foundry_settlements.order_persuade", "screen.foundry_settlements.order_reduce_lore"),
                ("ui.foundry_settlements.order_release", "screen.foundry_settlements.order_release_lore"),
                ("ui.foundry_settlements.order_execute", "screen.foundry_settlements.order_execute_lore"),
            ];
            // A narrow row takes the orders and the body page three to a line.
            let order_w = if narrow { ((w - 4.0) / 3.0).floor() } else { 64.0 };
            let slot = |k: usize| if narrow { [x + (k % 3) as f32 * (order_w + 2.0), y + 28.0 + (k / 3) as f32 * 18.0] } else { [x + if k < 4 { k as f32 * 66.0 } else { 266.0 }, y + 28.0] };
            for (k, (label, tip)) in orders.into_iter().enumerate() {
                let label = self.key(label);
                let target = Target::Send(self.id(Act::PrisonerOrder, (row * Order::ALL.len() + k) as u16));
                let tip = tip_of(self, tip);
                let [bx, by] = slot(k);
                self.button([bx, by, order_w, BUTTON_H - 1.0], &label, manage, target, tip, usize::from(p.order) == k);
            }
            let label = self.key("ui.foundry_settlements.ops_short");
            let target = Target::Send(self.id(Act::PrisonerOps, row as u16));
            let tip = tip_of(self, "screen.foundry_settlements.operations_prisoner_lore");
            let [bx, by] = slot(4);
            self.button([bx, by, order_w, BUTTON_H - 1.0], &label, manage, target, tip, false);
        }
        if rows.is_empty() {
            self.empty_list(geom.rect[2], "screen.foundry_settlements.no_prisoners", "screen.foundry_settlements.no_prisoners_lore");
        }
        let arrest = self.key("screen.foundry_settlements.arrest_button");
        let target = Target::Send(self.id(Act::OpenArrest, 0));
        // A narrow footer has no room between Back and Close.
        let arrest_y = if narrow { page.footer_y() - 19.0 } else { page.footer_y() };
        self.button([paper::PX + (page.page_w() - 129.0) / 2.0, arrest_y, 129.0, BUTTON_H], &arrest, true, target, None, false);
        self.scrollbar(geom, scroll)
    }

    /// The two lines an empty Prison or Arrest list shows.
    fn empty_list(&mut self, w: f32, title: &str, lore: &str) {
        let mut y = 90.0;
        for (key, argb) in [(title, INK), (lore, MUTED)] {
            let s = self.key(key);
            for line in self.wrap(&s, w) {
                self.center(&line, LEFT, w, y, argb, false);
                y += 10.0;
            }
            y += 4.0;
        }
    }

    fn arrest(&mut self, view: &View, rows: &[GuestRow], geom: ListGeom, scroll: usize, page: Page) -> Option<ListInfo> {
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let g = &rows[row];
            let [x, y, w, _] = r;
            self.fill([x, y + 21.0, w, 1.0], 0x30000000);
            if page.narrow() {
                self.table_cell(&g.name, x, y + 2.0, w - 76.0, TITLE);
                self.info([x, y, w - 76.0, 20.0], g.name.clone());
            } else {
                self.fit(&g.name, x, y + 2.0, w - 76.0, TITLE);
            }
            let key = if g.caravan { "screen.foundry_settlements.arrest_caravan" } else { "screen.foundry_settlements.arrest_visitor" };
            let s = self.key(key);
            self.fit(&s, x, y + 12.0, w - 76.0, MUTED);
            let label = self.key("ui.foundry_settlements.arrest_short");
            let target = Target::Send(self.id(Act::ArrestGuest, row as u16));
            let tip = Some(self.key("screen.foundry_settlements.arrest_guest_lore"));
            self.button([x + w - 64.0, y + 2.0, 64.0, BUTTON_H], &label, manage, target, tip, false);
        }
        if rows.is_empty() {
            self.empty_list(geom.rect[2], "screen.foundry_settlements.no_guests", "screen.foundry_settlements.no_guests_lore");
        }
        self.scrollbar(geom, scroll)
    }

    // FACTIONS-EVO U1 (begin)
    fn factions(&mut self, view: &View, f: &super::factions::FactionsView, geom: ListGeom, requested: usize, page: Page) -> (Option<ListInfo>, usize) {
        let status_colour = |s: u8| match s {
            0 => BAD,
            2 => GOOD,
            _ => MUTED,
        };
        let lx = LEFT;
        let col_w = column(page, 152.0);
        let lright = lx + col_w;
        let evo_str = format!("{:.2}", f32::from(f.evo_permille) / 1000.0);
        let evo_line = self.txt(&Txt::Key {
            key: "ui.foundry_settlements.evo_header".into(),
            args: vec![Txt::lit(evo_str), f.evo_tier_name.clone()],
        });
        let two_lines = page.narrow() && self.w(&evo_line) > col_w;
        let (bar_y, parts_y) = if two_lines {
            for (i, line) in self.wrap(&evo_line, col_w).iter().take(2).enumerate() {
                self.text(line, lx, 30.0 + 9.0 * i as f32, INK, false);
            }
            (49.0, 58.0)
        } else {
            self.fit(&evo_line, lx, 34.0, col_w, INK);
            (45.0, 55.0)
        };
        self.bar([lx, bar_y, col_w, 7.0], f32::from(f.evo_permille) / 1000.0, 0xFF3A6EA5);
        for t in [0.2f32, 0.4, 0.6, 0.8, 0.9] {
            let tx = lx + 1.0 + ((col_w - 2.0) * t).round();
            self.fill([tx, bar_y + 1.0, 1.0, 5.0], 0x901B1409);
        }
        let evo_tip = self.txt(&f.evo_tip);
        self.info([lx, bar_y - 12.0, col_w, 20.0], evo_tip);
        let parts = [
            ("ui.foundry_settlements.evo_time", f.evo_breakdown[0]),
            ("ui.foundry_settlements.evo_colony", f.evo_breakdown[1]),
            ("ui.foundry_settlements.evo_industry", f.evo_breakdown[2]),
            ("ui.foundry_settlements.evo_fighting", f.evo_breakdown[3]),
        ];
        for (i, (k, v)) in parts.into_iter().enumerate() {
            let y = parts_y + 9.0 * i as f32;
            let lbl = self.key(k);
            self.text(&lbl, lx, y, MUTED, false);
            self.right(&format!("{:.2}", f32::from(v) / 1000.0), lright, y, INK);
        }
        self.fill([lx, 94.0, col_w, 1.0], 0x40000000);
        // A narrow page has the gift button under this list, so its rows sit closer.
        let pitch = if page.narrow() { 8.0 } else { 10.0 };
        for (i, row) in f.factions.iter().take(crate::core::factions::FactionKind::ALL.len()).enumerate() {
            let y = 98.0 + pitch * i as f32;
            let rect = [lx, y, col_w, pitch.min(9.0)];
            let sel = usize::from(f.selected) == i;
            if sel {
                self.fill(rect, 0x50B8860B);
            } else if self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            let gw = f.has_camp.then(|| self.txt(&Txt::signed(&format!("{:+}", row.goodwill))));
            let max_w = gw.as_ref().map_or(col_w - 4.0, |gw| col_w - (self.w(gw) + 8.0).max(32.0));
            let cut = self.table_cell(&row.name, lx + 2.0, y + 1.0, max_w, if sel { TITLE } else { INK });
            if let Some(gw) = gw {
                self.right(&gw, lright - 2.0, y + 1.0, status_colour(row.status));
            }
            let tip = if row.locked {
                let locked = self.key("ui.foundry_settlements.faction_locked_tip");
                Some(if cut { format!("{}\n{locked}", row.name) } else { locked })
            } else {
                cut.then(|| row.name.clone())
            };
            self.hit(rect, Target::Send(Id::new(Act::FactionSelect, i as u16)), true, tip);
        }
        let rx = lright + 14.0;
        let r_w = if page.narrow() { page.inner_w() - col_w - 14.0 } else { 160.0 };
        let rright = rx + r_w;
        let mut geom = geom;
        if let Some(d) = &f.detail {
            self.cmds.push(Cmd::Item { item: d.banner.clone(), at: [rx, 34.0], size: 16.0 });
            let mut ry = 36.0;
            for line in self.wrap(&d.name, r_w - 20.0) {
                self.text(&line, rx + 20.0, ry, TITLE, false);
                ry += 9.5;
            }
            ry = ry.max(53.0);
            let leader = format!("{} {}", self.txt(&d.leader_title), d.leader);
            for line in self.wrap(&leader, r_w) {
                self.text(&line, rx, ry, INK, false);
                ry += 9.5;
            }
            let type_tech = self.txt(&Txt::Key {
                key: "ui.foundry_settlements.faction_type_tech".into(),
                args: vec![d.faction_type.clone(), d.tech_tier.clone()],
            });
            for line in self.wrap(&type_tech, r_w) {
                self.text(&line, rx, ry, MUTED, false);
                ry += 9.5;
            }
            ry += 1.5;
            if f.has_camp {
                self.bar([rx, ry, r_w, 9.0], (f32::from(d.goodwill) + 100.0) / 200.0, status_colour(d.status));
                for m in [0.125f32, 0.5, 0.875] {
                    let mx = rx + 1.0 + ((r_w - 2.0) * m).round();
                    self.fill([mx, ry + 1.0, 1.0, 7.0], 0x901B1409);
                }
                if d.locked {
                    let tip = self.key("ui.foundry_settlements.faction_locked_tip");
                    self.info([rx, ry - 1.0, r_w, 11.0], tip);
                }
                ry += 11.0;
            } else {
                let note = self.key("ui.foundry_settlements.factions_no_camp");
                for line in self.wrap(&note, r_w) {
                    self.text(&line, rx, ry + 1.0, MUTED, false);
                    ry += 9.5;
                }
            }
            let pane_keys = [
                "ui.foundry_settlements.faction_pane_recent",
                "ui.foundry_settlements.faction_pane_relations",
                "ui.foundry_settlements.faction_pane_colonies",
            ];
            let labels: Vec<String> = pane_keys.iter().map(|k| self.key(k)).collect();
            let gap = 2.0;
            let avail = r_w - gap * (labels.len().saturating_sub(1) as f32);
            let needs: Vec<f32> = labels.iter().map(|l| (self.w(l) + 6.0).ceil()).collect();
            let sum_need: f32 = needs.iter().sum();
            let extra = ((avail - sum_need).max(0.0) / labels.len() as f32).floor();
            // A narrow column puts the panes on as many lines as their names need.
            let wrapped = page.narrow() && sum_need > avail;
            let (mut px, mut row, mut slots) = (0.0, 0.0, Vec::new());
            for need in needs {
                let bw = if wrapped { need } else if sum_need <= avail { need + extra } else { (avail * need / sum_need).floor() };
                if wrapped && px > 0.0 && px + bw > r_w {
                    px = 0.0;
                    row += 17.0;
                }
                slots.push((px, row, bw));
                px += bw + gap;
            }
            let empty_key = match f.pane {
                0 if !f.has_camp => Some("ui.foundry_settlements.factions_no_camp"),
                0 if d.recent.is_empty() => Some("ui.foundry_settlements.factions_no_recent"),
                2 if d.colonies.is_empty() => Some("ui.foundry_settlements.factions_no_colonies"),
                _ => None,
            };
            let empty = empty_key.map_or_else(Vec::new, |k| self.wrap(&self.key(k), geom.rect[2]));
            let bottom = page.footer_y() - 2.0;
            // A list that scrolls is at least as tall as its two arrows and a thumb.
            let least = if empty.is_empty() { (f.pane_rows().max(1) as f32 * geom.row_h).min(2.0 * ARROW[1] + 12.0) } else { 4.0 + 9.5 * empty.len() as f32 };
            // The beliefs give way, with the whole of them on hover, so the panes and their content stay above the footer.
            let limit = bottom - least - 20.0 - row;
            let beliefs = d.beliefs.iter().map(|b| self.txt(b)).collect::<Vec<_>>().join(", ");
            if f.has_camp {
                let st = format!("{} {}", self.txt(&Txt::signed(&format!("{:+}", d.goodwill))), self.txt(&d.status_name));
                let sw = self.w(&st);
                let bw = self.w(&beliefs);
                self.text(&st, rx, ry, status_colour(d.status), false);
                if sw + 6.0 + bw <= r_w {
                    self.right(&beliefs, rright, ry, MUTED);
                    ry += 11.0;
                } else {
                    ry += 9.5;
                    ry += self.capped(&beliefs, rx, ry, r_w, limit - ry - 1.5, MUTED) + 1.5;
                }
            } else {
                ry += self.capped(&beliefs, rx, ry, r_w, limit - ry - 1.5, MUTED) + 1.5;
            }
            for (i, (lbl, (px, row, bw))) in labels.iter().zip(&slots).enumerate() {
                self.button([rx + px, ry + row, *bw, 16.0], lbl, true, Target::Send(Id::new(Act::FactionPane, i as u16)), None, usize::from(f.pane) == i);
            }
            let list_y = (ry + row + 20.0).max(116.0);
            geom.rect[1] = list_y;
            geom.rect[3] = (204.0 - list_y).max(least.max(22.0)).min(bottom - list_y);
            let scroll = geom.clamp(requested as i64);
            self.scroll = scroll as u16;
            for (i, line) in empty.iter().enumerate() {
                self.text(line, rx, list_y + 4.0 + 9.5 * i as f32, OFF, false);
            }
            match f.pane {
                0 => {
                    if f.has_camp && !d.recent.is_empty() {
                        for row in geom.window(scroll) {
                            let Some(r) = geom.row_rect(row, scroll) else { continue };
                            let item = &d.recent[row];
                            let line = self.txt(&Txt::Key {
                                key: "ui.foundry_settlements.faction_recent_row".into(),
                                args: vec![Txt::lit(item.day.to_string()), Txt::signed(&format!("{:+}", item.delta)), item.why.clone()],
                            });
                            let col = if item.delta < 0 { BAD } else if item.delta > 0 { GOOD } else { INK };
                            if self.table_cell(&line, r[0], r[1] + 1.0, r[2] - 2.0, col) {
                                self.info(r, line);
                            }
                        }
                    }
                }
                1 => {
                    for row in geom.window(scroll) {
                        let Some(r) = geom.row_rect(row, scroll) else { continue };
                        let rel = &d.relations[row];
                        let st = self.txt(&rel.status_name);
                        let stw = self.w(&st) + 4.0;
                        let nw = (r[2] - stw - 2.0).max(0.0);
                        let cut = self.table_cell(&rel.name, r[0], r[1] + 1.0, nw, INK);
                        self.right(&st, r[0] + r[2] - 2.0, r[1] + 1.0, status_colour(rel.status));
                        if cut {
                            self.info(r, rel.name.clone());
                        }
                    }
                }
                _ => {
                    if !d.colonies.is_empty() {
                        for row in geom.window(scroll) {
                            let Some(r) = geom.row_rect(row, scroll) else { continue };
                            let col = &d.colonies[row];
                            let dir = self.key(super::factions::dir_key(col.dir));
                            let state = self.txt(&col.state);
                            let line = format!("{}  {} m {}  {}", col.name, col.distance, dir, state);
                            if self.table_cell(&line, r[0], r[1] + 1.0, r[2] - 2.0, INK) {
                                self.info(r, line);
                            }
                        }
                    }
                }
            }
            let can_gift = view.manage && f.has_camp && !d.locked;
            let gift = self.key("ui.foundry_settlements.faction_gift");
            // A narrow footer has no room for it, so it stands under the faction list.
            let gift_rect = if page.narrow() {
                [lx, page.footer_y() - 19.0, col_w, BUTTON_H]
            } else {
                [rx, page.footer_y(), (self.w(&gift) + 10.0).ceil().max(86.0).min(100.0), BUTTON_H]
            };
            let tip = Some(self.key("ui.foundry_settlements.faction_gift_tip"));
            self.button(gift_rect, &gift, can_gift, Target::Send(self.id(Act::FactionGift, 0)), tip, false);
            if !can_gift {
                let reason = if d.locked {
                    Some(self.key("ui.foundry_settlements.faction_locked_tip"))
                } else if !f.has_camp {
                    Some(self.key("ui.foundry_settlements.factions_no_camp"))
                } else {
                    None
                };
                if let (Some(reason), Some(hit)) = (reason, self.hits.last_mut()) {
                    hit.tip = Some(reason);
                }
            }
        }
        let scroll = geom.clamp(requested as i64);
        (self.scrollbar(geom, scroll), scroll)
    }
    // FACTIONS-EVO U1 (end)
}
