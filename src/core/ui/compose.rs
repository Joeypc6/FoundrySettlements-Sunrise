//! Composes a window: a [`View`] plus the client's scroll, pointer and font become draw commands and
//! the rectangles that react to a press. Pure (the font and the translation come in through
//! [`Env`]), so the unit tests and the offline preview (`tools/ui_preview.py`) run the very code the
//! client runs; the engine only executes the commands on the game's `DrawContext`.

mod hall;
mod kit;
mod nav;
mod paper;
pub use paper::LANGUAGE_CODE;
pub mod build_palette;
pub mod research_map;
pub mod work;
pub mod schedule;

use super::ids::{Act, Id};
use super::layout::*;
use super::list::{ListGeom, Rect, ellipsize, inside};
use super::paper::{Pill, Tone};
use super::registry::Window;
use super::view::{Body, GuestRow, Kind, PrisonerRow, Txt, View};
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

/// The list a view scrolls: its geometry (`None` for a view without one).
pub fn list_geom(view: &View) -> Option<ListGeom> {
    list_geom_on(view, Page::FULL)
}

fn list_geom_on(view: &View, page: Page) -> Option<ListGeom> {
    let iw = page.inner_w();
    match &view.body {
        // Its rows are as tall as their text: `compose` lays them out.
        Body::Overview(_) | Body::Permissions(_) | Body::BatteryBuffer(_) => None,
        Body::Citizens(c) => Some(hall::citizens_geom(c, page)),
        Body::Prison(rows) => Some(ListGeom::fixed([LEFT, 46.0, iw - 18.0, 138.0], if page.narrow() { 66.0 } else { 46.0 }, rows.len())),
        Body::Arrest(rows) => Some(ListGeom::fixed([LEFT, 46.0, iw - 18.0, 152.0], 26.0, rows.len())),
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

fn compose_colony_core(view: &View, requested: usize, page: Page, env: &Env) -> Frame {
    use crate::core::screens::Screen;
    let mut c = C::new(env, view, 0);
    let geom = list_geom_on(view, page).unwrap_or_else(empty_geom);
    let key = |key: &str| Txt::key(&format!("ui.foundry_settlements.{key}"));
    let counted = |key: &str, n: usize| Txt::Key { key: format!("ui.foundry_settlements.{key}"), args: vec![Txt::lit(n.to_string())] };
    let blank = Txt::lit("");
    // The tab the page stands under, its title, and the line under the header.
    let (screen, title, sub) = match &view.body {
        Body::Overview(o) => (Screen::Camp, Txt::lit(&o.name), blank),
        Body::Citizens(c) => (Screen::Citizens, key("tab_citizens"), counted("citizens_title", c.rows.len() + usize::from(c.more))),
        Body::Permissions(_) => (Screen::Permissions(crate::core::permissions::Rank::Friend as u8), key("tab_permissions"), blank),
        Body::Prison(rows) => (Screen::Prison, key("tab_prison"), counted("prison_count", rows.len())),
        Body::Arrest(_) => (Screen::Prison, Txt::key("screen.foundry_settlements.arrest_button"), blank),
        // FACTIONS-EVO U1
        Body::Factions(_) => (Screen::Factions { faction: 0, pane: 0 }, key("factions_title"), blank),
        _ => (Screen::Camp, view.title.clone(), blank),
    };
    let open = c.paper_page_on(page, view.body.strip(), view.hidden_tabs, super::sheet::tab_of(screen), Act::SheetTab, &title);
    c.paper_sub(page, open, &title, &sub);
    let mut scroll = geom.clamp(requested as i64);
    c.scroll = scroll as u16;
    let (list, back) = match &view.body {
        Body::Overview(o) => {
            let (list, shown) = c.overview(o, requested, page);
            scroll = shown;
            (list, false)
        }
        Body::Citizens(roster) => {
            let (list, shown) = c.citizens(roster, requested, page);
            scroll = shown;
            (list, true)
        }
        Body::Permissions(p) => {
            let (list, shown) = c.permissions(p, view.edit_perms, requested, page);
            scroll = shown;
            (list, true)
        }
        Body::Prison(rows) => (c.prison(view, rows, geom, scroll, page), true),
        Body::Arrest(rows) => (c.arrest(view, rows, geom, scroll), true),
        // FACTIONS-EVO U1 (begin)
        Body::Factions(f) => {
            // This list is only sized as it is drawn, so the requested scroll is clamped there.
            let (list, shown) = c.factions(view, f, geom, requested, page);
            scroll = shown;
            (list, f.has_camp)
        }
        // FACTIONS-EVO U1 (end)
        _ => (None, false),
    };
    c.paper_footer_on(page, back);
    c.finish(page.size, list, scroll, None)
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
    /// What the cards or options of the row being drawn send, when the client made the row (`compose/hall.rs`).
    presses: Vec<(Act, u16)>,
}

impl<'a> C<'a> {
    fn new(env: &'a Env<'a>, view: &View, scroll: usize) -> C<'a> {
        C { extra_tabs: view.extra_tabs.clone(), ..C::bare(env, scroll) }
    }

    /// For a window without datapack tabs.
    fn bare(env: &'a Env<'a>, scroll: usize) -> C<'a> {
        C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: Vec::new(), scroll: scroll as u16, presses: Vec::new() }
    }
}

impl C<'_> {
    /// The finished frame, with the tooltip of what is under the pointer.
    fn finish(mut self, size: [f32; 2], list: Option<ListInfo>, scroll: usize, pan: Option<ColumnScroll>) -> Frame {
        if let Some(tip) = self.hits.iter().rev().find(|h| inside(h.rect, self.env.pointer)).and_then(|h| h.tip.clone()) {
            let lines = self.tip_lines(&tip);
            self.cmds.push(Cmd::Tooltip(lines));
        }
        Frame { size, cmds: self.cmds, hits: self.hits, list, scroll, pan, cuts: self.cuts }
    }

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

    fn center(&mut self, s: &str, x: f32, w: f32, y: f32, argb: u32, shadow: bool) {
        let cut = ellipsize(s, w, self.env.measure);
        self.record_cut(s, &cut, [x, y, w.max(0.0), 8.0], false);
        let tw = self.w(&cut);
        self.text(&cut, x + (w - tw) / 2.0, y, argb, shadow);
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
        let tex = crate::core::ui::state::face(mood);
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

    // ------------------------------------------------------------------ prison and arrest

    fn prison(&mut self, view: &View, rows: &[PrisonerRow], geom: ListGeom, scroll: usize, page: Page) -> Option<ListInfo> {
        let narrow = page.narrow();
        let manage = view.manage;
        let tip_of = |c: &C, key: &str| Some(c.key(key));
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let p = &rows[row];
            let [x, y, w, h] = r;
            self.panel([x - 3.0, y, w + 6.0, h - 3.0]);
            self.info([x, y + 1.0, w - 4.0, 12.0], format!("{} - {}", p.name, p.faction));
            // Line 1: mood, name, faction, guilt.
            let guilt = Pill::new(Txt::key(if p.guilty { "screen.foundry_settlements.prisoner_guilty" } else { "screen.foundry_settlements.prisoner_innocent" }), if p.guilty { Tone::Bad } else { Tone::Good });
            let gw = (self.w(&self.txt(&guilt.label)) + 8.0).ceil();
            self.face(p.mood, x, y + 2.0, 11.0);
            let name_w = if narrow { (w * 0.36).floor() } else { 120.0 };
            self.table_cell(&p.name, x + 14.0, y + 4.0, name_w, TITLE);
            self.table_cell(&p.faction, x + name_w + 20.0, y + 4.0, w - name_w - 20.0 - gw - 6.0, MUTED);
            self.badge(&guilt, [x + w - gw, y + 2.0, gw, 11.0]);
            // Line 2: how much resistance is left, and how well fed they are.
            let half = ((w - 10.0) / 2.0).floor();
            let mood = self.mood_word(p.mood);
            let res = Txt::Key { key: "ui.foundry_settlements.prisoner_resistance".into(), args: vec![Txt::lit(format!("{:.1}", f32::from(p.resistance) / 10.0))] };
            let fed = Txt::Key { key: "ui.foundry_settlements.prisoner_fed".into(), args: vec![Txt::lit(format!("{}%", p.fed))] };
            let meters = [
                (res, f32::from(p.resistance) / f32::from(p.resistance_max.max(1)), BAD, "ui.foundry_settlements.prisoner_resistance_tip"),
                (fed, f32::from(p.fed) / 100.0, if p.fed < 30 { BAD } else { GOOD }, "ui.foundry_settlements.prisoner_fed_tip"),
            ];
            for (k, (label, share, argb, tip)) in meters.into_iter().enumerate() {
                let mx = x + k as f32 * (half + 10.0);
                let label = self.txt(&label);
                let lw = self.w(&label).min(half - 24.0);
                self.table_cell(&label, mx, y + 17.0, lw + 0.01, INK);
                self.bar([mx + lw + 4.0, y + 18.0, half - lw - 4.0, 6.0], share, argb);
                let tip = format!("{label}\n{}\n{mood}", self.key(tip));
                self.info([mx, y + 15.0, half, 11.0], tip);
            }
            // Line 3: the four orders and the body page.
            let orders = [
                ("ui.foundry_settlements.order_recruit", "screen.foundry_settlements.order_recruit_lore"),
                ("ui.foundry_settlements.order_persuade", "screen.foundry_settlements.order_reduce_lore"),
                ("ui.foundry_settlements.order_release", "screen.foundry_settlements.order_release_lore"),
                ("ui.foundry_settlements.order_execute", "screen.foundry_settlements.order_execute_lore"),
            ];
            // A narrow row takes the orders and the body page three to a line.
            let order_w = if narrow { ((w - 4.0) / 3.0).floor() } else { 64.0 };
            let slot = |k: usize| if narrow { [x + (k % 3) as f32 * (order_w + 2.0), y + 28.0 + (k / 3) as f32 * 17.0] } else { [x + if k < 4 { k as f32 * 66.0 } else { 266.0 }, y + 28.0] };
            for (k, (label, tip)) in orders.into_iter().enumerate() {
                let label = self.key(label);
                let target = Target::Send(self.id(Act::PrisonerOrder, (row * Order::ALL.len() + k) as u16));
                let tip = tip_of(self, tip);
                let [bx, by] = slot(k);
                self.button([bx, by, order_w, BUTTON_H - 3.0], &label, manage, target, tip, usize::from(p.order) == k);
            }
            let label = self.key("ui.foundry_settlements.ops_short");
            let target = Target::Send(self.id(Act::PrisonerOps, row as u16));
            let tip = tip_of(self, "screen.foundry_settlements.operations_prisoner_lore");
            let [bx, by] = slot(4);
            self.button([bx, by, order_w, BUTTON_H - 3.0], &label, manage, target, tip, false);
        }
        if rows.is_empty() {
            self.empty_list("minecraft:iron_bars", geom.rect, "screen.foundry_settlements.no_prisoners", "screen.foundry_settlements.no_prisoners_lore");
        }
        let arrest = self.key("screen.foundry_settlements.arrest_button");
        let target = Target::Send(self.id(Act::OpenArrest, 0));
        // A narrow footer has no room between Back and Close.
        let arrest_y = if narrow { page.footer_y() - 19.0 } else { page.footer_y() };
        self.button([paper::PX + (page.page_w() - 129.0) / 2.0, arrest_y, 129.0, BUTTON_H], &arrest, true, target, None, false);
        self.scrollbar(geom, scroll)
    }

    /// What an empty Prison or Arrest list shows.
    fn empty_list(&mut self, icon: &str, [x, y, w, h]: Rect, title: &str, lore: &str) {
        self.empty_row(icon, &Txt::key(title), &Txt::key(lore), [x, y + 30.0, w, h]);
    }

    fn arrest(&mut self, view: &View, rows: &[GuestRow], geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let g = &rows[row];
            let [x, y, w, h] = r;
            self.panel([x - 3.0, y, w + 6.0, h - 3.0]);
            self.icon(if g.caravan { "minecraft:chest" } else { "minecraft:leather_boots" }, x, y + 3.0, 16.0);
            self.table_cell(&g.name, x + 21.0, y + 3.0, w - 97.0, TITLE);
            self.info([x, y, w - 76.0, 20.0], g.name.clone());
            let key = if g.caravan { "screen.foundry_settlements.arrest_caravan" } else { "screen.foundry_settlements.arrest_visitor" };
            let s = self.key(key);
            self.fit(&s, x + 21.0, y + 13.0, w - 97.0, MUTED);
            let label = self.key("ui.foundry_settlements.arrest_short");
            let target = Target::Send(self.id(Act::ArrestGuest, row as u16));
            let tip = Some(self.key("screen.foundry_settlements.arrest_guest_lore"));
            self.button([x + w - 64.0, y + 3.0, 64.0, BUTTON_H], &label, manage, target, tip, false);
        }
        if rows.is_empty() {
            self.empty_list("minecraft:leather_boots", geom.rect, "screen.foundry_settlements.no_guests", "screen.foundry_settlements.no_guests_lore");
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
        let bar_y = if two_lines {
            for (i, line) in self.wrap(&evo_line, col_w).iter().take(2).enumerate() {
                self.text(line, lx, 30.0 + 9.0 * i as f32, INK, false);
            }
            49.0
        } else {
            self.fit(&evo_line, lx, 34.0, col_w, INK);
            45.0
        };
        self.bar([lx, bar_y, col_w, 7.0], f32::from(f.evo_permille) / 1000.0, 0xFF3A6EA5);
        for t in [0.2f32, 0.4, 0.6, 0.8, 0.9] {
            let tx = lx + 1.0 + ((col_w - 2.0) * t).round();
            self.fill([tx, bar_y + 1.0, 1.0, 5.0], 0x901B1409);
        }
        // The bar's tooltip says what the figure is made of.
        let parts = [
            ("ui.foundry_settlements.evo_time", f.evo_breakdown[0]),
            ("ui.foundry_settlements.evo_colony", f.evo_breakdown[1]),
            ("ui.foundry_settlements.evo_industry", f.evo_breakdown[2]),
            ("ui.foundry_settlements.evo_fighting", f.evo_breakdown[3]),
        ];
        let made_of: Vec<String> = parts.iter().map(|(k, v)| format!("{}: {:.2}", self.key(k), f32::from(*v) / 1000.0)).collect();
        let evo_tip = format!("{}\n{}", self.txt(&f.evo_tip), made_of.join("\n"));
        self.info([lx, bar_y - 12.0, col_w, 20.0], evo_tip);
        let top = bar_y + 15.0;
        self.fill([lx, top - 4.0, col_w, 1.0], 0x40000000);
        // The rows share the height down to the footer; a narrow page has the gift button there too.
        let shown = f.factions.len().min(crate::core::factions::FactionKind::ALL.len());
        let bottom = page.footer_y() - if page.narrow() { 23.0 } else { 4.0 };
        let pitch = ((bottom - top) / shown.max(1) as f32).floor().clamp(8.0, 14.0);
        for (i, row) in f.factions.iter().take(shown).enumerate() {
            let y = top + pitch * i as f32;
            let rect = [lx, y, col_w, pitch.min(13.0)];
            let ty = y + ((rect[3] - 8.0) / 2.0).floor().max(1.0);
            let sel = usize::from(f.selected) == i;
            if sel {
                self.fill(rect, 0x50B8860B);
            } else if self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            let gw = f.has_camp.then(|| self.txt(&Txt::signed(&format!("{:+}", row.goodwill))));
            let max_w = gw.as_ref().map_or(col_w - 4.0, |gw| col_w - (self.w(gw) + 8.0).max(32.0));
            let cut = self.table_cell(&row.name, lx + 2.0, ty, max_w, if sel { TITLE } else { INK });
            if let Some(gw) = gw {
                self.right(&gw, lright - 2.0, ty, status_colour(row.status));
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
